#!/usr/bin/env python3
"""Read official stable versions; never installs packages or bypasses access errors.

Run from the repository root. The report distinguishes direct declarations,
resolved lockfiles, documented exceptions and unavailable official sources.
It does not certify optional feature builds or full/kernel gates.
"""
import argparse
from concurrent.futures import ThreadPoolExecutor
from datetime import UTC, datetime
import hashlib
from http.client import HTTPSConnection
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tomllib
from urllib.error import HTTPError, URLError
from urllib.request import Request, urlopen

sys.path.insert(0, str(Path(__file__).resolve().parent))
import locked_registry
import native_sources

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "build"))
import media_tools
import berkeleydb_sdk


def fetch(url):
    # Retry only transient connection/read timeouts on this idempotent GET.
    # Discard partial bodies. HTTP denials and trust failures are definitive.
    for attempt in range(3):
        try:
            request = Request(url, headers={"User-Agent": "linux400-stable-dependency-audit"})
            with urlopen(request, timeout=30) as response:
                return response.read()
        except (TimeoutError, URLError) as exc:
            reason = exc.reason if isinstance(exc, URLError) else exc
            if attempt == 2 or isinstance(exc, HTTPError) or not isinstance(reason, TimeoutError):
                raise


def release_redirect(repo):
    """Read the redirect from the known publisher without following it."""
    connection = HTTPSConnection("github.com", timeout=30)
    try:
        connection.request("GET", f"/{repo}/releases/latest",
                           headers={"User-Agent": "linux400-stable-dependency-audit"})
        response = connection.getresponse()
        locations = response.headers.get_all("Location", [])
        if response.status != 302 or len(locations) != 1:
            raise ValueError(f"Expected one latest release redirect, status {response.status}")
        return locations[0]
    finally:
        connection.close()


def declaration_version(value):
    """Remove only an exact comparator; preserve other requirement expressions."""
    version = value.strip() if isinstance(value, str) else ""
    return version.removeprefix("=").strip()


def cargo_files():
    """Include standalone projects, without descending into build outputs."""
    for root, folders, files in os.walk("."):
        folders[:] = sorted(d for d in folders if d not in {"target", ".git"}
                            and not d.startswith("output"))
        if "Cargo.toml" in files:
            yield Path(root) / "Cargo.toml"


def direct_dependencies(path):
    manifest = tomllib.loads(path.read_text())
    for table in [manifest, manifest.get("workspace", {}), *manifest.get("target", {}).values()]:
        for section in ["dependencies", "build-dependencies", "dev-dependencies"]:
            for name, declaration in table.get(section, {}).items():
                if isinstance(declaration, dict):
                    if "path" in declaration or declaration.get("workspace"):
                        continue
                    if "git" in declaration or "registry" in declaration:
                        raise ValueError(f"Check non-crates.io source of {name} in {path} separately")
                    name = declaration.get("package", name)
                    declaration = declaration.get("version")
                yield name, {"manifest": str(path), "version": declaration}


def check_lock(lock):
    """Let Cargo resolve the complete graph, including optional dependencies."""
    command = ["cargo", "update", "--dry-run", "--verbose", "--manifest-path",
               str(lock.with_name("Cargo.toml"))]
    try:
        result = subprocess.run(command, text=True, capture_output=True, timeout=180,
                                env={**os.environ, "CARGO_TERM_COLOR": "never"})
    except (OSError, subprocess.TimeoutExpired) as error:
        return {"current": False, "error": str(error)}
    lines = [line.strip() for line in (result.stdout + result.stderr).splitlines()]
    changes = [line for line in lines if re.match(r"(?:Updating|Adding|Removing|Downgrading) \S+ v\d", line)]
    constrained = [line for line in lines if line.startswith("Unchanged ") and "(available:" in line]
    # If Cargo changes its diagnostic format, report the unknown result.
    current = (result.returncode == 0 and not changes
               and any(line.startswith("Locking 0 packages") for line in lines))
    report = {"current": current, "changes": changes, "constrained": constrained}
    if not current and not changes:
        report["error"] = "\n".join(lines[-12:])
    return report


ALPINE_BASE = Path("scripts/build/build_alpine_base.sh")
ALPINE_BUILDERS = (Path("scripts/build/build_alpine_media.sh"), Path("scripts/build/rpg_native.sh"))
ALPINE_ARCHES = ("x86_64", "aarch64")
ALPINE_MIRROR = "https://dl-cdn.alpinelinux.org/alpine"


