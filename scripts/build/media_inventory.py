#!/usr/bin/env python3
"""Record the offline Alpine build inputs, SDK and complete Cargo lock for one ISO."""
import argparse
import hashlib
import json
from pathlib import Path
import re
import subprocess
import tomllib

import media_tools

ROOT = Path(__file__).resolve().parents[2]
REGISTRY = "registry+https://github.com/rust-lang/crates.io-index"
LEGACY_SCHEMA = "linux400-media-components-v1"
HOST_SCHEMA = "linux400-media-components-v2"
SCHEMA = "linux400-media-components-v3"
ROLES = ("userspace", "kernel_inputs", "builder")
CARGO_SCOPE = "workspace lock including optional, build and target packages"
IMAGE = r"alpine:[0-9]+\.[0-9]+\.[0-9]+@sha256:[a-f0-9]{64}"
SHA256 = r"[0-9a-f]{64}"


def require(condition, message):
    if not condition:
        raise ValueError(message)


def digest(path):
    require(path.is_file() and not path.is_symlink(), f"Expected a regular input: {path.name}")
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def read_archive(evidence, expected_name=None, expected_digest=None):
    """Verify only simple, flat, named inputs. Return exactly the bytes bound for handoff."""
    artifacts, sums = evidence / "artifacts", evidence / "SHA256SUMS"
    require(not artifacts.is_symlink() and artifacts.is_dir() and not sums.is_symlink()
            and sums.is_file() and 0 < sums.stat().st_size <= 16384, "Invalid archive layout")
    raw = sums.read_bytes()
    require(raw.endswith(b"\n") and b"\r" not in raw, "Noncanonical archive checksums")
    rows = {}
    for line in raw[:-1].decode("ascii").split("\n"):
        match = re.fullmatch(r"([a-f0-9]{64})  ([A-Za-z0-9][A-Za-z0-9._+-]{0,254})", line)
        require(match and match[2] not in rows, "Malformed archive manifest")
        rows[match[2]] = match[1]
    media = [leaf for leaf in rows if leaf.endswith(".iso")]
    require(len(media) == 1 and (expected_name is None or expected_name == media[0])
            and (expected_digest is None or rows[media[0]] == expected_digest)
            and {"BOOTX64.EFI", "vmlinuz"} <= rows.keys()
            and any(n.startswith("initramfs-") and n.endswith(".img") for n in rows)
            and {p.name for p in artifacts.iterdir()} == set(rows), "Incomplete boot archive")
    for leaf, expected in rows.items():
        path = artifacts / leaf
        require(not path.is_symlink() and path.is_file() and path.stat().st_size and digest(path) == expected,
                f"Changed boot artifact {leaf}")
    return media[0], rows, hashlib.sha256(raw).hexdigest()



def apk_packages(path):
    """Read only package-level fields. Never copy install paths or maintainer details."""
    result = {}
    for record in path.read_text(encoding="utf-8").strip().split("\n\n"):
        fields = {}
        for line in record.splitlines():
            key, sep, value = line.partition(":")
            if key == "F":
                break
            if key in ("P", "V", "A", "L", "o", "c"):
                require(sep and key not in fields and value.strip(), "Malformed or duplicate APK field")
                fields[key] = value
        name = fields["P"]
        require(name not in result and fields["A"] in ("noarch", "x86_64"), "Unexpected APK target or duplicate")
        result[name] = dict(name=name, version=fields["V"], arch=fields["A"], origin=fields.get("o", name),
                            source_commit=fields.get("c"), license=fields.get("L"))
    return [result[name] for name in sorted(result)]


def locked_packages(lock, metadata, root):
    """Include optional, platform and build dependencies, without claiming reachability."""
    packages = {}
    for item in metadata["packages"]:
        identifier = item["name"], item["version"], item["source"]
        require(identifier not in packages, "Ambiguous Cargo package identity")
        packages[identifier] = item
    result = []
    for entry in lock["package"]:
        key = entry["name"], entry["version"], entry.get("source")
        package = packages.pop(key, None)
        require(package is not None, f"Missing Cargo metadata for {key[0]}")
        item = dict(name=entry["name"], version=entry["version"], license=package.get("license"))
        if key[2] is None:
            manifest = Path(package["manifest_path"]).resolve(strict=True)
            item.update(source=manifest.relative_to(root).as_posix(), sha256=digest(manifest))
        else:
            require(key[2] == REGISTRY and re.fullmatch("[0-9a-f]{64}", entry["checksum"]),
                    "Expected a locked crates.io checksum")
            item.update(source="crates.io", sha256=entry["checksum"])
        result.append(item)
    require(not packages and result, "Cargo metadata differs from the lock")
    return sorted(result, key=lambda p: (p["name"], p["version"], p["source"]))


