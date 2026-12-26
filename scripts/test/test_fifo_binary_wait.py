#!/usr/bin/env python3
"""Real binary FIFO wait, cancellation and native programs; synthetic offline root."""
import argparse
import json
import os
from pathlib import Path
import select
import socket
import subprocess
import tempfile
import time

from binary_data_queue_probe import COBOL_SOURCE
from fifo_binary_probe import C_SOURCE, cl_source
from test_fifo_binary_receive import receive_frame, send_frame
from test_runtime_database import Session


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--bin-dir", type=Path, required=True)
    parser.add_argument("--evidence", type=Path, required=True)
    args = parser.parse_args()
    if args.evidence.exists():
        parser.error("Preserve existing evidence; use a new path")
    binaries = args.bin_dir.resolve()
    include = Path(__file__).resolve().parents[2] / "libl400/include"
    environment = dict(os.environ, L400_TOOLCHAIN_ARTIFACT_ONLY="1", L400_LIB_PATH=str(binaries))
    for key in ["L400_RUNTIME_SOCKET", "L400_RUNTIME_FD", "L400_ROOT", "L400_RUN_DIR", "L400_SPOOL_DIR"]:
        environment.pop(key, None)
    evidence = {"result": "failed", "scope": "Synthetic sled binary FIFO WAIT0..30; same-UID native C/COBOL/CL, no exactly-once or installed/full claim", "uid": os.getuid(), "checks": [], "commands": []}
    child = session = None
    peers = []

    def check(label, valid):
        if not valid:
            raise AssertionError(label)
        evidence["checks"].append(label)
        print("PASS", label, flush=True)

    def run(argv, env=environment):
        result = subprocess.run([str(a) for a in argv], env=env, capture_output=True, text=True, timeout=40)
        evidence["commands"].append({"argv": [str(a) for a in argv], "exit": result.returncode, "stdout": result.stdout[-8192:], "stderr": result.stderr[-8192:]})
        if result.returncode:
            raise RuntimeError(evidence["commands"][-1])
        return result

    def row(response):
        table = response["tables"][0]
        return dict(zip(table["columns"], table["rows"][0]))

    try:
        with tempfile.TemporaryDirectory(prefix="linux400-fifo-wait-") as temporary:
            directory = Path(temporary)
            root, endpoint, log_path = directory / "root", directory / "runtime.sock", directory / "runtime.log"
            run([binaries / "l400-bootstrap", "--root", root, "--quiet"])
            root.chmod(0o700)

            def start():
                nonlocal child, session
                with log_path.open("a") as log:
                    child = subprocess.Popen([str(binaries / "l400-runtime"), "--root", str(root), "--socket", str(endpoint)], env=environment, stdout=log, stderr=log)
                deadline = time.monotonic() + 10
                while True:
                    if child.poll() is not None or time.monotonic() >= deadline:
                        raise RuntimeError(log_path.read_text())
                    try:
                        session = Session(endpoint)
                        break
                    except (FileNotFoundError, ConnectionRefusedError):
                        time.sleep(0.01)
                check("runtime authenticates real current UID", session.info["uid"] == os.getuid())

            def stop():
                nonlocal child, session
                if session:
                    session.close()
                    session = None
                if child:
                    child.terminate()
                    child.wait(timeout=10)
                    child = None

            def peer():
                client = Session(endpoint)
                peers.append(client)
                return client

            def send(hexadecimal):
                session.call("SNDDTAQ", "DTAQ(QGPL/WAITBIN)", f"DATAHEX('{hexadecimal}')")

            def receive(maximum=64512, wait=0, succeeds=True):
                return session.call("RCVDTAQ", "DTAQ(QGPL/WAITBIN)", "RCVFMT(*HEX)", f"MAXLEN({maximum})", f"WAIT({wait})", structured=True, succeeds=succeeds)

            def count():
                return row(session.call("DSPDTAQ", "DTAQ(QGPL/WAITBIN)", structured=True))["COUNT"]

            def pending(client, wait=2, maximum=64512):
                send_frame(client.socket, json.dumps({"version": 1, "command": "RCVDTAQ", "arguments": ["DTAQ(QGPL/WAITBIN)", "RCVFMT(*HEX)", f"WAIT({wait})", f"MAXLEN({maximum})"], "structured": True}).encode())
                check("empty wait remains pending without an early response", not select.select([client.socket], [], [], 0.08)[0])

            try:
                start()
                session.call("CRTDTAQ", "DTAQ(QGPL/WAITBIN)")
                receiver = peer()
                pending(receiver)
                send("00ff80")
                receipt = json.loads(receive_frame(receiver.socket))
                check("delayed producer wakes FIFO and returns exact NUL/nonUTF8 receipt", receipt["code"] == "CPF0000" and row(receipt)["DATA_HEX"] == "00ff80" and count() == "0")
                receiver.close()
                started = time.monotonic()
                timed_out = receive(wait=1, succeeds=False)
                check("finite empty wait times out with no result rows", timed_out["code"] == "CPF0001" and not timed_out.get("tables") and 0.9 <= time.monotonic() - started < 3)
                send("aa")
                check("timeout leaves no orphan receive to consume a future entry", count() == "1" and row(receive())["DATA_HEX"] == "aa")
                for wait in [-1, 31, "*NOMAX"]:
                    rejected = receive(wait=wait, succeeds=False)
                    check("invalid finite wait fails before receiving: " + str(wait), rejected["code"] == "CPF0006" and count() == "0")
                identity = row(session.call("DSPDTAQ", "DTAQ(QGPL/WAITBIN)", structured=True))["ID"]
                rejected = session.call("RCVDTAQ", "DTAQ(QGPL/WAITBIN)", "RCVFMT(*HEX)", "WAIT(1)", f"OBJID({identity})", succeeds=False)
                check("explicit reviewed OBJID retains its WAIT0-only contract", rejected["code"] == "CPF0006")
                send("001122")
                send("")
                started = time.monotonic()
                too_big = receive(2, 2, succeeds=False)
                check("oversized head is immediate error with no retry skip or consume", too_big["code"] == "CPF0001" and time.monotonic() - started < 0.8 and count() == "2")
                check("explicit larger bound receives the same head then successful empty entry", row(receive(3))["DATA_HEX"] == "001122" and row(receive(0))["LENGTH"] == "0")

                receivers = [peer() for _ in range(4)]
                for receiver in receivers:
                    pending(receiver, maximum=2)
                for number in range(4):
                    send(f"00{number:02x}")
                receipts = [row(json.loads(receive_frame(receiver.socket))) for receiver in receivers]
                ordered = sorted(receipts, key=lambda item: int(item["SEQUENCE"]))
                check("concurrent waiting consumers each receive one unique committed entry", len({r["SEQUENCE"] for r in receipts}) == 4 and [r["DATA_HEX"] for r in ordered] == [f"00{n:02x}" for n in range(4)] and count() == "0")
                for receiver in receivers:
                    receiver.close()

                native = dict(environment, L400_RUNTIME_SOCKET=str(endpoint))
                c_source, c_binary = directory / "wait.c", directory / "wait-c"
                c_source.write_text(C_SOURCE.replace("QGPL/FIFOABI", "QGPL/WAITBIN").replace("MAXLEN(256)", "MAXLEN(256) WAIT(2)").replace("MAXLEN(0)", "MAXLEN(0) WAIT(2)"))
                run(["cc", c_source, "-I", include, binaries / "libl400.a", "-lm", "-ldl", "-lpthread", "-o", c_binary])
                cobol_source, cobol_binary = directory / "wait.cbl", directory / "wait-cobol"
                cobol_source.write_text(COBOL_SOURCE.replace("DTAQ(QGPL/BINABI) KEYHEX(01) PEEK(*NO) OBJID(@ID@)", "DTAQ(QGPL/WAITBIN) RCVFMT(*HEX) WAIT(2)").replace("by value size 4 7", "by value size 4 4"))
                run([binaries / "cob400c", "--input", cobol_source, "--output", cobol_binary, "--include", include])

                def compile_cl(name, source):
                    path, binary = directory / (name + ".clp"), directory / name
                    path.write_text(source.replace("QGPL/FIFOABI", "QGPL/WAITBIN"))
                    run([binaries / "clc", "--input", path, "--output", binary])
                    return binary

                cl_binary = compile_cl("wait-cl", cl_source(8, "00ff80").replace("RCVFMT(*HEX)", "RCVFMT(*HEX) WAIT(2)"))
                for label, argv, payload in [("C256", [c_binary, "bytes"], bytes(range(256)).hex()), ("C-empty", [c_binary, "empty"], ""), ("COBOL256", [cobol_binary], bytes(range(256)).hex()), ("CL", [cl_binary], "00ff80")]:
                    process = subprocess.Popen([str(a) for a in argv], env=native, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
                    time.sleep(0.15)
                    check(label + " program remains live while queue is empty", process.poll() is None and count() == "0")
                    send(payload)
                    stdout, stderr = process.communicate(timeout=5)
                    evidence["commands"].append({"argv": [str(a) for a in argv], "exit": process.returncode, "stdout": stdout, "stderr": stderr})
                    check(label + " native wait receives exact payload and resizes only cached result", process.returncode == 0 and count() == "0")
                called_source = directory / "called-wait.clp"
                called_source.write_text(cl_source(8, "00ff80").replace("QGPL/FIFOABI", "QGPL/WAITBIN").replace("RCVFMT(*HEX)", "RCVFMT(*HEX) WAIT(2)"))
                called_program = root / "QGPL/WAITPGM"
                run([binaries / "clc", "--input", called_source, "--output", called_program], dict(environment, L400_ROOT=str(root), L400_TOOLCHAIN_ARTIFACT_ONLY="0"))
                caller = peer()
                send_frame(caller.socket, json.dumps({"version": 1, "command": "CALL", "arguments": ["PGM(QGPL/WAITPGM)"], "structured": True}).encode())
                check("cataloged CL CALL remains pending on inherited binary wait", not select.select([caller.socket], [], [], 0.1)[0])
                send("00ff80")
                returned = json.loads(receive_frame(caller.socket))
                check("CL CALL receives in caller context and returns success without another session", returned["code"] == "CPF0000" and returned["session"]["job_id"] == caller.info["job_id"] and count() == "0")
                caller.close()
                timeout_cl = compile_cl("timeout-cl", cl_source(8, expected_error="CPF0001").replace("RCVFMT(*HEX)", "RCVFMT(*HEX) WAIT(1)"))
                result = subprocess.run([str(timeout_cl)], env=native, capture_output=True, text=True, timeout=4)
                check("CL timeout clears HEXVAR sets LENVAR-1 and MONMSG handles CPF", result.returncode == 0 and count() == "0")

                receiver = peer()
                pending(receiver)
                area_path = root / "QGPL/WAITBIN"
                os.setxattr(area_path, "user.l400.id", b"replacement-fixture-id")
                changed = json.loads(receive_frame(receiver.socket))
                check("identity change during sleep aborts before a replacement receive", changed["code"] == "CPF0006" and not changed.get("tables"))
                receiver.close()
                send("bb")
                check("identity-aborted waiter leaves future entry untouched", row(receive())["DATA_HEX"] == "bb")

                receiver = peer()
                pending(receiver, wait=30)
                qtemp = root / ".jobs" / receiver.info["job_id"] / "QTEMP"
                check("disconnect fixture has a real job-private QTEMP", qtemp.is_dir())
                receiver.close()
                deadline = time.monotonic() + 3
                while qtemp.exists() and time.monotonic() < deadline:
                    time.sleep(0.01)
                check("full disconnect cancels WAIT30 and cleans the job before a future send", not qtemp.exists())
                send("cc")
                check("disconnected waiter never consumes later work", count() == "1" and row(receive())["DATA_HEX"] == "cc")
                receiver = peer()
                pending(receiver)
                receiver.socket.shutdown(socket.SHUT_WR)
                send("dd")
                final_reply = json.loads(receive_frame(receiver.socket))
                check("write half-close still permits final waited receipt", final_reply["code"] == "CPF0000" and row(final_reply)["DATA_HEX"] == "dd")
                receiver.close()
                receiver = peer()
                pending(receiver, wait=30)
                started = time.monotonic()
                stop()
                try:
                    shutdown = json.loads(receive_frame(receiver.socket))["code"]
                except (EOFError, ConnectionResetError):
                    shutdown = "EOF"
                evidence["shutdown_response"] = shutdown
                check("service shutdown cancels WAIT30 promptly without a successful receipt", shutdown in ["EOF", "CPF9898"] and time.monotonic() - started < 3)
                receiver.close()
                start()
                send("ee")
                check("restart has no recovered or replayed consuming wait", row(receive())["DATA_HEX"] == "ee" and count() == "0")
                evidence["result"] = "passed"
            finally:
                for client in peers:
                    client.close()
                stop()
                evidence["runtime_log"] = log_path.read_text()[-16384:]
    except Exception as error:
        evidence["error"] = repr(error)
        raise
    finally:
        args.evidence.parent.mkdir(parents=True, exist_ok=True)
        args.evidence.write_text(json.dumps(evidence, indent=2) + "\n")


if __name__ == "__main__":
    main()