def single(pattern, text, label):
    values = re.findall(pattern, text, flags=re.MULTILINE)
    if len(values) != 1:
        raise ValueError(f"Expected one {label}, found {len(values)}")
    return values[0]


def release_info(payload, arch):
    """Read only the flat, unquoted scalars in Alpine's release list. Fail on format changes."""
    records = re.split(r"^-[ \t]*$", payload.decode(), flags=re.MULTILINE)
    entries = [record for record in records if re.search(r"^  flavor: alpine-minirootfs$", record, re.M)]
    if len(entries) != 1:
        raise ValueError(f"Expected one Alpine minirootfs release for {arch}")
    data = {k: single(rf"^  {k}: (\S+)$", entries[0], k)
            for k in ("arch", "version", "flavor", "file", "branch", "sha256")}
    version = data["version"]
    if (not re.fullmatch(r"[0-9]+\.[0-9]+\.[0-9]+", version)
            or data["branch"] != "v" + version.rsplit(".", 1)[0] or data["arch"] != arch
            or data["file"] != f"alpine-minirootfs-{version}-{arch}.tar.gz"
            or not re.fullmatch(r"[0-9a-f]{64}", data["sha256"])):
        raise ValueError(f"Inconsistent Alpine minirootfs metadata for {arch}")
    return data


def sha256_file(path):
    with path.open("rb") as data:
        return hashlib.file_digest(data, "sha256").hexdigest()


def check_alpine(cache):
    """Compare the builders and private APK indexes without installing packages or using Docker."""
    checks = {}
    base = ALPINE_BASE.read_text()
    version = single(r'^ALPINE_RELEASE="\$\{ALPINE_RELEASE:-([0-9]+\.[0-9]+\.[0-9]+)\}"$',
                     base, "Alpine release")
    branch = "v" + version.rsplit(".", 1)[0]
    for arch in ALPINE_ARCHES:
        url = f"{ALPINE_MIRROR}/latest-stable/releases/{arch}/latest-releases.yaml"
        result = checks[f"minirootfs/{arch}"] = {"source": url, "pin": version, "current": False}
        try:
            digest = single(rf"^ +{re.escape(version)}/{arch}\) MINIROOT_SHA256=([0-9a-f]{{64}}) ;;$",
                            base, f"minirootfs pin for {arch}")
            latest = release_info(fetch(url), arch)
            result.update(sha256=digest, latest_stable=latest["version"], latest_sha256=latest["sha256"],
                          current=version == latest["version"] and digest == latest["sha256"])
        except Exception as error:
            result["error"] = str(error)

    url = f"https://hub.docker.com/v2/repositories/library/alpine/tags/{version}"
    result = checks["builder"] = {"source": url, "pin": version, "current": False, "images": {}}
    try:
        for script in ALPINE_BUILDERS:
            result["images"][str(script)] = single(
                r"^image=(alpine:[0-9]+\.[0-9]+\.[0-9]+@sha256:[0-9a-f]{64})$", script.read_text(), str(script))
        image = json.loads(fetch(url))
        if image["name"] != version or not re.fullmatch(r"sha256:[0-9a-f]{64}", image["digest"]):
            raise ValueError("Unexpected Alpine image tag or digest")
        expected = f"alpine:{version}@{image['digest']}"
        result.update(expected=expected, current=set(result["images"].values()) == {expected})
    except Exception as error:
        result["error"] = str(error)

    for repository in ("main", "community"):
        index = f"{repository}/x86_64/APKINDEX.tar.gz"
        url = f"{ALPINE_MIRROR}/{branch}/{index}"
        result = checks[repository] = {"source": url, "current": False}
        try:
            cached = sha256_file(cache / index)
            upstream = hashlib.sha256(fetch(url)).hexdigest()
            result.update(sha256=cached, latest_sha256=upstream, current=cached == upstream)
        except Exception as error:
            result["error"] = str(error)
    return checks