def cargo_packages():
    lock = ROOT / "Cargo.lock"
    original = digest(lock)
    metadata = json.loads(subprocess.check_output(
        ["cargo", "metadata", "--all-features", "--format-version", "1", "--locked", "--offline"],
        cwd=ROOT, timeout=180))
    packages = locked_packages(tomllib.loads(lock.read_text()), metadata, ROOT)
    require(digest(lock) == original, "Cargo lock changed during inventory")
    return dict(lock_sha256=original, scope=CARGO_SCOPE,
                packages=packages)


def alpine_inputs(output, root):
    files = dict(userspace=root / "lib/apk/db/installed", kernel_inputs=output / "kernel/lib/apk/db/installed",
                 builder=output / "alpine-builder.packages")
    builder = (output / "alpine-builder.txt").read_text().strip()
    indexes = {}
    for line in (output / "alpine-indexes.sha256").read_text().splitlines():
        match = re.fullmatch(r"([0-9a-f]{64})  (main|community)/x86_64/APKINDEX.tar.gz", line)
        require(match and match[2] not in indexes, "Invalid Alpine index")
        indexes[match[2]] = match[1]
    require(set(indexes) == {"main", "community"}, "Missing Alpine index")
    return dict(image=builder, indexes_sha256=indexes, kernel=(output / "kernel-version").read_text().strip(),
                packages={role: apk_packages(path) for role, path in files.items()})


def approved_recovery():
    # The stand-alone verification archive needs only the reviewed identity.
    if hasattr(__loader__, "archive"):
        return json.loads(__loader__.get_data("recovery.json"))
    import recovery_tools
    return {k: recovery_tools.PINS[k] for k in ("compiler", "modules", "binaries")}


