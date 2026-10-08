#!/usr/bin/env python3
"""Report TUI coverage from a specific test run and fresh runtime profiles."""
import argparse
import json
from pathlib import Path
import re
import subprocess


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--test-log", required=True, type=Path)
    parser.add_argument("--bin-dir", required=True, type=Path)
    parser.add_argument("--profile-dir", required=True, type=Path)
    parser.add_argument("--output", required=True, type=Path)
    args = parser.parse_args()
    objects = [Path(value).resolve() for value in re.findall(
        r"Running .*\(([^)]+/deps/[^)]+)\)", args.test_log.read_text())]
    objects.extend((args.bin_dir / "examples" / name).resolve() for name in
                   ["classic_capture", "runtime_client_probe", "source_compilation_probe"])
    if not objects or any(not path.is_file() for path in objects):
        parser.error("The recorded test executables and TUI examples must exist")
    profiles = sorted(args.profile_dir.glob("*.profraw"))
    if not profiles:
        parser.error("The profile directory contains no execution data")
    sysroot = subprocess.check_output(["rustc", "--print", "sysroot"], text=True).strip()
    version = subprocess.check_output(["rustc", "-vV"], text=True)
    host = next(line.removeprefix("host: ") for line in version.splitlines() if line.startswith("host: "))
    llvm = Path(sysroot) / "lib" / "rustlib" / host / "bin"
    merged = args.output.with_suffix(".profdata")
    subprocess.run([str(llvm / "llvm-profdata"), "merge", "-sparse", "-o", str(merged),
                    *map(str, profiles)], check=True)
    export = [str(llvm / "llvm-cov"), "export", "-format=text", "-summary-only",
              "-instr-profile=" + str(merged), "-ignore-filename-regex=(/libl400/|/l400-[^/]+/|/cl_compiler/|/c400_compiler/|/cob400_compiler/|/.cargo/|/rustc/|/rustlib/|/tests/|/examples/)"]
    for obj in objects:
        export.extend(["-object", str(obj)])
    with args.output.open("w") as output:
        subprocess.run(export, stdout=output, check=True)
    report = json.loads(args.output.read_text())
    for section in report["data"]:
        unexpected = [entry["filename"] for entry in section["files"] if "/os400-tui/" not in entry["filename"]]
        if unexpected:
            parser.error("Coverage includes files outside the TUI: " + ", ".join(unexpected))
    manifest = {"objects": list(map(str, objects)), "profiles": list(map(str, profiles)),
                "scope": "Current TUI tests, real service clients and display captures"}
    args.output.with_name(args.output.stem + "-inputs.json").write_text(json.dumps(manifest, indent=2) + "\n")


if __name__ == "__main__":
    main()
