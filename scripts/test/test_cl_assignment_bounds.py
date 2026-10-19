#!/usr/bin/env python3
"""Actual CL copies and CALL boundaries, using synthetic local data only."""
import argparse
import hashlib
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
        parser.error("Preserve existing evidence; choose a new path")
    binaries = args.bin_dir.resolve()
    env = dict(os.environ, L400_TOOLCHAIN_ARTIFACT_ONLY="1", L400_LIB_PATH=str(binaries))
    for key in ["L400_RUNTIME_SOCKET", "L400_RUNTIME_FD", "L400_ROOT", "L400_RUN_DIR", "L400_SPOOL_DIR"]:
        env.pop(key, None)
    report = {"result": "failed", "scope": "CL C actual text storage bounds and alias safety; no general typed/reference ABI or installed/disk acceptance", "uid": os.getuid(), "checks": [], "commands": [], "sources_sha256": {}}
    child = session = None

    def check(label, valid):
        if not valid:
            raise AssertionError(label)
        report["checks"].append(label)
        print("PASS", label, flush=True)

    def run(argv, success=True):
        result = subprocess.run([str(a) for a in argv], env=env, capture_output=True, text=True, timeout=40)
        report["commands"].append({"argv": [str(a) for a in argv], "exit": result.returncode, "stdout": result.stdout[-8192:], "stderr": result.stderr[-8192:]})
        if (result.returncode == 0) != success:
            raise RuntimeError(report["commands"][-1])
        return result

    try:
        with tempfile.TemporaryDirectory(prefix="l400-cl-assign-") as temporary:
            directory = Path(temporary)

            def compile_program(name, text):
                source, binary = directory / (name + ".clp"), directory / name
                source.write_text(text)
                report["sources_sha256"][name] = hashlib.sha256(text.encode()).hexdigest()
                run([binaries / "clc", "--input", source, "--output", binary])
                return binary

            for name, value in [("plain", "kept"), ("spaces", " trailing  "), ("utf8", "José 東京"), ("empty", "")]:
                source = f"PGM\nDCL VAR(&A) TYPE(*CHAR) VALUE({quote(value)})\nCHGVAR VAR(&A) VALUE(&A)\nIF COND(&A *NE {quote(value)}) THEN(SNDPGMMSG MSG('SELF_COPY_CORRUPTED') MSGTYPE(*ESCAPE))\nENDPGM\n"
                check("self-assignment preserves exact text: " + name, run([compile_program(name, source)]).returncode == 0)
            source = "PGM\nDCL VAR(&A) TYPE(*DEC) VALUE(-9007199254740992.03)\nCHGVAR VAR(&A) VALUE(&A)\nIF COND(&A *NE -9007199254740992.03) THEN(SNDPGMMSG MSG('BAD_NUMBER') MSGTYPE(*ESCAPE))\nENDPGM\n"
            check("numeric self-assignment preserves stored digits beyond double precision", run([compile_program("numeric", source)]).returncode == 0)
            boundary, long = "x" * 1023, "x" * 1024
            source = f"PGM\nDCL VAR(&A) TYPE(*CHAR) VALUE({quote(boundary)})\nCHGVAR VAR(&A) VALUE(&A)\nSNDPGMMSG MSG(&A)\nENDPGM\n"
            check("1023-byte text plus terminator fits the historical1024-byte storage", boundary in run([compile_program("boundary", source)]).stdout)
            source = f"PGM\nDCL VAR(&A) TYPE(*CHAR) VALUE('kept')\nCHGVAR VAR(&A) VALUE({quote(long)})\nMONMSG MSGID(CPF0006) EXEC(SNDPGMMSG MSG('HANDLED'))\nIF COND(&A *NE 'kept') THEN(SNDPGMMSG MSG('PARTIAL_VALUE') MSGTYPE(*ESCAPE))\nENDPGM\n"
            check("literal overflow invokes one monitor and leaves prior value intact", run([compile_program("monitored", source)]).stdout.count("HANDLED") == 1)
            unhandled = source.replace("MONMSG MSGID(CPF0006) EXEC(SNDPGMMSG MSG('HANDLED'))\n", "").replace("IF COND(&A", "SNDPGMMSG MSG('BAD_AFTER')\nIF COND(&A")
            check("unhandled CHGVAR overflow stops before later effects", "BAD_AFTER" not in run([compile_program("unhandled", unhandled)], success=False).stdout)
            source = f"PGM\nDCL VAR(&A) TYPE(*CHAR) VALUE({quote(long)})\nSNDPGMMSG MSG('BAD_BODY')\nENDPGM\n"
            check("DCL initializer overflow stops before body without a partial initial value", "BAD_BODY" not in run([compile_program("initializer", source)], success=False).stdout)
            arguments = compile_program("arguments", "PGM PARM(&A &B)\nDCL VAR(&A) TYPE(*CHAR)\nDCL VAR(&B) TYPE(*CHAR)\nSNDPGMMSG MSG('BODY')\nSNDPGMMSG MSG(&A)\nSNDPGMMSG MSG(&B)\nENDPGM\n")
            check("1023-byte argument is preserved", boundary in run([arguments, boundary, ""]).stdout)
            utf8 = "é" * 511 + "a"
            check("argument capacity counts UTF8 bytes with a1023-byte success", len(utf8.encode()) == 1023 and utf8 in run([arguments, utf8, ""]).stdout)
            for name, values in [("first", [long, "ok"]), ("later", ["ok", long]), ("utf8", ["é" * 512, "ok"])]:
                check("oversized argument rejected before body: " + name, "BODY" not in run([arguments, *values], success=False).stdout)
            check("missing and empty arguments retain existing empty-string behavior", run([arguments]).returncode == 0 and run([arguments, "", ""]).returncode == 0)

            root, endpoint, log_path = directory / "root", directory / "runtime.sock", directory / "runtime.log"
            run([binaries / "l400-bootstrap", "--root", root, "--quiet"])
            root.chmod(0o700)
            config = directory / "toolchain.json"
            config.write_text(json.dumps({"library_directory": str(binaries), "cl": str(binaries / "clc")}))
            config.chmod(0o600)

            def start():
                nonlocal child, session
                with log_path.open("a") as log:
                    child = subprocess.Popen([str(binaries / "l400-runtime"), "--root", str(root), "--socket", str(endpoint), "--toolchain-config", str(config)], env=env, stdout=log, stderr=log)
                deadline = time.monotonic() + 10
                while True:
                    if child.poll() is not None or time.monotonic() > deadline:
                        raise RuntimeError(log_path.read_text())
                    try:
                        session = Session(endpoint)
                        break
                    except (FileNotFoundError, ConnectionRefusedError):
                        time.sleep(0.01)
                check("runtime authenticates the actual current UID", session.info["uid"] == os.getuid())

            def stop():
                nonlocal child, session
                if session:
                    session.close()
                    session = None
                if child:
                    child.terminate()
                    try:
                        child.wait(timeout=10)
                    except subprocess.TimeoutExpired:
                        child.kill()
                        child.wait(timeout=5)
                    child = None

            try:
                start()
                session.call("CRTSRCPF", "FILE(QGPL/ASSIGNSRC)")
                for name in ["BODYFLAG", "AFTERFLAG", "MONFLAG"]:
                    session.call("CRTDTAARA", f"DTAARA(QGPL/{name})", "TYPE(*LGL)", "LEN(1)")
                session.call("CRTDTAARA", "DTAARA(QGPL/SHORTTXT)", "TYPE(*CHAR)", "LEN(2)", "VALUE(AB)")

                def flag(name):
                    return session.call("RTVDTAARA", f"DTAARA(QGPL/{name})")["message"]

                def cataloged(member, program, text):
                    report["sources_sha256"]["cataloged-" + member] = hashlib.sha256(text.encode()).hexdigest()
                    session.call("ADDPFM", "FILE(QGPL/ASSIGNSRC)", f"MBR({member})", "SRCTYPE(CLP)")
                    revision = session.call("L400SRC", "OP(READ)", "FILE(QGPL/ASSIGNSRC)", f"MBR({member})", structured=True)["tables"][0]["rows"][0][1]
                    session.call("L400SRC", "OP(WRITE)", "FILE(QGPL/ASSIGNSRC)", f"MBR({member})", f"CONTENT({quote(text)})", f"REVISION({revision})")
                    session.call("CRTCLPGM", f"PGM(QGPL/{program})", "SRCFILE(QGPL/ASSIGNSRC)", f"SRCMBR({member})")

                text = "PGM PARM(&A)\nDCL VAR(&A) TYPE(*CHAR)\nCHGDTAARA DTAARA(QGPL/BODYFLAG) VALUE(1)\nENDPGM\n"
                cataloged("ARG", "ASSIGNARG", text)
                called = session.call("CALL", "PGM(QGPL/ASSIGNARG)", f"PARM({quote(boundary)})")
                check("cataloged CL accepts boundary argument within the calling job", called["session"]["job_id"] == session.info["job_id"] and flag("BODYFLAG") == "1")
                session.call("CHGDTAARA", "DTAARA(QGPL/BODYFLAG)", "VALUE(0)")
                for value in [long, "x" * 4096]:
                    failed = session.call("CALL", "PGM(QGPL/ASSIGNARG)", f"PARM({quote(value)})", succeeds=False)
                    check("CALL preserves CPF0006 before effects for CL argument bytes=" + str(len(value)), failed["code"] == "CPF0006" and flag("BODYFLAG") == "0")
                nested = f"PGM\nCALL PGM(QGPL/ASSIGNARG) PARM({quote(long)})\nCHGDTAARA DTAARA(QGPL/AFTERFLAG) VALUE(1)\nENDPGM\n"
                cataloged("NEST", "ASSIGNNEST", nested)
                failed = session.call("CALL", "PGM(QGPL/ASSIGNNEST)", succeeds=False)
                check("nested CL CALL propagates capacity CPF before both callee and caller effects", failed["code"] == "CPF0006" and flag("BODYFLAG") == flag("AFTERFLAG") == "0")
                monitored = nested.replace("CHGDTAARA DTAARA(QGPL/AFTERFLAG)", "MONMSG MSGID(CPF0006) EXEC(CHGDTAARA DTAARA(QGPL/MONFLAG) VALUE(1))\nCHGDTAARA DTAARA(QGPL/AFTERFLAG)")
                cataloged("MON", "ASSIGNMON", monitored)
                session.call("CALL", "PGM(QGPL/ASSIGNMON)")
                check("caller MONMSG handles argument failure and continues once", flag("BODYFLAG") == "0" and flag("MONFLAG") == flag("AFTERFLAG") == "1")
                fixed = "PGM\nDCL VAR(&V) TYPE(*CHAR) LEN(4)\nDCL VAR(&S) TYPE(*CHAR) VALUE(12345)\nRTVDTAARA DTAARA(QGPL/SHORTTXT) CLVAR(&V)\nCHGVAR VAR(&V) VALUE(&V)\nIF COND(&V *NE 'AB  ') THEN(SNDPGMMSG MSG('BAD_PADDING') MSGTYPE(*ESCAPE))\nCHGVAR VAR(&V) VALUE(&S)\nMONMSG MSGID(CPF0006) EXEC(CHGDTAARA DTAARA(QGPL/MONFLAG) VALUE(1))\nIF COND(&V *NE 'AB  ') THEN(SNDPGMMSG MSG('PARTIAL_FIXED') MSGTYPE(*ESCAPE))\nENDPGM\n"
                cataloged("FIXED", "ASSIGNFIX", fixed)
                session.call("CHGDTAARA", "DTAARA(QGPL/MONFLAG)", "VALUE(0)")
                session.call("CALL", "PGM(QGPL/ASSIGNFIX)")
                check("fixed receipt buffer keeps padding on self-copy and rejects longer variable without partial overwrite", flag("MONFLAG") == "1")
                stop()
                start()
                session.call("CHGDTAARA", "DTAARA(QGPL/MONFLAG)", "VALUE(0)")
                session.call("CALL", "PGM(QGPL/ASSIGNFIX)")
                check("cataloged bounded-copy program works after actual runtime restart", flag("MONFLAG") == "1")
            finally:
                stop()
                report["runtime_log"] = log_path.read_text(errors="replace") if log_path.exists() else ""
        report["result"] = "passed"
    finally:
        args.evidence.parent.mkdir(parents=True, exist_ok=True)
        args.evidence.write_text(json.dumps(report, indent=2) + "\n")


if __name__ == "__main__":
    main()
