#!/usr/bin/env python3
"""Real service data -> real producer -> ELF inspection; no worker/ELF execution."""
import argparse
import hashlib
import json
from pathlib import Path
import subprocess


def sha(path):
    with Path(path).open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    for name in ["planner", "compiler", "frontend-rlib", "frontend-dependencies", "runtime-rlib", "runtime-dependencies", "rustc", "out-dir"]:
        ap.add_argument("--" + name, required=True)
    args = ap.parse_args()
    root = Path(__file__).resolve().parents[3]
    out = Path(args.out_dir).absolute()
    out.mkdir()
    config = {key: getattr(args, key) for key in ["compiler", "rustc", "frontend_rlib", "frontend_dependencies", "runtime_rlib", "runtime_dependencies"]}
    config.update(frontend_sha256=sha(args.frontend_rlib), runtime_sha256=sha(args.runtime_rlib))
    config_file = out / "toolchain fixture.json"
    config_file.write_text(json.dumps(config))
    checks = []

    def run(name, argv, cwd=out, expected=0):
        result = subprocess.run(list(map(str, argv)), cwd=cwd, stdin=subprocess.DEVNULL, capture_output=True)
        (out / (name + ".stdout")).write_bytes(result.stdout)
        (out / (name + ".stderr")).write_bytes(result.stderr)
        checks.append({"name": name, "argv": list(map(str, argv)), "cwd": str(cwd), "exit": result.returncode, "expected": expected})
        (out / "checks.json").write_text(json.dumps(checks, indent=2) + "\n")
        assert result.returncode == expected, (name, result.stderr.decode(errors="replace"))
        return result

    for name, original, options, profile in [
        ("free", root / "rpg_frontend/examples/compiler_invoice.rpgle", "SRCFMT(*FREE) PARMVAR(PRICE QTY) RESULTVAR(TOTAL)", "free"),
        ("column", root / "rpg_frontend/native_example/fixtures/column_control.rpgle", "SRCFMT(*COLUMN) PARMVAR(PHASE) RESULTVAR(TOTAL N NOTE)", "column"),
    ]:
        work = out / (name + " staging")
        work.mkdir()
        source = work / "source.rpgle"
        source.write_bytes(original.read_bytes())
        plan_file = work / "plan.json"
        run(name + "-service-plan", [args.planner, source, config_file, options, plan_file])
        plan = json.loads(plan_file.read_text())
        assert not plan["worker_executed"] and not plan["trusted_path_policy_exercised"]
        assert plan["source_sha256"] == sha(source)
        assert f"PROFILE {profile}\n" in plan["descriptor"]
        (work / "entry.bindings").write_text(plan["descriptor"])
        argv = [plan["compiler"], *plan["arguments"]]
        run(name + "-real-producer", argv, work)
        elf = work / "program"
        run(name + "-ELF-header", ["readelf", "--file-header", elf])
        symbols = run(name + "-real-FFI", ["nm", "--defined-only", elf]).stdout.decode()
        assert {"l400_clear_status", "l400_finish_program", "l400_set_status_cpf", "l400_sndpgmmsg"} <= {s.split()[-1] for s in symbols.splitlines()}
        before = sha(elf)
        run(name + "-no-overwrite", argv, work, 2)
        assert sha(elf) == before
        stale = dict(plan)
        stale["arguments"] = ["changed-program" if s == "program" else s for s in plan["arguments"]]
        # Mutate source by one byte without changing length; old descriptor stays.
        raw = source.read_bytes()
        source.write_bytes(bytes([raw[0] ^ 1]) + raw[1:])
        rejection = run(name + "-stale-source", [plan["compiler"], *stale["arguments"]], work, 2)
        assert b"Source changed" in rejection.stderr and not (work / "changed-program").exists()
        source.write_bytes(raw)
        bad_pin = [*stale["arguments"]]
        bad_pin[bad_pin.index("--runtime-sha256") + 1] = "0" * 64
        rejection = run(name + "-runtime-pin", [plan["compiler"], *bad_pin], work, 2)
        assert b"SHA256 differs" in rejection.stderr and not (work / "changed-program").exists()

    source = out / "free staging/source.rpgle"
    for name, options in [("traditional-fixed", "SRCFMT(*FIXED)"), ("duplicate", "PARMVAR(A A)"), ("module", "MODULE(QGPL/M)")]:
        plan_file = out / (name + ".json")
        run(name + "-plan-rejection", [args.planner, source, config_file, options, plan_file], expected=2)
        assert not plan_file.exists()
    summary = {"steps": len(checks), "actual_request_descriptor_argv_and_real_runtime_link": True,
               "profiles": ["free", "column"], "worker_executed": False, "trusted_configuration_activated": False,
               "programs_executed": False, "installed_publication_CALL_or_F09": False}
    (out / "summary.json").write_text(json.dumps(summary, indent=2) + "\n")
    print(json.dumps(summary))


if __name__ == "__main__":
    main()
