#!/usr/bin/env python3
"""Private actual-UID keyed MAXLEN/HEX, native C/COBOL/CL and cooperative service wait."""
import argparse
from contextlib import ExitStack
import json
import os
from pathlib import Path
import subprocess
import tempfile
import time

from binary_data_queue_probe import C_SOURCE, COBOL_SOURCE
from test_fifo_binary_receive import receive_frame, send_frame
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
    include = Path(__file__).resolve().parents[2] / "libl400/include"
    env = dict(os.environ, L400_LIB_PATH=str(binaries), L400_TOOLCHAIN_ARTIFACT_ONLY="1")
    for key in ["L400_RUNTIME_SOCKET", "L400_RUNTIME_FD", "L400_ROOT", "L400_RUN_DIR", "L400_SPOOL_DIR"]:
        env.pop(key, None)
    report = {"result": "FAIL", "scope": "Actual UID private sled keyed bounded receipt, CLI/native C/COBOL/CL, cooperative finite wait, catalog progress/concurrency/restart; no real foreign UID/NSS mutation, protected ARM64/BPF/full, PG/ISO/power-loss or exactly-once acceptance", "checks": [], "commands": [], "responses": []}
    child = session = None

    def check(label, valid):
        report["checks"].append({"label": label, "status": "PASS" if valid else "FAIL"})
        if not valid:
            raise AssertionError(label)
        print("PASS", label, flush=True)

    def run(argv, environment=env):
        done = subprocess.run([str(a) for a in argv], env=environment, text=True, capture_output=True, timeout=45)
        report["commands"].append({"argv": [str(a) for a in argv], "exit": done.returncode, "stdout": done.stdout[-16384:], "stderr": done.stderr[-16384:]})
        if done.returncode:
            raise AssertionError(report["commands"][-1])
        return done

    def row(response):
        table = response["tables"][0]
        return dict(zip(table["columns"], table["rows"][0]))

    try:
        with ExitStack() as cleanup:
            directory = Path(cleanup.enter_context(tempfile.TemporaryDirectory(prefix="l400-keyed-bounded-")))
            root, endpoint, log = directory / "root", directory / "runtime.sock", directory / "runtime.log"
            run([binaries / "l400-bootstrap", "--root", root, "--quiet"])
            root.chmod(0o700)
            config = directory / "toolchain.json"
            config.write_text(json.dumps({"library_directory": str(binaries), "c": str(binaries / "c400c"), "cl": str(binaries / "clc")}))
            config.chmod(0o600)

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

            cleanup.callback(stop)

            def start():
                nonlocal child, session
                with log.open("a") as stream:
                    child = subprocess.Popen([str(binaries / "l400-runtime"), "--root", str(root), "--socket", str(endpoint), "--toolchain-config", str(config)], env=env, stdout=stream, stderr=stream)
                deadline = time.monotonic() + 10
                while session is None:
                    if child.poll() is not None or time.monotonic() > deadline:
                        raise RuntimeError(log.read_text())
                    try:
                        session = Session(endpoint)
                    except (FileNotFoundError, ConnectionRefusedError):
                        time.sleep(0.01)

            def call(command, *arguments, success=True):
                response = session.call(command, *arguments, succeeds=success, structured=True)
                report["responses"].append({"command": command, "arguments": arguments, "response": response})
                return response

            def peer():
                client = Session(endpoint)
                client.socket.settimeout(5)
                cleanup.callback(client.close)
                return client

            def pending(client, *arguments):
                request = {"version": 1, "command": "RCVDTAQ", "arguments": ["DTAQ(QGPL/KBOUND)", *arguments], "structured": True}
                send_frame(client.socket, json.dumps(request).encode())

            def receive(key="01", maximum=64512, order="EQ", peek=False, wait=0, success=True):
                return call("RCVDTAQ", "DTAQ(QGPL/KBOUND)", f"KEYHEX({key})", f"KEYORDER({order})", f"PEEK({'*YES' if peek else '*NO'})", "RCVFMT(*HEX)", f"MAXLEN({maximum})", f"WAIT({wait})", success=success)

            def send(key, data):
                call("SNDDTAQ", "DTAQ(QGPL/KBOUND)", f"KEYHEX({key})", f"DATAHEX({data})")

            def count(key="01"):
                return int(row(call("DSPDTAQ", "DTAQ(QGPL/KBOUND)", f"KEYHEX({key})"))["COUNT"])

            start()
            check("real runtime peer UID matches current OS UID", session.info["uid"] == os.getuid())
            call("CRTDTAQ", "DTAQ(QGPL/KBOUND)", "SEQ(*KEYED)", "KEYLEN(1)")
            identity = row(call("DSPDTAQ", "DTAQ(QGPL/KBOUND)", "KEYHEX(01)"))["ID"]
            for order, search in [("EQ", "02"), ("NE", "ff"), ("LT", "ff"), ("LE", "02"), ("GT", "01"), ("GE", "02")]:
                send("02", "00ff80")
                send("02", "aa")
                send("03", "bb")
                failed = receive(search, 2, order, success=False)
                check(order + " oversized selection fails without skipping or consuming", failed["code"] == "CPF0001" and count("02") == 2 and count("03") == 1)
                peeked = row(receive(search, 3, order, True))
                check(order + " peek echoes exact selected/search keys and complete binary receipt", peeked["KEYHEX"] == "02" and peeked["SEARCH_KEYHEX"] == search and peeked["DATA_HEX"] == "00ff80" and peeked["MAXLEN"] == "3" and count("02") == 2)
                actual = row(receive(search, 3, order))
                check(order + " explicit larger bound consumes same selected sequence once", actual["SEQUENCE"] == peeked["SEQUENCE"] and actual["DATA_HEX"] == "00ff80" and row(receive("02", 1))["DATA_HEX"] == "aa" and row(receive("03", 1))["DATA_HEX"] == "bb")

            send("01", "ff")
            for arguments in [["MAXLEN(1)"], ["RCVFMT(*TEXT)"], ["RCVFMT(*HEX)", "MAXLEN(-1)"], ["RCVFMT(*HEX)", "MAXLEN(64513)"], ["RCVFMT(*HEX)", "WAIT(31)"]]:
                rejected = call("RCVDTAQ", "DTAQ(QGPL/KBOUND)", "KEYHEX(01)", *arguments, success=False)
                check("invalid bounded request rejected before mutation: " + " ".join(arguments), rejected["code"] == "CPF0006" and count() == 1)
            check("zero bound preserves nonempty keyed payload", receive(maximum=0, success=False)["code"] == "CPF0001" and count() == 1)
            receive(maximum=1)
            payload = "00" * 64512
            send("04", payload)
            check("maximum payload cannot be consumed by smaller bound", receive("04", 64511, success=False)["code"] == "CPF0001" and count("04") == 1)
            maximum = receive("04", 64512)
            check("maximum64512 NUL bytes return exact hex/message within one frame", maximum["message"] == payload and row(maximum)["DATA_HEX"] == payload and row(maximum)["LENGTH"] == "64512" and count("04") == 0)
            call("SNDDTAQ", "DTAQ(QGPL/KBOUND)", "KEYHEX(05)", "MSG('✓ legacy')")
            legacy = call("RCVDTAQ", "DTAQ(QGPL/KBOUND)", "KEYHEX(05)")
            check("legacy keyed text and nine-column shape remain unchanged", legacy["message"] == "✓ legacy" and len(legacy["tables"][0]["columns"]) == 9)

            c_source, c_binary = directory / "bounded.c", directory / "bounded-c"
            c_source.write_text(C_SOURCE.replace("QGPL/BINABI", "QGPL/KBOUND").replace("PEEK(%s) OBJID(%s)", "PEEK(%s) OBJID(%s) RCVFMT(*HEX) MAXLEN(256)"))
            run(["cc", c_source, "-I", include, binaries / "libl400.a", "-lm", "-ldl", "-lpthread", "-o", c_binary])
            native = dict(env, L400_RUNTIME_SOCKET=str(endpoint))
            run([c_binary, "send", identity], native)
            check("C consumes bounded bytes through cached hex ABI with no repeated receive", "BINARY_C_CONSUME_OK" in run([c_binary, "consume", identity], native).stdout and count() == 0)
            run([c_binary, "send", identity], native)
            check("C bounded peek/cache resize and malformed cache remain exact", "BINARY_C_PEEK_OK" in run([c_binary, "peek", identity], native).stdout and count() == 1)
            cobol_source, cobol_binary = directory / "bounded.cbl", directory / "bounded-cobol"
            cobol_source.write_text(COBOL_SOURCE.replace("QGPL/BINABI", "QGPL/KBOUND").replace("PEEK(*NO) OBJID(@ID@)", "PEEK(*NO) RCVFMT(*HEX) MAXLEN(256) OBJID(@ID@)").replace("@ID@", identity))
            run([binaries / "cob400c", "--input", cobol_source, "--output", cobol_binary, "--include", include])
            check("COBOL bounded consume retries only cached extraction", "BINARY_COBOL_CONSUME_OK" in run([cobol_binary], native).stdout and count() == 0)

            cl_source = "PGM\nMONMSG MSGID(CPF0001) EXEC(SNDPGMMSG MSG('KEYED-LIMIT-CAUGHT'))\nRCVDTAQ DTAQ(QGPL/KBOUND) KEYHEX(01) RCVFMT(*HEX) MAXLEN(2)\nENDPGM"
            call("CRTSRCPF", "FILE(QGPL/BNDSRC)")
            call("ADDPFM", "FILE(QGPL/BNDSRC)", "MBR(BNDCL)", "SRCTYPE(CLP)")
            revision = call("L400SRC", "OP(READ)", "FILE(QGPL/BNDSRC)", "MBR(BNDCL)")["tables"][0]["rows"][0][1]
            call("L400SRC", "OP(WRITE)", "FILE(QGPL/BNDSRC)", "MBR(BNDCL)", f"CONTENT({quote(cl_source)})", f"REVISION({revision})")
            call("CRTCLPGM", "PGM(QGPL/BNDCL)", "SRCFILE(QGPL/BNDSRC)", "SRCMBR(BNDCL)")
            send("01", "00ff80")
            called = call("CALL", "PGM(QGPL/BNDCL)")
            check("cataloged CL generic keyed command catches limit CPF before consumption", "KEYED-LIMIT-CAUGHT" in called["message"] and count() == 1)
            receive(maximum=3)

            waiter = peer()
            pending(waiter, "KEYHEX(06)", "RCVFMT(*HEX)", "MAXLEN(3)", "WAIT(2)")
            time.sleep(0.08)
            send("07", "ee")
            send("06", "00ff80")
            delayed = json.loads(receive_frame(waiter.socket))
            check("finite keyed wait returns only matching delayed binary entry", delayed["code"] == "CPF0000" and row(delayed)["KEYHEX"] == "06" and row(delayed)["DATA_HEX"] == "00ff80" and count("07") == 1)
            receive("07", 1)
            before = time.monotonic()
            timeout = receive("06", 1, wait=1, success=False)
            send("06", "aa")
            check("timeout has no orphan consumer and future entry remains", timeout["code"] == "CPF0001" and time.monotonic() - before >= 0.9 and count("06") == 1)
            receive("06", 1)

            abandoned = peer()
            abandoned.call("CRTDTAARA", "DTAARA(QTEMP/CANCEL)", "TYPE(*CHAR)", "LEN(1)", "VALUE(x)")
            qtemp = root / ".jobs" / abandoned.info["job_id"] / "QTEMP"
            pending(abandoned, "KEYHEX(0b)", "RCVFMT(*HEX)", "MAXLEN(1)", "WAIT(30)")
            abandoned.close()
            deadline = time.monotonic() + 2
            while qtemp.exists() and time.monotonic() < deadline:
                time.sleep(0.01)
            check("disconnect cancels keyed WAIT30 and releases real job QTEMP", not qtemp.exists())
            send("0b", "cc")
            check("cancelled keyed waiter cannot consume future entry", count("0b") == 1 and row(receive("0b", 1))["DATA_HEX"] == "cc")

            waiter = peer()
            pending(waiter, "KEYHEX(08)", "WAIT(2)")  # Legacy path also cooperates.
            time.sleep(0.08)
            deadline = time.monotonic() + 0.8
            progress = None
            while time.monotonic() < deadline:
                request = {"version": 1, "command": "CHGOBJD", "arguments": ["OBJ(QGPL/KBOUND)", "OBJTYPE(*DTAQ)", "TEXT('changed during keyed wait')", f"OBJID({identity})"], "structured": True}
                send_frame(session.socket, json.dumps(request).encode())
                progress = json.loads(receive_frame(session.socket))
                if progress["code"] == "CPF0000":
                    break
                if progress["code"] != "CPF3202":
                    raise AssertionError(progress)
                time.sleep(0.01)
            check("catalog administration progresses before finite legacy keyed wait ends", progress["code"] == "CPF0000" and time.monotonic() < deadline)
            send("08", "bb")
            outcome = json.loads(receive_frame(waiter.socket))
            report["catalog_wait_outcome"] = outcome
            if outcome["code"] == "CPF0000":
                check("metadata change preserves keyed wait receipt", row(outcome)["DATA_HEX"] == "bb" and count("08") == 0)
            else:
                check("catalog contention is definite no-effect and never an orphan receive", outcome["code"] == "CPF3202" and count("08") == 1)
                receive("08", 1)

            consumers = [peer() for _ in range(4)]
            for client in consumers:
                pending(client, "KEYHEX(09)", "RCVFMT(*HEX)", "MAXLEN(2)", "WAIT(2)")
            for n in range(4):
                send("09", f"00{n:02x}")
            receipts = [row(json.loads(receive_frame(client.socket))) for client in consumers]
            receipts.sort(key=lambda item: int(item["SEQUENCE"]))
            check("four waiting bounded keyed consumers receive unique FIFO ties", len({r["SEQUENCE"] for r in receipts}) == 4 and [r["DATA_HEX"] for r in receipts] == [f"00{n:02x}" for n in range(4)] and count("09") == 0)
            send("0a", "00ff80")
            before = row(receive("0a", 3, peek=True))
            stop()
            start()
            after = row(receive("0a", 3, peek=True))
            check("daemon restart preserves binary identity/sequence without consuming", after == before and count("0a") == 1)
            check("post-restart bounded consume returns retained entry once", row(receive("0a", 3))["DATA_HEX"] == "00ff80" and count("0a") == 0)
            shutdown_waiter = peer()
            pending(shutdown_waiter, "KEYHEX(0c)", "RCVFMT(*HEX)", "MAXLEN(1)", "WAIT(30)")
            began = time.monotonic()
            stop()
            try:
                shutdown = json.loads(receive_frame(shutdown_waiter.socket))["code"]
            except (EOFError, ConnectionResetError):
                shutdown = "EOF"
            report["shutdown_outcome"] = shutdown
            check("shutdown cancels finite keyed wait without a successful receipt", shutdown in ["EOF", "CPF9898"] and time.monotonic() - began < 3)
            start()
            send("0c", "ee")
            check("restart never recovers or replays the cancelled consuming wait", row(receive("0c", 1))["DATA_HEX"] == "ee" and count("0c") == 0)
            report["result"] = "PASS"
    finally:
        args.evidence.parent.mkdir(parents=True, exist_ok=True)
        args.evidence.write_text(json.dumps(report, indent=2) + "\n")


if __name__ == "__main__":
    main()
