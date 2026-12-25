#!/usr/bin/env python3
"""Report TUI coverage from a specific test run and fresh runtime profiles."""
import argparse
import hashlib
import json
from pathlib import Path
import re
import subprocess


def test_executables(log, bin_dir):
    """Resolve exactly the test harnesses printed by cargo test -p os400-tui."""
    root = bin_dir.resolve()
    found = {}
    for line in log.splitlines():
        if not line.lstrip().startswith("Running "):
            continue
        match = re.fullmatch(r"\s*Running (?:unittests )?(.+?\.rs) \((.+)\)\s*", line)
        if not match:
            raise ValueError(f"Unrecognized Cargo test entry: {line}")
        source, raw = match.groups()
        expected = "os400_tui" if source in ("src/lib.rs", "src/main.rs") else Path(source).stem
        path = Path(raw).resolve()
        target = re.fullmatch(r"(.+)-([0-9a-f]{16})", path.name)
        if not target or target[1] != expected:
            raise ValueError(f"Unexpected TUI test target for {source}: {path}")
        # Cargo can place harnesses in deps/ or in a per-unit build output.
        if path.parent not in (root / "deps", root / "build/os400-tui" / target[2] / "out"):
            raise ValueError(f"Unexpected Cargo test directory: {path}")
        if source in found or path in found.values():
            raise ValueError(f"Multiple test runs in one coverage input: {source}")
        found[source] = path
    if not found:
        raise ValueError("No TUI test executable recorded by Cargo")
    return list(found.values())


def llvm_tools(directory):
    version = subprocess.check_output(["rustc", "-vV"], text=True)
    metadata = dict(line.split(": ", 1) for line in version.splitlines() if ": " in line)
    expected = metadata["LLVM version"]
    if directory is None:
        sysroot = subprocess.check_output(["rustc", "--print", "sysroot"], text=True).strip()
        directory = Path(sysroot) / "lib/rustlib" / metadata["host"] / "bin"
    directory = directory.resolve()
    for name in ("llvm-profdata", "llvm-cov"):
        output = subprocess.check_output([str(directory / name), "--version"], text=True)
        actual = re.search(r"\bLLVM version (\d+\.\d+\.\d+)\b", output)
        if not actual or actual[1] != expected:
            raise ValueError(f"{name} must match rustc LLVM {expected}")
    return directory, expected


def validate(report):
    files = [entry for section in report["data"] for entry in section["files"]]
    if not files or not any(entry["summary"]["lines"]["covered"] for entry in files):
        raise ValueError("No measured TUI lines in the selected profiles")
    for entry in files:
        if not re.search(r"(^|/)os400-tui/src/", entry["filename"]):
            raise ValueError("Coverage includes files outside the TUI: " + entry["filename"])


def digest(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--test-log", required=True, type=Path)
    parser.add_argument("--bin-dir", required=True, type=Path)
    parser.add_argument("--profile-dir", required=True, type=Path)
    parser.add_argument("--output", required=True, type=Path)
    parser.add_argument("--llvm-bin", type=Path, help="Directory with both LLVM tools matching rustc")
    parser.add_argument("--terminal", action="store_true", help="Include the profiled os400-tui binary")
    args = parser.parse_args()
    try:
        objects = test_executables(args.test_log.read_text(), args.bin_dir)
        objects.extend((args.bin_dir / "examples" / name).resolve() for name in
                       ["classic_capture", "runtime_client_probe", "source_compilation_probe"])
        if args.terminal:
            objects.append((args.bin_dir / "os400-tui").resolve())
        for obj in objects:
            if not obj.is_file():
                raise ValueError(f"Missing coverage binary: {obj}")
        profiles = sorted(args.profile_dir.resolve().glob("*.profraw"))
        if not profiles or any(not path.is_file() or not path.stat().st_size for path in profiles):
            raise ValueError("Expected nonempty raw coverage profiles")
        llvm, version = llvm_tools(args.llvm_bin)
        merged = args.output.with_suffix(".profdata")
        subprocess.run([str(llvm / "llvm-profdata"), "merge", "-sparse", "-o", str(merged),
                        *map(str, profiles)], check=True)
        export = [str(llvm / "llvm-cov"), "export", "-format=text", "-summary-only",
                  "-instr-profile=" + str(merged), "-include-filename-regex=(^|/)os400-tui/src/"]
        for obj in objects:
            export.extend(["-object", str(obj)])
        raw = subprocess.check_output(export)
        validate(json.loads(raw))
        manifest = {
            "objects": list(map(str, objects)), "profiles": list(map(str, profiles)),
            "llvm_version": version, "test_log_sha256": digest(args.test_log),
            "objects_sha256": {str(obj): digest(obj) for obj in objects},
            "profiles_sha256": {str(path): digest(path) for path in profiles},
            "profdata_sha256": digest(merged), "report_sha256": hashlib.sha256(raw).hexdigest(),
            "scope": "TUI source files measured by the supplied profiles",
        }
        args.output.write_bytes(raw)
        args.output.with_name(args.output.stem + "-inputs.json").write_text(json.dumps(manifest, indent=2) + "\n")
    except (OSError, ValueError, subprocess.CalledProcessError) as error:
        parser.error(str(error))


if __name__ == "__main__":
    main()