RELEASE_TOOLS = {
    "cpio": ("2.15", "https://ftp.gnu.org/gnu/cpio/", r'href="cpio-(\d+(?:\.\d+)+)\.tar\.(?:gz|xz)"'),
    "git": ("2.98.0", "https://www.kernel.org/pub/software/scm/git/", r'href="git-(\d+\.\d+\.\d+)\.tar\.xz"'),
    "python": ("3.15.3", "https://www.python.org/downloads/", r'/Python-(\d+\.\d+\.\d+)\.tar\.xz"'),
    "openssl": ("4.1.1", "https://openssl-library.org/source/", r'/openssl-(\d+\.\d+\.\d+)\.tar\.gz"'),
}


def release_tools(fetch):
    """Compare release SDK targets to upstream stable source archives."""
    result = {}
    for name, (pin, url, pattern) in RELEASE_TOOLS.items():
        entry = result[name] = dict(source=url, pin=pin, current=False)
        try:
            versions = re.findall(pattern, fetch(url).decode("utf-8"))
            latest = max(versions, key=lambda text: tuple(map(int, text.split("."))))
            entry.update(latest_stable=latest, current=pin == latest)
        except (OSError, ValueError) as error:
            entry["error"] = str(error)
    return result


def inputs(manifests, alpine, media=False, berkeleydb=False, native=False):
    paths = set(manifests)
    paths.update(path.with_name("Cargo.lock") for path in manifests)
    paths.update((Path("scripts/dev/locked_registry.py"), Path("scripts/dev/audit_dependency_versions.py")))
    paths.add(Path("rust-toolchain.toml"))
    paths.add(Path("scripts/ci/rust.version"))
    if alpine:
        paths.update([ALPINE_BASE, *ALPINE_BUILDERS])
    if berkeleydb:
        paths.update((berkeleydb_sdk.PIN, Path("scripts/build/berkeleydb_sdk.py"),
                      Path("libl400/build.rs"), Path("libl400/src/bdb_shim.c")))
    if media or native:
        paths.update(native_sources.INPUTS)
    if media:
        paths.update(Path("scripts/build") / name for name in
                     ("media_tools.py", "media_inventory.py", "build_iso.sh", "build_release_rc.sh",
                      "release_attestation.py", "distribution_sources.json", "recovery_tools.py",
                      "recovery/go.mod", "recovery/go.sum"))
        paths.add(Path("scripts/runtime/l400_ptf_signature.py"))
        paths.update(Path("scripts/test") / name for name in
                     ("test_installed_capacity.py", "test_installed_kernel.py", "installed_capacity_probe.py"))
    return {str(path): sha256_file(path) for path in sorted(paths) if path.is_file()}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--check-locks", action="store_true",
                        help="Resolve each lockfile read-only and compare every registry crate with upstream")
    parser.add_argument("--require-latest", action="store_true",
                        help="Also fail on confirmed incompatible upgrades (implies --check-locks)")
    parser.add_argument("--alpine-cache", type=Path, metavar="DIR",
                        help="Check latest stable minirootfs pins, builder digests and x86_64 APK indexes in DIR")
    parser.add_argument("--media-tools", action="store_true",
                        help="Check stable native, UEFI, ISO, storage, emulator and offline handover tools")
    parser.add_argument("--native-inputs", action="store_true",
                        help="Check LLVM, bpf-linker and test container pins (included in --media-tools)")
    parser.add_argument("--berkeleydb", action="store_true",
                        help="Check the optional native Berkeley DB release and source archive pin")
    args = parser.parse_args()
    args.check_locks = args.check_locks or args.require_latest
    started = datetime.now(UTC).isoformat()
    manifests = list(cargo_files())
    initial = inputs(manifests, args.alpine_cache, args.media_tools, args.berkeleydb, args.native_inputs)
    declarations = {}
    locks = {}
    for path in manifests:
        for name, declaration in direct_dependencies(path):
            declarations.setdefault(name, []).append(declaration)
        lock = path.with_name("Cargo.lock")
        if lock.is_file():
            locks[str(lock)] = tomllib.loads(lock.read_text())["package"]

    def crate(item):
        name, declared = item
        source = "https://crates.io/api/v1/crates/" + name
        report = {"crate": name, "source": source, "declared": declared}
        try:
            document = json.loads(fetch(source))
            latest = document["crate"]["max_stable_version"]
            report["latest_stable"] = latest
            report["resolved"] = {lock: [p["version"] for p in packages if p["name"] == name] for lock, packages in locks.items()}
            report["declarations_current"] = all(declaration_version(d["version"]) == latest for d in declared)
        except Exception as error:
            report["error"] = str(error)
        return report

    with ThreadPoolExecutor(max_workers=4) as executor:
        crates = list(executor.map(crate, sorted(declarations.items())))
    rust = {"source": "https://static.rust-lang.org/dist/channel-rust-stable.toml"}
    try:
        document = tomllib.loads(fetch(rust["source"]).decode())
        rust.update(date=document["date"], latest_stable=document["pkg"]["rust"]["version"])
        rust["pin"] = tomllib.loads(Path("rust-toolchain.toml").read_text())["toolchain"]["channel"]
        rust["installed"] = subprocess.check_output(["rustc", "--version"], text=True).strip()
        native_pin = Path("scripts/ci/rust.version")
        if native_pin.is_symlink() or not native_pin.is_file():
            raise ValueError(f"expected a regular file: {native_pin}")
        rust["oracle_native_pin"] = native_pin.read_text().rstrip("\n")
        rust["current"] = (rust["latest_stable"].startswith(rust["pin"] + " ")
                           and rust["installed"].startswith("rustc " + rust["pin"] + " ")
                           and rust["oracle_native_pin"] == rust["pin"])
    except Exception as error:
        rust["error"] = str(error)
    errors = [c["crate"] for c in crates if "error" in c or not c.get("declarations_current")]
    if not rust.get("current"):
        errors.append("rust")
    checks = {lock: check_lock(Path(lock)) for lock in locks} if args.check_locks else None
    if checks is not None:
        errors.extend(name for name, result in checks.items() if not result["current"])
    if not declarations or (args.check_locks and not locks):
        errors.append("missing Cargo inputs")
    registry = locked_registry.audit(locks, fetch) if args.check_locks else None
    deferred = [f"{p['crate']}@{p['version']}" for p in registry or [] if "constraints" in p]
    errors.extend(f"registry/{p['crate']}@{p['version']}" for p in registry or [] if "error" in p)
    all_latest = all(item["current"] for item in registry) if registry else None
    if args.require_latest:
        errors.extend(f"upgrade/{key}" for key in deferred)
    alpine = None
    if args.alpine_cache:
        try:
            alpine = check_alpine(args.alpine_cache)
        except (ValueError, OSError) as error:
            alpine = {"inputs": {"current": False, "error": str(error)}}
        errors.extend(f"alpine/{name}" for name, result in alpine.items() if not result["current"])
    media = media_tools.audit(fetch, release_redirect) if args.media_tools else {}
    errors.extend(f"media/{name}" for name, item in media.items() if not item["current"])
    bdb = berkeleydb_sdk.audit(fetch) if args.berkeleydb else {}
    if args.berkeleydb and not bdb["current"]:
        errors.append("berkeleydb")
    native = {}
    if args.native_inputs or args.media_tools:
        try:
            native = native_sources.audit(fetch)
        except (ValueError, OSError, KeyError, TypeError) as error:
            native = {"pins": {"current": False, "error": str(error)}}
        errors.extend(f"native/{name}" for name, item in native.items() if not item["current"])
    sdk = release_tools(fetch) if args.media_tools else {}
    errors.extend(f"release/{name}" for name, item in sdk.items() if not item["current"])
    if inputs(list(cargo_files()), args.alpine_cache, args.media_tools, args.berkeleydb, args.native_inputs) != initial:
        errors.append("inputs changed during audit")
    report = {"started_at": started, "finished_at": datetime.now(UTC).isoformat(), "inputs_sha256": initial,
              "rust": rust, "crates": crates, "unresolved": errors, "lock_checks": checks, "alpine": alpine, "media_tools": media,
              "release_tools": sdk, "berkeleydb": bdb, "native_inputs": native,
              "registry_versions": registry, "requires_adaptation": deferred,
              "all_registry_versions_current": all_latest,
              "limits": "With --check-locks, confirmed constraints are reported separately. Use --require-latest for a strict comparison. Alpine metadata does not verify package signatures. Review constrained versions, build and test optional features separately."}
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(json.dumps(report, indent=2) + "\n")
    print(json.dumps({"direct_crates": len(crates), "locks_checked": len(checks or {}),
                      "native_inputs": len(native),
                      "registry_versions": len(registry or []), "requires_adaptation": len(deferred),
                      "all_registry_versions_current": all_latest,
                      "unresolved": errors, "rust": rust}, indent=2))
    return 1 if errors else 0


if __name__ == "__main__":
    raise SystemExit(main())
