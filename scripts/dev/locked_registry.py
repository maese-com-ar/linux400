"""Check all registry packages, including versions hidden by Cargo's compatible resolution."""
from concurrent.futures import ThreadPoolExecutor
from http.client import HTTPException
import json
import os
from pathlib import Path
import re
import subprocess


INDEX = "registry+https://github.com/rust-lang/crates.io-index"
STABLE = re.compile(r"([0-9]+)\.([0-9]+)\.([0-9]+)(?:\+[A-Za-z0-9.-]+)?")


def source(name):
    if not re.fullmatch(r"[A-Za-z0-9_-]+", name):
        raise ValueError("Invalid crate name")
    name = name.lower()
    if len(name) <= 2:
        prefix = str(len(name))
    elif len(name) == 3:
        prefix = f"3/{name[0]}"
    else:
        prefix = f"{name[:2]}/{name[2:4]}"
    return f"https://index.crates.io/{prefix}/{name}"


def stable_versions(name, body):
    versions = {}
    for line in body.splitlines():
        entry = json.loads(line)
        if entry["name"] != name:
            raise ValueError("Unexpected package in registry index")
        if entry["yanked"] is not False or not STABLE.fullmatch(entry["vers"]):
            continue
        if not re.fullmatch("[0-9a-f]{64}", entry["cksum"]) or entry["vers"] in versions:
            raise ValueError("Invalid registry checksum or duplicate version")
        versions[entry["vers"]] = entry["cksum"]
    if not versions:
        raise ValueError("No stable, non-yanked release")
    return versions


def constraint(lock, name, version, latest):
    """Ask Cargo itself. Never classify network or unrelated errors as version constraints."""
    result = subprocess.run(
        ["cargo", "update", "--dry-run", "--offline", "--manifest-path",
         str(Path(lock).with_name("Cargo.toml")), "--package", f"{name}@{version}", "--precise", latest],
        env={**os.environ, "CARGO_TERM_COLOR": "never"}, text=True, capture_output=True, timeout=60)
    if result.returncode == 0:
        raise ValueError(f"{lock}: Cargo accepts {name} {latest}, update and retest")
    # Require the named edge, the exact rejected candidate and the registry.
    reason = re.search(
        rf'^error: failed to select a version for the requirement `{re.escape(name)} = "([^"\n]+)"`\n'
        rf"candidate versions found which didn't match: {re.escape(latest)}\n"
        r"location searched: crates\.io index\nrequired by package `([A-Za-z0-9_-]+) v([^ `\n]+)",
        result.stderr, re.M)
    if result.returncode != 101 or not reason:
        raise ValueError(f"{lock}: cannot confirm restriction for {name} {latest}: {result.stderr[:220]}")
    return dict(requirement=reason[1], parent=reason[2], version=reason[3])


def audit(locks, fetch):
    packages = {}
    for lock, members in locks.items():
        for package in members:
            if "source" not in package:
                continue
            key = (package["name"], package["version"])
            packages.setdefault(key, {})[lock] = package

    def read_index(name):
        try:
            return stable_versions(name, fetch(source(name)))
        except (HTTPException, OSError, ValueError, KeyError, TypeError) as error:
            return str(error) or "Index unavailable"

    names = sorted({name for (name, _), members in packages.items()
                    if all(p["source"] == INDEX for p in members.values())})
    with ThreadPoolExecutor(max_workers=4) as pool:
        indexes = dict(zip(names, pool.map(read_index, names), strict=True))
    results = []
    for (name, version), members in sorted(packages.items()):
        report = dict(crate=name, version=version, locks=sorted(members), current=False)
        results.append(report)
        try:
            if any(p["source"] != INDEX for p in members.values()):
                raise ValueError("Unknown package source")
            report["source"] = source(name)
            versions = indexes[name]
            if isinstance(versions, str):
                raise ValueError(versions)
            if version not in versions:
                raise ValueError("Locked version missing, withdrawn or not stable")
            if any(p.get("checksum") != versions[version] for p in members.values()):
                raise ValueError("Lock checksum differs from the official index")
            latest = max(versions, key=lambda v: tuple(map(int, STABLE.fullmatch(v).groups())))
            report.update(checksum=versions[version], latest_stable=latest, current=version == latest)
            if version != latest:
                report["constraints"] = {lock: constraint(lock, name, version, latest)
                                         for lock in sorted(members)}
        except (OSError, ValueError, subprocess.TimeoutExpired) as error:
            report["error"] = str(error)
    return results
