"""Bind an offline version audit to a candidate's Git inputs and both media inventories."""
from contextlib import chdir
from datetime import UTC, datetime
import hashlib
import json
from pathlib import Path
import re
import subprocess
import sys
import tomllib

from workday_review import PROFILES, evidence_file, unique_keys

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "scripts/dev"))
import audit_dependency_versions as audit


def require(ok, message):
    if not ok:
        raise ValueError(message)


def snapshot(path, expected_sha256):
    with evidence_file(path) as stream:
        raw = stream.read(4 * 1024**2 + 1)
    require(len(raw) <= 4 * 1024**2 and hashlib.sha256(raw).hexdigest() == expected_sha256,
            "Missing, changed or oversized dependency audit")
    report = json.loads(raw.decode("utf-8"), object_pairs_hook=unique_keys)
    require(isinstance(report, dict), "Expected a version audit object")
    interval = [report[k] for k in ("started_at", "finished_at")]
    require(all(isinstance(v, str) and re.fullmatch(r"[0-9T:.+-]{19,40}", v) for v in interval),
            "Invalid version audit timestamps")
    start, end = map(datetime.fromisoformat, interval)
    require(start.tzinfo and end.tzinfo and start <= end <= datetime.now(UTC),
            "Unexpected version audit interval")
    return report


def git_inputs(commit, paths):
    """Check tracked inputs, including manifests that might have disappeared locally."""
    require(re.fullmatch("[a-f0-9]{40}", commit), "Invalid dependency revision")

    def git(*args):
        try:
            return subprocess.check_output(["git", "--no-replace-objects", *args], timeout=60)
        except subprocess.SubprocessError as exc:
            raise ValueError("Dependency review requires the candidate's Git history") from exc

    names = set()
    tracked = {}
    for entry in git("ls-tree", "-rz", commit).split(b"\0")[:-1]:
        header, raw = entry.split(b"\t", 1)
        path = raw.decode("utf-8")
        if Path(path).name in ("Cargo.toml", "Cargo.lock"):
            names.add(path)
        if path in paths:
            mode, kind, oid = header.decode("ascii").split()
            require(mode in ("100644", "100755") and kind == "blob" and not Path(path).is_symlink(),
                    f"Invalid candidate input {path}")
            tracked[path] = oid
    require(names <= paths.keys() and tracked.keys() == paths.keys(), "Incomplete candidate dependency inputs")
    local = git("hash-object", "--no-filters", "--", *sorted(paths)).decode("ascii").splitlines()
    require(local == [tracked[path] for path in sorted(paths)], "Dependency inputs differ from the candidate revision")


def release(version):
    match = audit.locked_registry.STABLE.fullmatch(version)
    require(match, "Unrecognized version in registry checks")
    return tuple(map(int, match.groups()))


def lock_evidence(report, locks):
    checks, packages, parents = report["lock_checks"], {}, {}
    require(isinstance(checks, dict) and locks and checks.keys() == locks.keys(), "Missing Cargo lock checks")
    for path, entries in locks.items():
        check = checks[path]
        require(check["current"] is True and check["changes"] == check["constrained"] == [] and "error" not in check,
                f"Unresolved Cargo changes in {path}")
        parents[path] = {(p["name"], p["version"]): set(p.get("dependencies", [])) for p in entries}
        for item in entries:
            if "source" in item:
                require(item["source"] == audit.locked_registry.INDEX, "Unsupported registry")
                key = item["name"], item["version"]
                packages.setdefault(key, {})[path] = item["checksum"]
    registry = report["registry_versions"]
    require(packages and isinstance(registry, list) and len(registry) == len(packages), "Incomplete registry checks")
    deferred, latest = [], {}
    for item in registry:
        name, version, stable = item["crate"], item["version"], item["latest_stable"]
        matches = packages.pop((name, version), None)
        require(matches and latest.setdefault(name, stable) == stable, f"Unexpected registry version for {name}")
        require(item["locks"] == sorted(matches) and set(matches.values()) == {item["checksum"]}
                and item["source"] == audit.locked_registry.source(name)
                and release(stable) >= release(version) and "error" not in item
                and item["current"] is (version == stable), f"Incorrect registry evidence for {name}")
        if version != stable:
            limits = item["constraints"]
            require(isinstance(limits, dict) and limits.keys() == matches.keys(), f"Incomplete Cargo restrictions for {name}")
            for path, limit in limits.items():
                deps = parents[path].get((limit["parent"], limit["version"]), set())
                require((name in deps or f"{name} {version}" in deps)
                        and isinstance(limit["requirement"], str) and limit["requirement"].strip(),
                        f"Unexpected consumer in {path}")
            deferred.append(f"{name}@{version}")
        else:
            require("constraints" not in item, f"Unexpected constraint for {name}")
    require(report["requires_adaptation"] == deferred
            and report["all_registry_versions_current"] is (not deferred)
            and report["unresolved"] in ([], ["upgrade/" + name for name in deferred]),
            "Dependency audit is inconsistent or has unresolved inputs")
    return deferred


