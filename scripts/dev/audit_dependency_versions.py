#!/usr/bin/env python3
"""Read official stable versions; never installs packages or bypasses access errors.

Run from the repository root. The report distinguishes direct declarations,
resolved lockfiles, documented exceptions and unavailable official sources.
It does not certify optional feature builds or full/kernel gates.
"""
import argparse
from concurrent.futures import ThreadPoolExecutor
import json
from pathlib import Path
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


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    declarations = {}
    for path in Path(".").rglob("Cargo.toml"):
        if any(part in {"target", ".git", "output"} for part in path.parts):
            continue
        manifest = tomllib.loads(path.read_text())
        for section in ["dependencies", "build-dependencies", "dev-dependencies"]:
            for name, declaration in manifest.get(section, {}).items():
                if isinstance(declaration, dict) and "path" in declaration:
                    continue
                actual = declaration.get("package", name) if isinstance(declaration, dict) else name
                version = declaration.get("version") if isinstance(declaration, dict) else declaration
                declarations.setdefault(actual, []).append({"manifest": str(path), "version": version})
    locks = {}
    for path in [Path("Cargo.lock"), Path("cl_compiler/Cargo.lock")]:
        packages = tomllib.loads(path.read_text())["package"]
        locks[str(path)] = packages

    llvm_manifest = tomllib.loads(Path("cl_compiler/clc/Cargo.toml").read_text())
    selected_llvm22 = "llvm22-1" in llvm_manifest["dependencies"]["inkwell"].get("features", [])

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
            if name == "llvm-sys" and not report["declarations_current"] and selected_llvm22 and latest.startswith("231.") and all(declaration_version(d["version"]).startswith("221.") for d in declared):
                report["exception"] = "Selected optional LLVM 22 ABI retained; Inkwell 0.11 supports LLVM 23 but that native toolchain/adaptation is not prepared or qualified here. See docs/DEPENDENCIES.md; not an accepted upgrade/gate."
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
    errors = [c["crate"] for c in crates if "error" in c or not c.get("declarations_current") and "exception" not in c]
    if not rust.get("current"):
        errors.append("rust")
    report = {"rust": rust, "crates": crates, "unresolved": errors, "limits": "Direct crates and compatible lock resolution; platform packages audited separately; no feature/gate acceptance."}
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(json.dumps(report, indent=2) + "\n")
    print(json.dumps({"direct_crates": len(crates), "unresolved": errors, "rust": rust}, indent=2))
    return 1 if errors else 0


if __name__ == "__main__":
    raise SystemExit(main())
