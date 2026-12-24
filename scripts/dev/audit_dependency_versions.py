#!/usr/bin/env python3
"""Read official stable versions; never installs packages or bypasses access errors.

Run from the repository root. The report distinguishes direct declarations,
resolved lockfiles, documented exceptions and unavailable official sources.
It does not certify optional feature builds or full/kernel gates.
"""
import argparse
from concurrent.futures import ThreadPoolExecutor
import json
import os
from pathlib import Path
import re
import subprocess
import tomllib
from urllib.request import Request, urlopen


def fetch(url):
    request = Request(url, headers={"User-Agent": "linux400-stable-dependency-audit"})
    with urlopen(request, timeout=30) as response:
        return response.read()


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


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--check-locks", action="store_true",
                        help="Run a read-only Cargo resolution for every lockfile")
    args = parser.parse_args()
    declarations = {}
    locks = {}
    for path in cargo_files():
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
        rust["current"] = rust["latest_stable"].startswith(rust["pin"] + " ") and rust["installed"].startswith("rustc " + rust["pin"] + " ")
    except Exception as error:
        rust["error"] = str(error)
    errors = [c["crate"] for c in crates if "error" in c or not c.get("declarations_current")]
    if not rust.get("current"):
        errors.append("rust")
    checks = {lock: check_lock(Path(lock)) for lock in locks} if args.check_locks else None
    if checks is not None:
        errors.extend(name for name, result in checks.items() if not result["current"])
    report = {"rust": rust, "crates": crates, "unresolved": errors, "lock_checks": checks,
              "limits": "Direct stable releases. Cargo checks compatible resolutions only when requested. Review constrained versions, platform packages and optional feature tests separately."}
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(json.dumps(report, indent=2) + "\n")
    print(json.dumps({"direct_crates": len(crates), "locks_checked": len(checks or {}),
                      "unresolved": errors, "rust": rust}, indent=2))
    return 1 if errors else 0


if __name__ == "__main__":
    raise SystemExit(main())
