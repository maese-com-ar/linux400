#!/usr/bin/env python3
"""Public native library rejects untrusted maintenance before helper/file effects."""
import argparse
from concurrent.futures import ThreadPoolExecutor
import hashlib
import json
import os
from pathlib import Path
import subprocess
import tempfile


def sha(data):
    return hashlib.sha256(data).hexdigest()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--bin-dir", type=Path, required=True)
    parser.add_argument("--evidence", type=Path, required=True)
    args = parser.parse_args()
    if args.evidence.exists():
        parser.error("Preserve existing evidence")
    binary = args.bin_dir.resolve() / "examples/ptf_maintenance_guard_probe"
    report = {"result": "FAIL", "scope": "Actual public Rust-library calls through linked native consumer after source barrier fix, private synthetic input/PATH canaries only; no unsafe baseline execution, actual host maintenance, inventory mutation, package scripts, trust/key/credential generation, server or containers", "binary_sha256": sha(binary.read_bytes()), "checks": [], "commands": []}

    def check(label, passed):
        report["checks"].append({"label": label, "status": "PASS" if passed else "FAIL"})
        if not passed:
            raise AssertionError(label)
        print("PASS", label, flush=True)

    try:
        with tempfile.TemporaryDirectory(prefix="l400-ptf-barrier-") as directory:
            root = Path(directory)
            private_bin = root / "bin"
            private_bin.mkdir(mode=0o700)
            marker = root / "HELPER-WAS-INVOKED"
            for name in ["l400-upgrade-check", "sh"]:
                canary = private_bin / name
                canary.write_text('#!/bin/sh\nprintf "UNEXPECTED PRIVATE HELPER" > "$L400_PRIVATE_PTF_MARKER"\nexit 91\n')
                canary.chmod(0o700)
            cache = root / "cache"
            scripts = cache / "scripts"
            scripts.mkdir(parents=True, mode=0o700)
            for name in ["pre-check", "pre-apply", "post-apply", "pre-rollback", "post-rollback"]:
                (scripts / (name + ".sh")).write_text("SYNTHETIC NOT EXECUTABLE PACKAGE SCRIPT\n")
            files = cache / "files"
            files.mkdir(mode=0o700)
            (files / "payload").write_bytes(b"PRIVATE-SYNTHETIC-PAYLOAD\x00")
            target = root / "not-installed" / "destination"
            (cache / "manifest.toml").write_text(f'[package]\nid = "PTFLOCAL"\nversion = "0.2.1"\n[files]\npayload = "{target}"\n')
            sentinel = root / "sentinel"
            sentinel.write_bytes(b"PRIVATE-SYNTHETIC-SENTINEL")
            env = dict(os.environ, PATH=str(private_bin), TMPDIR=str(root), L400_PRIVATE_PTF_MARKER=str(marker))

            def snapshot():
                return {str(p.relative_to(root)): (sha(p.read_bytes()), p.stat().st_mode, p.stat().st_mtime_ns, p.stat().st_ctime_ns) for p in root.rglob("*") if p.is_file()}

            original = snapshot()

            def call(operation, identifier="PTFLOCAL", confirm="YES"):
                command = [str(binary), operation, identifier, confirm]
                done = subprocess.run(command, env=env, capture_output=True, text=True, timeout=5)
                row = {"argv": command, "exit": done.returncode, "stdout": done.stdout, "stderr": done.stderr}
                report["commands"].append(row)
                if done.returncode != 1:
                    raise AssertionError(row)
                response = json.loads(done.stdout)
                if response["result"] != "REJECTED":
                    raise AssertionError(row)
                return response["error"]

            expected = {"APPLY": "PTF application unavailable:", "ROLLBACK": "PTF rollback unavailable:", "CHECK": "PTF readiness unavailable:"}
            for operation, prefix in expected.items():
                error = call(operation)
                check(operation + " cannot claim success or run a precheck without trust/recovery", error.startswith(prefix) and not marker.exists() and not target.parent.exists())
            for operation in ["APPLY", "ROLLBACK"]:
                check(operation + " requires explicit confirmation and still performs no effect", "CONFIRM(*YES)" in call(operation, confirm="NO") and not marker.exists())
            invalid = [str(cache), "../cache", "a/b", "a\\b", ".", "..", "", "PTF 1", "PTF\nINJECT", "PTFé", " PTFA", "PTFA ", "a" * 129]
            for identifier in invalid:
                errors = [call(operation, identifier) for operation in expected]
                check("all operations reject opaque ID without interpreting a path/control: " + repr(identifier[:24]), all(error.startswith("Invalid PTF identifier:") for error in errors) and not marker.exists())
            for identifier in ["a" * 128, "ptf_1.2+dev-3", "--PTF"]:
                check("valid token remains unavailable without signed maintenance: " + identifier[:24], all(call(operation, identifier).startswith(prefix) for operation, prefix in expected.items()) and not marker.exists())
            with ThreadPoolExecutor(max_workers=4) as pool:
                errors = list(pool.map(lambda operation: call(operation), list(expected) * 4))
            check("parallel public callers retain explicit rejection without external helpers", all("unavailable:" in error for error in errors) and not marker.exists())
            check("synthetic manifests scripts payload and sentinels preserve bytes mode and timestamps", snapshot() == original and sentinel.read_bytes() == b"PRIVATE-SYNTHETIC-SENTINEL" and not target.parent.exists())
            report["native_calls"] = len(report["commands"])
            report["result"] = "PASS"
    except Exception as error:
        report["error"] = repr(error)
    finally:
        args.evidence.parent.mkdir(parents=True, exist_ok=True)
        args.evidence.write_text(json.dumps(report, indent=2) + "\n")
    if report["result"] != "PASS":
        raise SystemExit(report.get("error", "FAIL"))


if __name__ == "__main__":
    main()