def review(data, profile, version, commit, iso_hash):
    require(data["schema"] in (SCHEMA, HOST_SCHEMA, LEGACY_SCHEMA) and data["profile"] == profile and profile in ("full", "degraded")
            and data["version"] == version and data["source_commit"] == commit and data["iso_sha256"] == iso_hash
            and re.fullmatch("[a-f0-9]{40}", commit) and re.fullmatch("[a-f0-9]{64}", iso_hash),
            "Component inventory belongs to another medium")
    alpine, cargo, rustc = data["alpine"], data["cargo"], data["rustc"]
    indexes = alpine["indexes_sha256"]
    require(re.fullmatch(IMAGE, alpine["image"]) and set(indexes) == {"main", "community"}
            and cargo["scope"] == CARGO_SCOPE and rustc["host"] == "x86_64-unknown-linux-musl"
            and re.fullmatch(r"rustc \d+\.\d+\.\d+ \([a-f0-9]+ \d{4}-\d\d-\d\d\)", rustc["version"])
            and re.fullmatch(r"\d+\.\d+\.\d+(?:-[A-Za-z0-9.-]+)?", data["runtime_version"]),
            "Missing build provenance or unexpected target")
    hashes = [*indexes.values(), cargo["lock_sha256"], rustc["sha256"], data["rpg_manifest_sha256"]]
    if data["sdk_manifest_sha256"] is not None:
        hashes.append(data["sdk_manifest_sha256"])
    require(all(re.fullmatch(SHA256, value) for value in hashes), "Incomplete input hashes")
    apks = alpine["packages"]
    if data["schema"] == SCHEMA or "recovery" in data:
        require(data.get("recovery") == approved_recovery()
                and all(pkg["origin"] != "age" for pkg in apks["userspace"]), "Unreviewed recovery tools")
    require(set(apks) == set(ROLES), "Incomplete Alpine provenance")
    kernel = {"linux-lts", "zfs-lts"} if profile == "full" else {"linux-virt"}
    kernels = {pkg["name"]: pkg["version"] for pkg in apks["kernel_inputs"]}
    require(kernel == {"linux-lts", "linux-virt", "zfs-lts"} & kernels.keys()
            and "busybox-static" in kernels,
            "Kernel package selection does not match the profile")
    require({"postgresql19", "gcc", "gnucobol"} <= {pkg["name"] for pkg in apks["userspace"]},
            "Missing installed packages")
    flavor = "lts" if profile == "full" else "virt"
    expected = kernels[f"linux-{flavor}"].replace("-r", "-") + "-" + flavor
    require(alpine["kernel"] == expected, "Kernel version or flavor mismatch")
    require({"python3", "tar", "bash", "coreutils"} <= {pkg["name"] for pkg in apks["builder"]},
            "Missing build packages")
    all_sets = dict(**apks, cargo=data["cargo"]["packages"])
    pending = []
    for role, entries in all_sets.items():
        seen = set()
        require(isinstance(entries, list) and entries, "Missing package group")
        for item in entries:
            key = (item["name"], item["version"], item["source"]) if role == "cargo" else item["name"]
            require(key not in seen and re.fullmatch(r"[a-zA-Z0-9_+.~-]+", item["name"])
                    and re.fullmatch(r"[a-zA-Z0-9_+.~-]+", item["version"]), "Duplicate or incomplete package")
            if role == "cargo":
                require((item["source"] == "crates.io"
                         or re.fullmatch(r"(?:[a-zA-Z0-9_-]+/)+Cargo\.toml", item["source"]))
                        and re.fullmatch(SHA256, item["sha256"]), "Invalid Cargo source or checksum")
            else:
                require(item["arch"] in ("noarch", "x86_64") and item["origin"]
                        and re.fullmatch("[a-f0-9]{40}", item["source_commit"]), "Incomplete APK source")
            require(item["license"] is None or (isinstance(item["license"], str) and item["license"].strip()
                    and item["license"].isprintable()), "Invalid license declaration")
            seen.add(key)
            if item["license"] in (None, "NOASSERTION", "NONE", "UNKNOWN"):
                pending.append(f"{role}/{item['name']}@{item['version']}")
    require({"l400", "os400-tui", "clc", "l400-rpg-frontend"} <= {pkg["name"] for pkg in all_sets["cargo"]
                                                     if pkg["source"] != "crates.io"},
            "Missing local packages")
    tools = media_tools.review(data["host_tools"]) if data["schema"] != LEGACY_SCHEMA else ["unrecorded"]
    return {"counts": {role: len(entries) for role, entries in all_sets.items()}, "tools_to_review": tools,
            "licenses_to_review": sorted(pending)}


def generate(output, profile, version, commit, iso_hash):
    root = output / "rootfs-build"
    product = root / "opt/l400"
    require((product / "profile").read_text().strip() == f"artifact_profile={profile}", "Staged profile mismatch")
    runtime_version = (product / "base-version").read_text().strip()
    manifest = product / "rpg/manifest.json"
    rpg = json.loads(manifest.read_text())
    require(rpg["source_commit"] == commit, "RPG package was built from another source")
    sdk = product / "rust/sdk.json"
    compiler = rpg["rustc"]
    if sdk.exists():
        require(compiler == json.loads(sdk.read_text())["rustc"], "Installed Rust SDK differs from RPG compiler")
    import recovery_tools
    result = dict(schema=SCHEMA, profile=profile, version=version, runtime_version=runtime_version,
                  source_commit=commit, iso_sha256=iso_hash, cargo=cargo_packages(), alpine=alpine_inputs(output, root),
                  host_tools=media_tools.capture(output),
                  recovery=recovery_tools.check(root / "usr/bin"),
                  rpg_manifest_sha256=digest(manifest), sdk_manifest_sha256=digest(sdk) if sdk.exists() else None,
                  rustc=dict(host=compiler["host"], version=compiler["verbose"].splitlines()[0],
                             sha256=compiler["sha256"]))
    review(result, profile, version, commit, iso_hash)
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--build", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    for key in ("version", "profile", "source-commit", "iso-sha256"):
        parser.add_argument("--" + key, required=True)
    args = parser.parse_args()
    data = generate(args.build, args.profile, args.version, args.source_commit, args.iso_sha256)
    with args.output.open("x", encoding="utf-8") as stream:
        json.dump(data, stream, indent=2, sort_keys=True, ensure_ascii=False)
        stream.write("\n")


if __name__ == "__main__":
    main()
