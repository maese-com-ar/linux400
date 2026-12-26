#!/usr/bin/env python3
"""Actual offline RPG package/stage/link tests; never run the generated programs."""
import argparse
import hashlib
import importlib.util
import json
from pathlib import Path
import subprocess
import sys

SCRIPT = Path(__file__).resolve().parents[1] / "build/package_rpg_toolchain.py"
SPEC = importlib.util.spec_from_file_location("rpg_package", SCRIPT)
PKG = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(PKG)


def sha(path):
    with Path(path).open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


class HashStream:
    def __init__(self):
        self.hash = hashlib.sha256()
        self.bytes = 0

    def write(self, data):
        self.hash.update(data)
        self.bytes += len(data)
        return len(data)


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    for name in ["producer", "frontend-rlib", "frontend-dependencies", "runtime-rlib", "runtime-dependencies", "rustc", "planner", "source-commit", "out-dir"]:
        ap.add_argument("--" + name, required=True)
    args = ap.parse_args()
    root = Path(args.out_dir).absolute()
    root.mkdir()
    project = SCRIPT.parents[2]
    package = root / "package"
    stage = root / "stage"
    checks = []

    def run(name, argv, expected=0, cwd=root):
        result = subprocess.run(list(map(str, argv)), cwd=cwd, stdin=subprocess.DEVNULL, capture_output=True)
        (root / (name + ".stdout")).write_bytes(result.stdout)
        (root / (name + ".stderr")).write_bytes(result.stderr)
        checks.append({"check": name, "argv": list(map(str, argv)), "exit": result.returncode, "expected": expected})
        (root / "checks.json").write_text(json.dumps(checks, indent=2) + "\n")
        assert result.returncode == expected, (name, result.stderr.decode(errors="replace"), result.stdout.decode(errors="replace"))
        return result

    pins = {name: sha(getattr(args, attr)) for name, attr in [("producer", "producer"), ("frontend", "frontend_rlib"), ("runtime", "runtime_rlib"), ("rustc", "rustc")]}
    expected = root / "pins.json"
    expected.write_text(json.dumps(pins))
    target = run("Rustc-native-target", [args.rustc, "--version", "--verbose"]).stdout.decode().split("host: ")[1].splitlines()[0]
    command = [sys.executable, "-B", SCRIPT]
    run("package-build", [*command, "--report", root / "build-report.json", "build", "--producer", args.producer,
                          "--frontend-rlib", args.frontend_rlib, "--frontend-dependencies", args.frontend_dependencies,
                          "--runtime-rlib", args.runtime_rlib, "--runtime-dependencies", args.runtime_dependencies,
                          "--rustc", args.rustc, "--expected", expected, "--source-commit", args.source_commit, "--target", target,
                          "--free-source", project / "rpg_frontend/examples/compiler_invoice.rpgle",
                          "--column-source", project / "rpg_frontend/native_example/fixtures/column_control.rpgle", "--destination", package])
    build = json.loads((root / "build-report.json").read_text())
    assert build["result"] == "PASS" and len(build["programs"]) == 2 and not build["ELFs_executed"]
    first, second = HashStream(), HashStream()
    PKG.archive(package, first)
    PKG.archive(package, second)
    assert first.hash.hexdigest() == second.hash.hexdigest() and first.bytes == second.bytes
    run("stage-native-package", [*command, "stage", "--package", package, "--destination", stage, "--target", target])
    run("verify-staged-native-links", [*command, "--report", root / "verify-report.json", "verify", "--package", stage, "--target", target, "--check-link", "--rustc", args.rustc])
    run("refuse-existing-stage", [*command, "stage", "--package", package, "--destination", stage, "--target", target], 1)
    run("refuse-cross-target", [*command, "stage", "--package", package, "--destination", root / "wrong-target", "--target", "aarch64-unknown-linux-musl" if target.startswith("x86_64") else "x86_64-unknown-linux-musl"], 1)
    assert not (root / "wrong-target").exists()
    candidate = root / "candidate.json"
    run("candidate-only", [*command, "candidate", "--package", stage, "--prefix", stage, "--rustc-path", args.rustc, "--output", candidate])
    config = json.loads(candidate.read_text())
    assert set(config) == {"rpg"}
    config_file = root / "flat-config.json"
    config_file.write_text(json.dumps(config["rpg"]))
    work = root / "existing-contract"
    work.mkdir()
    source = work / "source.rpgle"
    source.write_bytes((stage / "probes/free.rpgle").read_bytes())
    plan_file = work / "plan.json"
    run("existing-Rust-config-descriptor-argv", [args.planner, source, config_file,
        "SRCFMT(*FREE) PARMVAR(PRICE QTY) RESULTVAR(TOTAL)", plan_file])
    plan = json.loads(plan_file.read_text())
    assert not plan["worker_executed"] and not plan["trusted_path_policy_exercised"]
    (work / "entry.bindings").write_text(plan["descriptor"])
    run("candidate-real-producer-link", [plan["compiler"], *plan["arguments"]], cwd=work)
    PKG.elf((work / "program").read_bytes(), target)
    program = {"sha256": sha(work / "program"), "bytes": (work / "program").stat().st_size, "executed": False}
    manifest_path = stage / "manifest.json"
    original_manifest = manifest_path.read_bytes()
    manifest = json.loads(original_manifest)
    dependency = next(name for name in manifest["files"] if name.startswith("deps/"))
    original_dependency = (stage / dependency).read_bytes()
    assert (stage / dependency).stat().st_ino != (package / dependency).stat().st_ino
    (stage / dependency).write_bytes(original_dependency + b"changed")
    failed = run("reject-changed-dependency", [*command, "verify", "--package", stage], 1)
    assert b"mismatch" in failed.stdout
    assert sha(package / dependency) == manifest["files"][dependency]["sha256"]
    (stage / dependency).write_bytes(original_dependency)
    manifest["rustc"]["sha256"] = "0" * 64
    manifest_path.write_bytes(PKG.canonical(manifest))
    failed = run("reject-different-Rustc", [*command, "verify", "--package", stage, "--check-link", "--rustc", args.rustc], 1)
    assert b"Rustc identity differs" in failed.stdout
    manifest_path.write_bytes(original_manifest)
    assert PKG.verify(package) == PKG.verify(stage)
    summary = {"checks": len(checks), "build_link_profiles": len(build["programs"]),
               "payload_files": len(manifest["files"]), "target": target,
               "deterministic_tar": {"bytes": first.bytes, "sha256": first.hash.hexdigest(), "matching_streams": 2, "disk_archives_created": 0},
               "linked_programs_not_executed": 5, "existing_Rust_config_descriptor_argv_verified": True,
               "candidate_program": program, "immutable_stage_independence_verified": True,
               "worker_or_config_catalog_activation_publication_CALL_F09": False}
    (root / "summary.json").write_text(json.dumps(summary, indent=2) + "\n")
    print(json.dumps(summary))


if __name__ == "__main__":
    main()
