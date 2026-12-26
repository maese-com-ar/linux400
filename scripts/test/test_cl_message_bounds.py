#!/usr/bin/env python3
"""Same-UID CL message receipts with explicit UTF-8 byte capacity; no container."""
import argparse
import json
import os
from pathlib import Path
import subprocess
import tempfile
import time

from test_runtime_database import Session


def quote(value):
    return "'" + value.replace("'", "''") + "'"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--bin-dir", type=Path, required=True)
    parser.add_argument("--evidence", type=Path, required=True)
    args = parser.parse_args()
    if args.evidence.exists():
        parser.error("Preserve existing evidence")
    binaries = args.bin_dir.resolve()
    env = dict(os.environ, L400_LIB_PATH=str(binaries), L400_TOOLCHAIN_ARTIFACT_ONLY="1")
    for key in ["L400_RUNTIME_SOCKET", "L400_RUNTIME_FD", "L400_ROOT", "L400_RUN_DIR", "L400_SPOOL_DIR"]:
        env.pop(key, None)
    result = {"result": "FAIL", "scope": "Same actual UID private synthetic runtime, explicit CHAR capacity and message read/filter/consume; no foreign UID or installed acceptance", "checks": [], "sources": {}, "commands": []}
    child = session = None
    temporary = tempfile.TemporaryDirectory(prefix="l400-cl-message-bounds-")
    try:
        directory = Path(temporary.name)
        root, endpoint, log = directory / "root", directory / "runtime.sock", directory / "runtime.log"

        def run(argv, environment=env):
            completed = subprocess.run([str(a) for a in argv], env=environment, capture_output=True, text=True, timeout=45)
            result["commands"].append({"argv": [str(a) for a in argv], "exit": completed.returncode, "stdout": completed.stdout, "stderr": completed.stderr})
            if completed.returncode:
                raise AssertionError(result["commands"][-1])
            return completed.stdout

        run([binaries / "l400-bootstrap", "--root", root, "--quiet"])
        root.chmod(0o700)
        with log.open("w") as stream:
            child = subprocess.Popen([str(binaries / "l400-runtime"), "--root", str(root), "--socket", str(endpoint)], env=env, stdout=stream, stderr=stream)
        deadline = time.monotonic() + 10
        while session is None:
            if child.poll() is not None or time.monotonic() > deadline:
                raise RuntimeError(log.read_text())
            try:
                session = Session(endpoint)
            except (FileNotFoundError, ConnectionRefusedError):
                time.sleep(0.01)
        assert session.info["uid"] == os.getuid()
        # QSYSOPR here belongs only to this newly bootstrapped disposable root.
        for label, payload, kind, parameters in [
            ("read", "x" * 1200, "*INFO", "MSGKEY(*FIRST) RMV(*NO) WAIT(0) STATE(&STATE)"),
            ("filter", "é" * 1000, "*DIAG", "MSGTYPE(*DIAG) ATTENDED(*NO)"),
            ("consume", "x" * 1200, "*INFO", "MSGKEY(&NUMBER) RMV(*YES) KEY(bounds-consume) DELIVERY(&STATE)"),
        ]:
            if label != "consume":
                response = session.call("SNDPGMMSG", "TOMSGQ(QSYS/QSYSOPR)", f"MSGTYPE({kind})", f"KEY(bounds-{label})", f"MSG({quote(payload)})", structured=True)
                table = response["tables"][0]
                number = dict(zip(table["columns"], table["rows"][0]))["NUMBER"]
                if label == "read":
                    first_number = number
            else:
                number = first_number
            source = ("PGM PARM(&NUMBER)\nDCL VAR(&NUMBER) TYPE(*CHAR) LEN(32)\nDCL VAR(&TEXT) TYPE(*CHAR) LEN(2000)\nDCL VAR(&STATE) TYPE(*CHAR) LEN(32)\n"
                      f"RCVMSG MSGQ(QSYS/QSYSOPR) {parameters} MSG(&TEXT)\nSNDPGMMSG MSG(&TEXT)\nENDPGM\n")
            path, binary = directory / (label + ".clp"), directory / label
            path.write_text(source)
            result["sources"][label] = source
            run([binaries / "clc", "--input", path, "--output", binary])
            output = run([binary, number], dict(env, L400_RUNTIME_SOCKET=str(endpoint)))
            assert ("[L400 SNDPGMMSG] " + payload + "\n") in output
            result["checks"].append({"label": label, "payload_bytes": len(payload.encode()), "status": "PASS"})
            print("PASS", label, len(payload.encode()), "bytes", flush=True)
        result["result"] = "PASS"
    finally:
        if session:
            session.close()
        if child:
            child.terminate()
            try:
                child.wait(timeout=10)
            except subprocess.TimeoutExpired:
                child.kill()
                child.wait(timeout=5)
        temporary.cleanup()
        args.evidence.parent.mkdir(parents=True, exist_ok=True)
        args.evidence.write_text(json.dumps(result, indent=2) + "\n")


if __name__ == "__main__":
    main()
