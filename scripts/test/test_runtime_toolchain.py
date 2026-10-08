#!/usr/bin/env python3
"""Run native runtime/toolchain integration against one set of prebuilt artifacts."""
import argparse
import json
import os
from pathlib import Path
import subprocess


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--bin-dir", type=Path, default=Path("target/debug"))
    parser.add_argument("--toolchain-bin-dir", type=Path)
    parser.add_argument("--cobol-toolchain-root", type=Path)
    parser.add_argument("--evidence-dir", type=Path, default=Path("output/validation"))
    parser.add_argument("--profile-dir", type=Path, help="Collect profiles from instrumented service binaries")
    args = parser.parse_args()
    root = Path(__file__).resolve().parents[2]
    binaries = args.bin_dir.resolve()
    toolchain = (args.toolchain_bin_dir or args.bin_dir).resolve()
    evidence = args.evidence_dir.resolve()
    evidence.mkdir(parents=True, exist_ok=True)
    env = {**os.environ, "PYTHONDONTWRITEBYTECODE": "1"}
    if args.profile_dir:
        profiles = args.profile_dir.resolve()
        profiles.mkdir(parents=True, exist_ok=True)
        env["LLVM_PROFILE_FILE"] = str(profiles / "linux400-%p-%8m.profraw")
    if args.cobol_toolchain_root:
        cob = args.cobol_toolchain_root.resolve()
        env.update({"COBC": str(cob / "usr/bin/cobc"),
                    "COB_CONFIG_DIR": str(cob / "usr/share/gnucobol/config"),
                    "COB_COPY_DIR": str(cob / "usr/share/gnucobol/copy"),
                    "COB_CFLAGS": f"-std=gnu17 -I{cob / 'usr/include'}",
                    "COB_LIBS": f"-L{cob / 'usr/lib/x86_64-linux-gnu'} -lcob",
                    "LD_LIBRARY_PATH": str(cob / "usr/lib/x86_64-linux-gnu")})
    for directory, names in [(binaries, ["l400-runtime", "l400-session", "l400cmd", "l400-dds",
                                         "examples/runtime_client_probe", "examples/source_compilation_probe"]),
                             (toolchain, ["c400c", "clc", "cob400c", "libl400.a"])]:
        for name in names:
            if not (directory / name).is_file():
                parser.error(f"Missing prebuilt artifact: {directory / name}")
    common = ["--bin-dir", str(binaries), "--toolchain-bin-dir", str(toolchain)]
    compile_args = common.copy()
    if args.cobol_toolchain_root:
        compile_args += ["--cobol-toolchain-root", str(args.cobol_toolchain_root.resolve())]
    cases = [
        ("service-compilation", "test_service_compilation.py", compile_args),
        ("compiler-identity", "test_compiler_identity.py", ["--bin-dir", str(binaries)]),
        ("runtime-identity", "test_runtime_identity.py", ["--bin-dir", str(binaries)]),
        ("dds-compiler", "test_dds_compiler.py", ["--compiler", str(binaries / "l400-dds")]),
        ("runtime-database", "test_runtime_database.py",
         common + ["--clients", "--authorities", "--catalog", "--cobol", "--records", "--dds", "--call"]),
    ]
    results = {}
    summary = evidence / "runtime-toolchain.json"
    summary.unlink(missing_ok=True)
    for label, script, arguments in cases:
        report = evidence / f"{label}.json"
        report.unlink(missing_ok=True)
        command = ["python3", str(root / "scripts/test" / script), *arguments,
                   "--evidence", str(report)]
        print(f"RUN {label}", flush=True)
        with (evidence / f"{label}.log").open("w") as log:
            result = subprocess.run(command, cwd=root, env=env, stdout=log, stderr=subprocess.STDOUT)
        if result.returncode:
            raise SystemExit(f"FAILED {label}: see {evidence / (label + '.log')}")
        data = json.loads(report.read_text())
        results[label] = len(data.get("checks", []))
        print(f"PASS {label}: {results[label]} checks", flush=True)
    summary.write_text(json.dumps({"scope": "Native service integration; excludes ISO and operational acceptance",
                                   "result": "passed", "checks": results,
                                   "bin_dir": str(binaries), "toolchain_bin_dir": str(toolchain)}, indent=2) + "\n")


if __name__ == "__main__":
    main()
