#!/usr/bin/env python3
"""Compile/inspect ELF entry linker inputs; never link or execute those objects."""
import argparse
import hashlib
import json
from pathlib import Path
import re
import struct
import subprocess


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for option in ["compiler", "runtime-rlib", "dependency-dir", "rustc", "out-dir"]:
        parser.add_argument("--" + option, required=True)
    args = parser.parse_args()
    root = Path(__file__).resolve().parents[3]
    output = Path(args.out_dir).absolute()
    output.mkdir()
    checks = []

    def run(name, argv, expected=0):
        result = subprocess.run(argv, stdin=subprocess.DEVNULL, capture_output=True)
        (output / (name + ".stdout")).write_bytes(result.stdout)
        (output / (name + ".stderr")).write_bytes(result.stderr)
        checks.append({"check": name, "argv": list(map(str, argv)), "exit": result.returncode, "expected": expected})
        (output / "checks.json").write_text(json.dumps(checks, indent=2) + "\n")
        assert result.returncode == expected, (name, result.stderr.decode(errors="replace"))
        return result

    def command(destination, profile="free", prefix="invoice", parameters="PRICE,QTY", results="TOTAL"):
        source = root / ("rpg_frontend/examples/compiler_invoice.rpgle" if profile == "free" else "rpg_frontend/native_example/fixtures/column_control.rpgle")
        return [args.compiler, "--profile", profile, "--prefix", prefix, "--source", str(source),
                "--runtime-rlib", args.runtime_rlib, "--dependency-dir", args.dependency_dir,
                "--rustc", args.rustc, "--out-dir", str(destination), "--artifact", "entry-object",
                "--parameters", parameters, "--results", results]

    for name, parameters, results in [("duplicate", "PRICE,price", "TOTAL"), ("unknown", "Amount.Unit", "TOTAL"),
                                      ("empty-name", "PRICE,,QTY", "TOTAL"), ("result", "PRICE", "MISSING"),
                                      ("count", ",".join(["PRICE"] * 65), "TOTAL")]:
        run(name, command(output / name, parameters=parameters, results=results), 2)
        assert not (output / name).exists()
    for name, kind in [("bad-kind", "program"), ("archive-bindings", "archive")]:
        argv = command(output / name)
        argv[argv.index("--artifact") + 1] = kind
        run(name, argv, 2)
        assert not (output / name).exists()
    artifacts = []
    required = {"l400_clear_status", "l400_set_status_cpf", "l400_sndpgmmsg", "l400_finish_program"}
    for name, profile, prefix, parameters, results in [("free", "free", "invoice", "price,Qty", "Total"),
                                                      ("column", "column", "column", "PHASE", "TOTAL,N,NOTE")]:
        destination = output / name
        run(name + "-compile", command(destination, profile, prefix, parameters, results))
        obj = destination / (prefix + ".entry.o")
        header = obj.read_bytes()[:64]
        assert header[:7] == b"\x7fELF\x02\x01\x01" and struct.unpack_from("<H", header, 16)[0] == 1
        assert obj.stat().st_size <= 16 * 1024 * 1024
        marker = (destination / "BUILD_OK").read_text()
        assert marker.startswith("L400RPGENTRYOBJ1\n") and "BUILT_NOT_LINKED_OR_INSTALLED\n" in marker
        assert f"PARAMETERS {parameters.upper()}\n" in marker and f"RESULTS {results.upper()}\n" in marker
        symbols = run(name + "-symbols", ["readelf", "--symbols", "--wide", str(obj)]).stdout.decode()
        assert re.search(r"\bGLOBAL\s+DEFAULT\s+(?!UND)\S+\s+main$", symbols, re.MULTILINE)
        assert re.search(r"\bGLOBAL\s+DEFAULT\s+(?!UND)\S+\s+" + prefix + r"_invoke$", symbols, re.MULTILINE)
        undefined = run(name + "-undefined", ["nm", "--undefined-only", str(obj)]).stdout.decode()
        unresolved = {line.split()[-1] for line in undefined.splitlines()}
        assert required <= unresolved  # Actual unresolved imports, no fake runtime definitions.
        generated = (destination / (prefix + ".rs")).read_text()
        assert "Program::compile(" not in generated and "L400_RUNTIME_FD" not in generated and "RuntimeSession" not in generated
        if profile == "free":
            run("header-C-syntax", ["cc", "-std=c11", "-Wall", "-Wextra", "-Werror", "-pedantic", "-fsyntax-only",
                                    "-I", str(destination), str(root / "rpg_frontend/tests/native_compiler/invoice.c")])
        before = {p.name: hashlib.sha256(p.read_bytes()).hexdigest() for p in destination.iterdir()}
        run(name + "-existing-output", command(destination, profile, prefix, parameters, results), 2)
        assert before == {p.name: hashlib.sha256(p.read_bytes()).hexdigest() for p in destination.iterdir()}
        artifacts.append({"profile": profile, "path": str(obj), "bytes": obj.stat().st_size,
                          "sha256": hashlib.sha256(obj.read_bytes()).hexdigest(), "machine": struct.unpack_from("<H", header, 18)[0],
                          "required_runtime_imports": sorted(required), "main_and_C_entry_defined": True})
    broken = output / "invalid.rlib"
    broken.write_bytes(b"invalid compiler input\n")
    argv = command(output / "rustc-failure")
    argv[argv.index("--runtime-rlib") + 1] = str(broken)
    result = run("rustc-failure", argv, 2)
    assert not result.stdout and not (output / "rustc-failure/BUILD_OK").exists()
    assert (output / "rustc-failure/rustc.stderr").stat().st_size > 0
    summary = {"steps": len(checks), "artifacts": artifacts, "entry_linked": False, "entry_executed": False,
               "installed_or_registered": False, "runtime_or_F09_executed": False,
               "scope": "actual Rustc ELF ET_REL production/inspection and pure binding tests, not installed module/program acceptance"}
    (output / "summary.json").write_text(json.dumps(summary, indent=2) + "\n")
    print(f"PASS: {len(checks)} object/compiler/bounds/header checks; two actual ELF entries and unresolved existing FFI imports; neither linked nor executed")


if __name__ == "__main__":
    main()
