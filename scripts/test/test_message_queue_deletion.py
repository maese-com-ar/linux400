#!/usr/bin/env python3
"""Real authenticated conservative DLTMSGQ and no-history-purge invariant."""
import argparse
from contextlib import ExitStack
from concurrent.futures import ThreadPoolExecutor
import json
import struct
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
    env = dict(os.environ)
    for key in ["L400_RUNTIME_SOCKET", "L400_RUNTIME_FD", "L400_ROOT", "L400_RUN_DIR", "L400_SPOOL_DIR"]:
        env.pop(key, None)
    report = {"result": "FAIL", "scope": "Actual current UID, private queues and runtime, DLTMSGQ with unknown-persistence refusal, CL and send/delete race; no full/ARM64/ISO/foreign UID/PG acceptance", "checks": [], "responses": [], "jobs": []}
    child = session = None
    parent_nice = os.getpriority(os.PRIO_PROCESS, 0)

    def check(label, valid):
        report["checks"].append({"label": label, "status": "PASS" if valid else "FAIL"})
        if not valid:
            raise AssertionError(label)
        print("PASS", label, flush=True)

    try:
        with ExitStack() as cleanup:
            directory = Path(cleanup.enter_context(tempfile.TemporaryDirectory(prefix="l400-message-queue-delete-")))
            root, endpoint, log = directory / "root", directory / "runtime.sock", directory / "runtime.log"
            subprocess.run([str(binaries / "l400-bootstrap"), "--root", str(root), "--quiet"], env=env, check=True, capture_output=True)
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

            def start(nice_delta=0):
                nonlocal child, session
                with log.open("a") as stream:
                    child = subprocess.Popen([str(binaries / "l400-runtime"), "--root", str(root), "--socket", str(endpoint), "--toolchain-config", str(config)], env=env, stdout=stream, stderr=stream,
                                             preexec_fn=(lambda: os.nice(nice_delta)) if nice_delta else None)
                deadline = time.monotonic() + 10
                while session is None:
                    if child.poll() is not None or time.monotonic() > deadline:
                        raise RuntimeError(log.read_text())
                    try:
                        session = Session(endpoint)
                    except (FileNotFoundError, ConnectionRefusedError):
                        time.sleep(0.01)
                assert session.info["uid"] == os.getuid()

            def call(command, *arguments, success=True, structured=False):
                response = session.call(command, *arguments, succeeds=success, structured=structured)
                report["responses"].append({"command": command, "arguments": arguments, "response": response})
                return response

            def state():
                return json.loads((root / ".scheduler/state.json").read_text())

            def terminal(number):
                deadline = time.monotonic() + 15
                while True:
                    table = call("WRKJOB", f"JOB({number})", structured=True)["tables"][0]
                    row = dict(zip(table["columns"], table["rows"][0]))
                    if row["STATE"] in ["Completed", "Failed", "Interrupted", "Cancelled", "Ended"]:
                        return row
                    if time.monotonic() > deadline:
                        raise TimeoutError("job " + str(number))
                    time.sleep(0.02)

            def row(response):
                table = response["tables"][0]
                return dict(zip(table["columns"], table["rows"][0]))

            def create(name):
                return row(call("CRTMSGQ", f"MSGQ(QGPL/{name})", structured=True))["ID"]

            def delete(name, objid, **options):
                return call("DLTMSGQ", f"MSGQ(QGPL/{name})", f"OBJID({objid})", "CONFIRM(*YES)", structured=True, **options)

            def snapshot():
                return json.loads((root / ".messages/state.json").read_text())

            def send(name, key):
                return int(row(call("SNDPGMMSG", f"TOMSGQ(QGPL/{name})", f"KEY({key})", "MSGTYPE(*INFO)", "MSG('private-history')", structured=True))["NUMBER"])

            def compile_program(name, source):
                call("ADDPFM", "FILE(QGPL/DELSRC)", f"MBR({name})", "SRCTYPE(CLP)")
                revision = call("L400SRC", "OP(READ)", "FILE(QGPL/DELSRC)", f"MBR({name})", structured=True)["tables"][0]["rows"][0][1]
                call("L400SRC", "OP(WRITE)", "FILE(QGPL/DELSRC)", f"MBR({name})", f"CONTENT({quote(source)})", f"REVISION({revision})")
                call("CRTCLPGM", f"PGM(QGPL/{name})", "SRCFILE(QGPL/DELSRC)", f"SRCMBR({name})")

            start()
            check("native deletion uses actual authenticated UID", session.info["uid"] == os.getuid())
            objid = create("VIRGIN")
            message_file = root / ".messages/state.json"
            original = message_file.read_bytes()
            for arguments in [["MSGQ(QGPL/VIRGIN)"], ["MSGQ(QGPL/VIRGIN)", f"OBJID({objid})", "CONFIRM(*NO)"], ["MSGQ(QGPL/VIRGIN)", "OBJID(wrong)", "CONFIRM(*YES)"], ["MSGQ(QGPL/VIRGIN)", f"OBJID({objid})", "CONFIRM(*YES)", "FORCE(*YES)"]]:
                response = call("DLTMSGQ", *arguments, success=False)
                check("invalid deletion review has no namespace or message effect", response["code"] == "CPF0001" and (root / "QGPL/VIRGIN").exists() and message_file.read_bytes() == original)
            for command, arguments in [("DLTOBJ", ["OBJ(QGPL/VIRGIN)", "OBJTYPE(*MSGQ)", "CONFIRM(*YES)"]), ("RNMOBJ", ["OBJ(QGPL/VIRGIN)", "OBJTYPE(*MSGQ)", "NEWNAME(MOVED)"])]:
                response = call(command, *arguments, success=False)
                check("generic namespace command still requires specialized lifecycle: " + command, response["code"] == "CPF0001" and "specialized lifecycle" in response["message"] and (root / "QGPL/VIRGIN").exists() and not (root / "QGPL/MOVED").exists())
            for changed in [b"corrupt", json.dumps(dict(snapshot(), next_number=snapshot()["next_number"] + 1)).encode()]:
                try:
                    message_file.write_bytes(changed)
                    response = delete("VIRGIN", objid, success=False)
                    check("unknown or externally changed message snapshot blocks empty queue deletion", response["code"] == "CPF0001" and (root / "QGPL/VIRGIN").exists() and message_file.read_bytes() == changed)
                finally:
                    message_file.write_bytes(original)
                blocked = call("SNDPGMMSG", "TOMSGQ(QGPL/VIRGIN)", "KEY(blocked)", "MSGTYPE(*INFO)", "MSG('no overwrite')", success=False)
                check("detected persistence uncertainty blocks later writes until reopen", blocked["code"] == "CPF0001" and message_file.read_bytes() == original)
                stop()
                start()
            deleted = row(delete("VIRGIN", objid))
            check("virgin queue deletion records exact reviewed ID without changing messages", deleted == {"QUEUE_ID": objid, "STATE": "DELETED"} and not (root / "QGPL/VIRGIN").exists() and message_file.read_bytes() == original)
            absent = delete("VIRGIN", objid, success=False)
            check("delete retry reports absence without adopting any target", absent["code"] == "CPF0001" and not (root / "QGPL/VIRGIN").exists())
            absent_send = call("SNDPGMMSG", "TOMSGQ(QGPL/VIRGIN)", "KEY(absent)", "MSGTYPE(*INFO)", "MSG('no orphan')", success=False)
            check("send after deletion fails without admitting orphan history", absent_send["code"] == "CPF0001" and message_file.read_bytes() == original)
            replacement = create("VIRGIN")
            check("explicit recreation obtains a fresh ID", replacement != objid)
            old = delete("VIRGIN", objid, success=False)
            check("old review cannot delete the recreated queue", old["code"] == "CPF0001" and (root / "QGPL/VIRGIN").exists())
            call("CRTSRCPF", "FILE(QGPL/DELSRC)")
            source = "PGM PARM(&QUEUE &ID)\nDCL VAR(&QUEUE) TYPE(*CHAR) LEN(64)\nDCL VAR(&ID) TYPE(*CHAR) LEN(128)\nDLTMSGQ MSGQ(&QUEUE) OBJID(&ID) CONFIRM(*YES)\nENDPGM\n"
            compile_program("DELETEQ", source)
            cl = call("CALL", "PGM(QGPL/DELETEQ)", f"PARM('QGPL/VIRGIN' '{replacement}')")
            check("compiled CL uses authenticated specialized deletion", cl["code"] == "CPF0000" and "DELETED" in cl["message"] and not (root / "QGPL/VIRGIN").exists())
            used = create("USED")
            number = send("USED", "original")
            for stage in ["LIVE", "ATTENDED", "RETIRED"]:
                if stage == "ATTENDED":
                    call("L400ACKMSG", "MSGQ(QGPL/USED)", f"MSGKEY({number})", "KEY(ack)")
                elif stage == "RETIRED":
                    call("L400DLTMSG", "MSGQ(QGPL/USED)", f"MSGKEY({number})", "KEY(remove)")
                stable = message_file.read_bytes()
                response = delete("USED", used, success=False)
                check("durable references forbid deletion without implicit purge: " + stage, response["code"] == "CPF0001" and "references" in response["message"] and (root / "QGPL/USED").exists() and message_file.read_bytes() == stable)
            check("empty payload queue still retains tombstone identity", not [m for m in snapshot()["inquiries"] if m["queue_id"] == used] and any(m["queue_id"] == used for m in snapshot()["retired"]))
            batch = create("BATCH")
            n = send("BATCH", "batch-send")
            call("L400ACKMSG", "MSGQ(QGPL/BATCH)", f"MSGKEY({n})", "KEY(ack-batch)")
            planned = row(call("L400RTNMSG", "MSGQ(QGPL/BATCH)", "OP(*PLAN)", "KEEP(0)", f"OBJID({batch})", structured=True))
            call("L400RTNMSG", "MSGQ(QGPL/BATCH)", "OP(*APPLY)", "KEEP(0)", f"OBJID({batch})", f"PLAN({planned['PLAN']})", "KEY(batch)", "CONFIRM(*YES)")
            stable = message_file.read_bytes()
            denied = delete("BATCH", batch, success=False)
            check("retention decision and tombstones prevent empty queue deletion", denied["code"] == "CPF0001" and (root / "QGPL/BATCH").exists() and message_file.read_bytes() == stable)
            racing_id = create("RACE")
            def compete(command, arguments):
                peer = Session(endpoint)
                try:
                    payload = json.dumps({"version": 1, "command": command, "arguments": arguments, "structured": True}).encode()
                    peer.socket.sendall(struct.pack("!I", len(payload)) + payload)
                    return json.loads(peer.receive(struct.unpack("!I", peer.receive(4))[0]))
                finally:
                    peer.close()
            with ThreadPoolExecutor(max_workers=2) as executor:
                tasks = [executor.submit(compete, "DLTMSGQ", ["MSGQ(QGPL/RACE)", f"OBJID({racing_id})", "CONFIRM(*YES)"]), executor.submit(compete, "SNDPGMMSG", ["TOMSGQ(QGPL/RACE)", "KEY(race)", "MSGTYPE(*INFO)", "MSG('race-private')"])]
                raced = [task.result() for task in tasks]
            report["concurrent_responses"] = raced
            race_records = [m for m in snapshot()["inquiries"] if m["queue_id"] == racing_id]
            exists = (root / "QGPL/RACE").exists()
            check("send/delete race cannot leave orphaned admitted history", sum(item["code"] == "CPF0000" for item in raced) == 1 and all(item["code"] in ["CPF0000", "CPF0001", "CPF3202"] for item in raced) and ((exists and len(race_records) == 1 and raced[1]["code"] == "CPF0000") or (not exists and not race_records and raced[0]["code"] == "CPF0000")))
            stable = message_file.read_bytes()
            stop()
            start()
            check("restart preserves referenced queues and exact history", (root / "QGPL/USED").exists() and (root / "QGPL/BATCH").exists() and message_file.read_bytes() == stable)
            denied = delete("USED", used, success=False)
            retry = call("SNDPGMMSG", "TOMSGQ(QGPL/USED)", "KEY(original)", "MSGTYPE(*INFO)", "MSG('private-history')", structured=True)
            check("post-restart deletion remains denied and send retry never resurrects", denied["code"] == "CPF0001" and row(retry) == {"NUMBER": str(number), "STATE": "REMOVED"} and message_file.read_bytes() == stable)
            report["final_snapshot"] = snapshot()
            report["cl_source"] = source
            stop()
            report["runtime_log"] = log.read_text(errors="replace")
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
