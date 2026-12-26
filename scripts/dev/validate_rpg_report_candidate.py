#!/usr/bin/env python3
"""Offline native RPG report fixture and related caller checks; no installation."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess


ROOT = Path(__file__).resolve().parents[2]
LOCKS = ("Cargo.lock", "rpg_frontend/Cargo.lock", "source_tools/Cargo.lock")
NATIVE_TEST = (
    "service::spool::language_report_tests::rpg_program_tests::"
    "native_rpg_report_main_compiles_and_producer_submits_consistent_pages_with_typed_inputs"
)


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def require(condition, message):
    if not condition:
        raise ValueError(message)


def git(*args):
    return subprocess.check_output(["git", *args], cwd=ROOT, text=True).strip()


def artifacts(path):
    values = [json.loads(line) for line in path.read_text().splitlines()]
    require(any(v.get("reason") == "build-finished" and v.get("success") for v in values),
            "Cargo did not report a successful build")
    return [v for v in values if v.get("reason") == "compiler-artifact"]


def unique(values, name):
    require(len(values) == 1, f"Expected one unambiguous {name} artifact, got {len(values)}")
    return values[0]


def rlib(artifact):
    return Path(unique([p for p in artifact["filenames"] if p.endswith(".rlib")],
                       artifact["target"]["name"])).resolve()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("evidence", type=Path, help="New directory outside the checkout")
    args = parser.parse_args()
    output = args.evidence.resolve()
    require(not output.is_relative_to(ROOT), "Keep evidence outside the clean checkout")
    require(not output.exists(), "Preserve existing evidence; choose a new directory")
    require(not git("status", "--porcelain"), "A clean source checkout is required")
    for tool in ("cargo", "rustc", "cc", "nm"):
        require(shutil.which(tool) is not None, f"Missing configured tool: {tool}")
    require(not any(n.startswith("CARGO_FEATURE_NATIVE_") for n in os.environ),
            "Ambient native features require separate environment review")
    output.mkdir(mode=0o700, parents=True)
    (output / "build").mkdir(mode=0o700)
    (output / "native-evidence").mkdir(mode=0o700)
    report = {"result": "FAIL", "scope": "PRIVATE_IN_PROCESS_RPG_REPORT_FIXTURE",
              "source_commit": git("rev-parse", "HEAD"), "commands": [],
              "locks_before": {p: digest(ROOT / p) for p in LOCKS},
              "native_features_enabled": False, "installed_acceptance": False,
              "main_ELF_executed": False, "external_database": False}
    env = os.environ.copy()
    for name in ("L400_RUNTIME_SOCKET", "L400_RUNTIME_FD", "L400_ROOT",
                 "L400_RUN_DIR", "L400_SPOOL_DIR"):
        env.pop(name, None)
    env.update(CARGO_NET_OFFLINE="true", CARGO_BUILD_JOBS="1")
    env.setdefault("CARGO_TARGET_DIR", str(output / "target"))

    def run(label, argv, cargo_json=False):
        item = {"label": label, "argv": argv}
        report["commands"].append(item)
        stdout = output / (label + (".jsonl" if cargo_json else ".log"))
        stderr = output / (label + ".stderr")
        with stdout.open("x") as out, stderr.open("x") as err:
            result = subprocess.run(argv, cwd=ROOT, env=env, stdout=out, stderr=err,
                                    timeout=300, check=False)
        item.update(exit=result.returncode, stdout_sha256=digest(stdout),
                    stderr_sha256=digest(stderr))
        require(result.returncode == 0, f"{label} failed ({result.returncode}); inspect logs")
        return stdout

    try:
        run("rust-version", ["rustc", "--version"])
        run("cargo-version", ["cargo", "--version"])
        runtime = artifacts(run("runtime-build", ["cargo", "build", "-p", "l400", "--lib",
            "--no-default-features", "--locked", "--offline",
            "--message-format=json-render-diagnostics"], cargo_json=True))
        core = unique([v for v in runtime if v["target"]["name"] == "l400"
                       and not v["profile"]["test"] and v["features"] == []], "runtime")
        frontend = unique([v for v in runtime if v["target"]["name"] == "l400_rpg_frontend"
                           and v["profile"] == core["profile"] and v["features"] == []],
                          "frontend matching the runtime profile")
        producer = artifacts(run("producer-build", ["cargo", "build", "--manifest-path",
            "source_tools/Cargo.toml", "--bin", "rpg400c", "--locked", "--offline",
            "--message-format=json-render-diagnostics"], cargo_json=True))
        tool = unique([v for v in producer if v["target"]["name"] == "rpg400c"
                       and v.get("executable")], "rpg400c")
        sysroot = run("rust-sysroot", ["rustc", "--print", "sysroot"]).read_text().strip()
        paths = {"L400_PRTF_RUNTIME_RLIB": rlib(core),
                 "L400_PRTF_RPG_RLIB": rlib(frontend),
                 "L400_PRTF_RPG400C": Path(tool["executable"]).resolve(),
                 "RUSTC": Path(sysroot) / "bin/rustc"}
        require(all(p.is_file() for p in paths.values()), "Missing compiled native inputs")
        report["artifacts"] = {name: {"path": str(p), "sha256": digest(p),
                                      "bytes": p.stat().st_size} for name, p in paths.items()}
        env.update({name: str(p) for name, p in paths.items()})
        env.update(L400_NATIVE_BUILD_DIR=str(output / "build"),
                   L400_NATIVE_EVIDENCE_DIR=str(output / "native-evidence"))
        base = ["cargo", "test", "-p", "l400", "--lib", "--no-default-features",
                "--locked", "--offline"]
        run("native-report", base + [NATIVE_TEST, "--", "--exact", "--test-threads=1"])
        for label, selector in (("rpg-all", "rpg_"), ("cobol-records", "cobol_records::"),
                                ("embedded-sql", "embedded_sql::")):
            run(label, base + [selector, "--", "--test-threads=1"])
        report["locks_after"] = {p: digest(ROOT / p) for p in LOCKS}
        require(report["locks_before"] == report["locks_after"], "Lockfile changed")
        require(git("rev-parse", "HEAD") == report["source_commit"]
                and not git("status", "--porcelain"), "Source changed during validation")
        for name, path in paths.items():
            require(digest(path) == report["artifacts"][name]["sha256"],
                    f"Compiled artifact changed during validation: {name}")
        report["result"] = "RPG_REPORT_AND_CALLER_CHECKS_OK"
    except Exception as error:
        report["error"] = str(error)
        raise
    finally:
        (output / "result.json").write_text(json.dumps(report, indent=2) + "\n")
    print(report["result"])


if __name__ == "__main__":
    main()
