#!/usr/bin/env python3
"""Build final ELF with real matching runtime/frontend; inspect it, never execute it."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import struct
import subprocess


def digest(path):
    with Path(path).open("rb") as file:
        return hashlib.file_digest(file, "sha256").hexdigest()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for option in ["compiler", "frontend-rlib", "frontend-dependencies", "runtime-rlib", "runtime-dependencies", "rustc", "out-dir"]:
        parser.add_argument("--" + option, required=True)
    parser.add_argument("--old-runtime-rlib")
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

    pins = {"frontend": digest(args.frontend_rlib), "runtime": digest(args.runtime_rlib)}

    def command(source, bindings, destination):
        return [args.compiler, "--input", str(source), "--output", str(destination), "--bindings", str(bindings),
                "--frontend-rlib", args.frontend_rlib, "--frontend-dependencies", args.frontend_dependencies,
                "--frontend-sha256", pins["frontend"], "--runtime-rlib", args.runtime_rlib,
                "--runtime-dependencies", args.runtime_dependencies, "--runtime-sha256", pins["runtime"], "--rustc", args.rustc]

    run("help", [args.compiler, "--help"])
    builds = []
    for name, profile, params, results, original in [
        ("invoice", "free", "PRICE,QTY", "TOTAL", root / "rpg_frontend/examples/compiler_invoice.rpgle"),
        ("column", "column", "PHASE", "TOTAL,N,NOTE", root / "rpg_frontend/native_example/fixtures/column_control.rpgle"),
    ]:
        source = output / (name + " source.rpgle")
        source.write_bytes(original.read_bytes())
        captured = run(name + "-capture", [args.compiler, "--mode", "capture", "--input", str(source),
                                           "--profile", profile, "--prefix", name, "--parameters", params, "--results", results])
        bindings = output / (name + ".bindings")
        bindings.write_bytes(captured.stdout)
        assert f"SOURCE_SHA256 {digest(source)}\n".encode() in captured.stdout
        program = output / (name + " program")
        run(name + "-link", command(source, bindings, program))
        header = program.read_bytes()[:64]
        assert header[:7] == b"\x7fELF\x02\x01\x01" and struct.unpack_from("<H", header, 16)[0] in [2, 3]
        assert struct.unpack_from("<Q", header, 24)[0] != 0
        metadata = program.stat()
        assert metadata.st_nlink == 1 and metadata.st_mode & 0o111 and metadata.st_mode & 0o6000 == 0
        assert not any(n.startswith("user.l400") for n in os.listxattr(program))
        symbols = run(name + "-symbols", ["nm", "--defined-only", str(program)]).stdout.decode()
        names = {line.split()[-1] for line in symbols.splitlines()}
        required = {"main", "l400_finish_program", "l400_set_status_cpf", "l400_sndpgmmsg", "l400_clear_status"}
        assert required <= names
        run(name + "-ELF", ["readelf", "--file-header", "--dynamic", str(program)])
        before = digest(program)
        assert not run(name + "-existing", command(source, bindings, program), 2).stdout
        assert digest(program) == before
        builds.append({"profile": profile, "source": str(source), "bindings": str(bindings), "program": str(program),
                       "bytes": program.stat().st_size, "sha256": before, "entry_point": struct.unpack_from("<Q", header, 24)[0],
                       "defined_actual_runtime_symbols": sorted(required - {"main"}), "executed": False, "catalog_attributes": False})
    first = builds[0]
    source = Path(first["source"])
    bindings = Path(first["bindings"])
    changed = output / "changed.rpgle"
    changed.write_bytes(source.read_bytes().replace(b"12.50", b"19.50"))
    stale = run("stale-source", command(changed, bindings, output / "stale"), 2)
    assert b"Source changed" in stale.stderr and not (output / "stale").exists()
    argv = command(source, bindings, output / "bad-pin")
    argv[argv.index("--runtime-sha256") + 1] = "0" * 64
    bad_pin = run("bad-runtime-pin", argv, 2)
    assert b"SHA256 differs" in bad_pin.stderr and not (output / "bad-pin").exists()
    bad_source = output / "invalid.rpgle"
    bad_source.write_bytes(source.read_bytes().replace(b"Total=Amount(Price:Qty);", b"Total=;"))
    diagnostic = run("source-diagnostic", [args.compiler, "--mode", "capture", "--input", str(bad_source),
                                          "--profile", "free", "--prefix", "invoice", "--parameters", "PRICE,QTY", "--results", "TOTAL"], 2)
    assert not diagnostic.stdout and f"{bad_source}:6:7: error:".encode() in diagnostic.stderr
    old_result = "NOT_EXECUTED_NOT_PROVIDED"
    if args.old_runtime_rlib:
        old = Path(args.old_runtime_rlib)
        argv = command(source, bindings, output / "incompatible")
        argv[argv.index("--runtime-rlib") + 1] = str(old)
        argv[argv.index("--runtime-sha256") + 1] = digest(old)
        rejected = run("incompatible-real-runtime", argv, 2)
        assert b"compilation/link failed" in rejected.stderr and not (output / "incompatible").exists()
        failed_work = [p for p in output.glob(".rpg400c-*") if p.is_dir()]
        assert len(failed_work) == 1
        error = (failed_work[0] / "rustc.stderr").read_text()
        assert "E0514" in error or "l400_finish_program" in error or "incompatible" in error
        old_result = "REJECTED_BY_REAL_RUSTC_NO_OUTPUT"
    assert pins == {"frontend": digest(args.frontend_rlib), "runtime": digest(args.runtime_rlib)}
    summary = {"steps": len(checks), "builds": builds, "library_pins": pins, "old_runtime": old_result,
               "real_runtime_link": True, "programs_executed": False, "installed_registration_or_runtime": False,
               "F09_executed": False, "scope": "actual final ELF producer/link only; no installed acceptance or fake runtime"}
    (output / "summary.json").write_text(json.dumps(summary, indent=2) + "\n")
    print(f"PASS: {len(checks)} producer/capture/pin/ELF checks; two final ELFs linked to actual runtime, neither executed or installed")


if __name__ == "__main__":
    main()
