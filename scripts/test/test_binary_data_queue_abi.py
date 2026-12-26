#!/usr/bin/env python3
"""Real C/COBOL byte buffers against private keyed DTAQ sessions, current UID."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import tempfile
import time

from binary_data_queue_probe import C_SOURCE, COBOL_SOURCE
from test_runtime_database import Session


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--bin-dir", type=Path, default=Path("target/debug"))
    parser.add_argument("--cobol-toolchain-root", type=Path)
    parser.add_argument("--evidence", type=Path, required=True)
    args = parser.parse_args()
    if args.evidence.exists():
        parser.error("Preserve existing evidence; choose a new output path")
    binaries = args.bin_dir.resolve()
    include = Path(__file__).resolve().parents[2] / "libl400/include"
    evidence = {"scope": "Synthetic binary keyed DTAQ, real C/COBOL and same-UID runtime sessions; no installed/full acceptance",
                "result": "failed", "uid": os.getuid(), "checks": [], "commands": []}
    environment = dict(os.environ, L400_LIB_PATH=str(binaries), L400_TOOLCHAIN_ARTIFACT_ONLY="1")
    for key in ["L400_RUNTIME_SOCKET", "L400_RUNTIME_FD", "L400_ROOT", "L400_RUN_DIR", "L400_SPOOL_DIR"]:
        environment.pop(key, None)
    if args.cobol_toolchain_root:
        cob = args.cobol_toolchain_root.resolve()
        environment.update({"COBC": str(cob / "usr/bin/cobc"), "COB_CONFIG_DIR": str(cob / "usr/share/gnucobol/config"),
            "COB_COPY_DIR": str(cob / "usr/share/gnucobol/copy"), "COB_CFLAGS": f"-std=gnu17 -I{cob / 'usr/include'}",
            "COB_LIBS": f"-L{cob / 'usr/lib/x86_64-linux-gnu'} -lcob",
            "LD_LIBRARY_PATH": str(cob / "usr/lib/x86_64-linux-gnu") + os.pathsep + environment.get("LD_LIBRARY_PATH", "")})
    child = session = None

    def check(label, value):
        if not value:
            raise AssertionError(label)
        evidence["checks"].append(label)
        print("PASS", label, flush=True)

    def run(argv, env=environment):
        result = subprocess.run([str(a) for a in argv], env=env, capture_output=True, text=True, timeout=40)
        evidence["commands"].append({"argv": [str(a) for a in argv], "exit": result.returncode,
                                     "stdout": result.stdout[-16384:], "stderr": result.stderr[-16384:]})
        if result.returncode:
            raise RuntimeError(f"Native command failed: {argv[0]} (exit {result.returncode})")
        return result

    def row(response):
        table = response["tables"][0]
        return dict(zip(table["columns"], table["rows"][0]))

    try:
        with tempfile.TemporaryDirectory(prefix="linux400-binary-abi-") as temporary:
            directory = Path(temporary)
            root, socket = directory / "root", directory / "runtime.sock"
            service_log = directory / "service.log"
            run([binaries / "l400-bootstrap", "--root", root, "--quiet"])
            root.chmod(0o700)

            def start():
                nonlocal child, session
                with service_log.open("a") as log:
                    child = subprocess.Popen([str(binaries / "l400-runtime"), "--root", str(root), "--socket", str(socket)],
                                             env=environment, stdout=log, stderr=log)
                deadline = time.monotonic() + 10
                while True:
                    if child.poll() is not None or time.monotonic() > deadline:
                        raise RuntimeError(service_log.read_text())
                    try:
                        session = Session(socket)
                        break
                    except (FileNotFoundError, ConnectionRefusedError):
                        time.sleep(0.01)
                check("actual runtime handshake matches the real current UID", session.info["uid"] == os.getuid())

            def stop():
                nonlocal child, session
                if session:
                    session.close()
                    session = None
                if child:
                    child.terminate()
                    child.wait(timeout=10)
                    child = None

            try:
                start()
                session.call("CRTDTAQ", "DTAQ(QGPL/BINABI)", "SEQ(*KEYED)", "KEYLEN(1)")
                identity = row(session.call("DSPDTAQ", "DTAQ(QGPL/BINABI)", "KEYHEX(01)", structured=True))["ID"]
                check("queue has a safe explicit identity for pinned native commands", bool(re.fullmatch(r"[A-Za-z0-9_-]{1,128}", identity)))
                c_source, c_binary = directory / "probe.c", directory / "probe-c"
                c_source.write_text(C_SOURCE)
                run(["cc", c_source, "-I", include, binaries / "libl400.a", "-lm", "-ldl", "-lpthread", "-o", c_binary])
                cobol_source, cobol_binary = directory / "probe.cbl", directory / "probe-cobol"
                cobol_source.write_text(COBOL_SOURCE.replace("@ID@", identity))
                run([binaries / "cob400c", "--input", cobol_source, "--output", cobol_binary, "--include", include])
                native_environment = dict(environment, L400_RUNTIME_SOCKET=str(socket), L400_USER="ROOT", L400_GROUPS="ROOT")

                def count():
                    return row(session.call("DSPDTAQ", "DTAQ(QGPL/BINABI)", "KEYHEX(01)", structured=True))["COUNT"]

                check("native C sends all256 bytes using DATAHEX", "BINARY_C_SEND_OK" in run([c_binary, "send", identity], native_environment).stdout)
                check("first binary send creates exactly one entry", count() == "1")
                check("native C handles capacity no-padding selected-key errors and CPF without replay", "BINARY_C_PEEK_OK" in run([c_binary, "peek", identity], native_environment).stdout)
                check("C peeks and rejected input never consume or duplicate", count() == "1")
                check("native COBOL consumes exact raw bytes using u32 copybook and retries only cached extraction", "BINARY_COBOL_CONSUME_OK" in run([cobol_binary], native_environment).stdout)
                check("COBOL buffer retry consumed one entry exactly once", count() == "0")
                run([c_binary, "send", identity], native_environment)
                check("native C consumes and repeats only cached binary extraction", "BINARY_C_CONSUME_OK" in run([c_binary, "consume", identity], native_environment).stdout)
                check("C buffer queries and retries consumed one entry exactly once", count() == "0")

                maximum = "a5" * 64512
                session.call("SNDDTAQ", "DTAQ(QGPL/BINABI)", "KEYHEX(02)", f"DATAHEX({maximum})")
                before = row(session.call("RCVDTAQ", "DTAQ(QGPL/BINABI)", "KEYHEX(02)", "PEEK(*YES)", structured=True))
                check("maximum64512-byte payload returns complete hex in one bounded frame", before["DATA_HEX"] == maximum and before["LENGTH"] == "64512")
                for field in ["DATAHEX(0)", "DATAHEX(0g)", "DATAHEX(' 00')", "DATAHEX('')", "MSG(text) DATAHEX(00)", f"DATAHEX({maximum}00)"]:
                    rejected = session.call("SNDDTAQ", "DTAQ(QGPL/BINABI)", "KEYHEX(02)", field, succeeds=False)
                    check("malformed or oversized binary input is rejected before enqueue", rejected["code"] == "CPF0006")
                after = row(session.call("RCVDTAQ", "DTAQ(QGPL/BINABI)", "KEYHEX(02)", "PEEK(*YES)", structured=True))
                check("invalid sends preserve exact bytes and sequence", before == after)
                stop()
                start()
                reopened = row(session.call("RCVDTAQ", "DTAQ(QGPL/BINABI)", "KEYHEX(02)", "PEEK(*YES)", structured=True))
                check("actual runtime restart preserves maximum binary payload and identity", reopened == before)
                consumed = row(session.call("RCVDTAQ", "DTAQ(QGPL/BINABI)", "KEYHEX(02)", structured=True))
                check("post-restart consume returns the exact committed payload once", consumed["DATA_HEX"] == maximum and consumed["SEQUENCE"] == before["SEQUENCE"])
                session.call("RCVDTAQ", "DTAQ(QGPL/BINABI)", "KEYHEX(02)", succeeds=False)
                zero_hex = "00" * 64512
                session.call("SNDDTAQ", "DTAQ(QGPL/BINABI)", "KEYHEX(04)", f"DATAHEX({zero_hex})")
                zero_response = session.call("RCVDTAQ", "DTAQ(QGPL/BINABI)", "KEYHEX(04)", structured=True)
                check("maximum NUL payload survives worst-case JSON escaping with complete binary receipt", row(zero_response)["DATA_HEX"] == zero_hex and zero_response["message"] == "\0" * 64512)
                session.call("SNDDTAQ", "DTAQ(QGPL/BINABI)", "KEYHEX(03)", "MSG('✓ legacy')")
                check("legacy text send and receive keep their original message", session.call("RCVDTAQ", "DTAQ(QGPL/BINABI)", "KEYHEX(03)")["message"] == "✓ legacy")
                session.call("CRTDTAQ", "DTAQ(QGPL/FIFOBIN)")
                session.call("SNDDTAQ", "DTAQ(QGPL/FIFOBIN)", "DATAHEX(001b7f80ff)")
                view = session.call("DSPDTAQ", "DTAQ(QGPL/FIFOBIN)", structured=True)["tables"][1]
                check("FIFO binary send and non-consuming view preserve bytes without new FIFO receive claim", view["rows"][0][view["columns"].index("DATA_HEX")] == "001b7f80ff")
                evidence["sources_sha256"] = {"c": hashlib.sha256(C_SOURCE.encode()).hexdigest(), "cobol": hashlib.sha256(cobol_source.read_bytes()).hexdigest()}
                evidence["native_artifacts_sha256"] = {"c": hashlib.sha256(c_binary.read_bytes()).hexdigest(), "cobol": hashlib.sha256(cobol_binary.read_bytes()).hexdigest()}
                evidence["result"] = "passed"
            finally:
                stop()
                evidence["service_log"] = service_log.read_text()[-16384:]
    except Exception as error:
        evidence["error"] = str(error)
        raise
    finally:
        args.evidence.parent.mkdir(parents=True, exist_ok=True)
        args.evidence.write_text(json.dumps(evidence, indent=2) + "\n")


if __name__ == "__main__":
    main()