def check_declarations(report, manifests, locks):
    declared = {}
    for path in manifests:
        for name, requirement in audit.direct_dependencies(path):
            declared.setdefault(name, []).append(requirement)
    require(declared and len(declared) == len(report["crates"]), "Missing direct dependency checks")
    for item in report["crates"]:
        name, stable = item["crate"], item["latest_stable"]
        versions = {path: [p["version"] for p in packages if p["name"] == name] for path, packages in locks.items()}
        require(item["declared"] == declared.pop(name, None) and item["resolved"] == versions
                and item["source"] == "https://crates.io/api/v1/crates/" + name
                and item["declarations_current"] is True and "error" not in item
                and all(audit.declaration_version(d["version"]) == stable for d in item["declared"])
                and any(p["crate"] == name and p["version"] == stable and p["current"] is True
                        for p in report["registry_versions"]), f"Outdated declaration for {name}")


def check_tools(report):
    rust = report["rust"]
    channel = tomllib.loads(Path("rust-toolchain.toml").read_text())["toolchain"]["channel"]
    require(rust["current"] is True and "error" not in rust and isinstance(rust["latest_stable"], str)
            and rust["latest_stable"].startswith(channel + " ")
            and rust["pin"] == rust["oracle_native_pin"] == channel == Path("scripts/ci/rust.version").read_text().strip()
            and rust["installed"] == "rustc " + rust["latest_stable"], "Unexpected Rust versions")
    for name, pins in (("media_tools", audit.media_tools.VERSIONS),
                       ("release_tools", {k: v[0] for k, v in audit.RELEASE_TOOLS.items()})):
        actual = report[name]
        require(isinstance(actual, dict) and pins.keys() == actual.keys(), f"Missing {name} version evidence")
        for key, pin in pins.items():
            row = actual[key]
            require(row["current"] is True and row["pin"] == row["latest_stable"] == pin
                    and "error" not in row, f"Outdated or unknown tool {key}")
    require(audit.native_sources.verified(report["native_inputs"]), "Unexpected native SDK or image versions")
    sdk = report["berkeleydb"]
    bdb = audit.berkeleydb_sdk
    require(sdk["current"] is True and "error" not in sdk
            and sdk["pin"] == sdk["latest_stable"] == sdk["formula_version"] == bdb.version()
            and sdk["formula_source"] == sdk["archive"] == bdb.source(sdk["pin"])
            and sdk["formula_sha256"] == sdk["sha256"] == bdb.ARCHIVE_SHA256, "Unexpected Berkeley DB version")
    alpine = report["alpine"]
    require(isinstance(alpine, dict) and alpine.keys() == {"builder", "main", "community",
            *("minirootfs/" + arch for arch in audit.ALPINE_ARCHES)}
            and all(row["current"] is True and "error" not in row for row in alpine.values()),
            "Incomplete Alpine checks")
    base = audit.ALPINE_BASE.read_text()
    builder = alpine["builder"]
    pin = audit.single(r'^ALPINE_RELEASE="\$\{ALPINE_RELEASE:-([0-9]+\.[0-9]+\.[0-9]+)\}"$',
                       base, "Alpine release")
    images = {str(script): builder["expected"] for script in audit.ALPINE_BUILDERS}
    require(builder["images"] == images and builder["pin"] == pin
            and all(f"image={builder['expected']}" in s.read_text().splitlines() for s in audit.ALPINE_BUILDERS),
            "Mismatched Alpine builder")
    for arch in audit.ALPINE_ARCHES:
        row = alpine["minirootfs/" + arch]
        digest = audit.single(rf"^ +{re.escape(pin)}/{arch}\) MINIROOT_SHA256=([0-9a-f]{{64}}) ;;$",
                              base, f"minirootfs pin for {arch}")
        require(row["pin"] == row["latest_stable"] == pin
                and row["sha256"] == row["latest_sha256"] == digest, "Unexpected Alpine release")
    for name in ("main", "community"):
        item = alpine[name]
        require(re.fullmatch(r"[a-f0-9]{64}", item["sha256"]) and item["latest_sha256"] == item["sha256"],
                f"Outdated Alpine index {name}")


def check_media(data, report, root_lock):
    inputs, alpine = report["inputs_sha256"], report["alpine"]
    indexes = {repo: alpine[repo]["sha256"] for repo in ("main", "community")}
    require(data["cargo"]["lock_sha256"] == inputs["Cargo.lock"]
            and data["rustc"]["version"] == report["rust"]["installed"]
            and data["alpine"]["indexes_sha256"] == indexes
            and data["alpine"]["image"] == alpine["builder"]["expected"],
            "Media do not match the dependency audit")
    packages = {(p["name"], p["version"]): p for p in root_lock}
    require(len(packages) == len(root_lock) == len(data["cargo"]["packages"]), "Unexpected root package inventory")
    for row in data["cargo"]["packages"]:
        entry = packages.pop((row["name"], row["version"]), None)
        require(entry, "Unrecognized or repeated Cargo package")
        if "source" in entry:
            require(row["source"] == "crates.io" and row["sha256"] == entry["checksum"], "Changed crate in media")
        else:
            require(isinstance(row["source"], str) and row["source"].endswith("/Cargo.toml")
                    and inputs[row["source"]] == row["sha256"],
                    "Changed project manifest in media")
            package = tomllib.loads(Path(row["source"]).read_text())["package"]
            require(package["name"] == row["name"] and package["version"] == row["version"]
                    and package.get("license") == row["license"], "Unexpected local package identity")


def review(path, pin, candidate, inventories):
    report = snapshot(Path(path), pin)
    with chdir(ROOT):
        manifests = list(audit.cargo_files())
        inputs = audit.inputs(manifests, True, media=True, berkeleydb=True)
        require(report["inputs_sha256"] == inputs, "Use an audit of the same dependency inputs")
        git_inputs(candidate["source_commit"], inputs)
        locks = {name: tomllib.loads(Path(name).read_text())["package"]
                 for name in inputs if Path(name).name == "Cargo.lock"}
        deferred = lock_evidence(report, locks)
        check_declarations(report, manifests, locks)
        check_tools(report)
        for profile in PROFILES:
            data = inventories[profile]
            require(isinstance(data, dict) and data["source_commit"] == candidate["source_commit"]
                    and data["iso_sha256"] == candidate["media_sha256"][profile]
                    and data["profile"] == profile and data["version"] == candidate["version"],
                    "Missing or unrelated component inventory")
            check_media(data, report, locks["Cargo.lock"])
        require(inputs == audit.inputs(list(audit.cargo_files()), True, media=True, berkeleydb=True),
                "Dependency inputs changed during review")
    return dict(sha256=pin, checked_at=report["finished_at"], rust=report["rust"]["pin"],
                inputs=len(inputs), direct=len(report["crates"]), locks=len(locks),
                registry=len(report["registry_versions"]), requires_adaptation=deferred)
