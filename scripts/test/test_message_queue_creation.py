#!/usr/bin/env python3
"""Real authenticated private CRTMSGQ with messaging, compiled CL and concurrent creation."""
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
    report = {"result": "FAIL", "scope": "Actual UID private authenticated CRTMSGQ/CL/messages/retention/restart/concurrent clients; no real foreign UID, PG, ARM64, full or installed ISO acceptance", "checks": [], "responses": [], "jobs": []}
    child = session = None
    parent_nice = os.getpriority(os.PRIO_PROCESS, 0)

    def check(label, valid):
        report["checks"].append({"label": label, "status": "PASS" if valid else "FAIL"})
        if not valid:
            raise AssertionError(label)
        print("PASS", label, flush=True)

    try:
        with ExitStack() as cleanup:
            directory = Path(cleanup.enter_context(tempfile.TemporaryDirectory(prefix="l400-message-queue-")))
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

            def create(spec, text=""):
                return row(call("CRTMSGQ", f"MSGQ({spec})", f"TEXT({quote(text)})", structured=True))

            def send(queue, body, kind="*INFO", key="shared"):
                return int(row(call("SNDPGMMSG", f"TOMSGQ({queue})", f"MSG({quote(body)})", f"MSGTYPE({kind})", f"KEY({key})", structured=True))["NUMBER"])

            def compile_program(name, source):
                call("ADDPFM", "FILE(QGPL/QSRC)", f"MBR({name})", "SRCTYPE(CLP)")
                revision = call("L400SRC", "OP(READ)", "FILE(QGPL/QSRC)", f"MBR({name})", structured=True)["tables"][0]["rows"][0][1]
                call("L400SRC", "OP(WRITE)", "FILE(QGPL/QSRC)", f"MBR({name})", f"CONTENT({quote(source)})", f"REVISION({revision})")
                call("CRTCLPGM", f"PGM(QGPL/{name})", "SRCFILE(QGPL/QSRC)", f"SRCMBR({name})")

            def messages():
                return json.loads((root / ".messages/state.json").read_text())

            start()
            check("real runtime authenticates current UID", session.info["uid"] == os.getuid())
            before = (root / ".messages/state.json").read_bytes()
            first = create("QGPL/ONE", "José queue 東京")
            second = create("TWO")
            check("explicit and current-library queues return typed fresh distinct identities", [first[k] for k in ["LIBRARY", "NAME", "TYPE"]] == ["QGPL", "ONE", "*MSGQ"] and [second[k] for k in ["LIBRARY", "NAME", "TYPE"]] == ["QGPL", "TWO", "*MSGQ"] and len(first["ID"]) == len(second["ID"]) == 32 and first["ID"] != second["ID"])
            for name, item in [("ONE", first), ("TWO", second)]:
                path = root / "QGPL" / name
                check("created queue is mode0600 and logical owner is actual peer: " + name, path.stat().st_mode & 0o777 == 0o600 and os.getxattr(path, "user.l400.owner_uid").decode() == str(os.getuid()) and os.getxattr(path, "user.l400.id").decode() == item["ID"])
                auth = call("DSPOBJAUT", f"OBJ(QGPL/{name})", "OBJTYPE(*MSGQ)", structured=True)
                check("created queue denies public access: " + name, "*EXCLUDE" in auth["message"])
            check("queue creation never mutates message snapshot", (root / ".messages/state.json").read_bytes() == before)
            one = send("QGPL/ONE", "one-private")
            two = send("QGPL/TWO", "two-private")
            check("identical send key remains independent for distinct queue IDs", one != two and [(m["queue_id"], m["text"]) for m in messages()["inquiries"]] == [(first["ID"], "one-private"), (second["ID"], "two-private")])
            private_one = call("DSPMSG", "MSGQ(QGPL/ONE)")
            private_two = call("DSPMSG", "MSGQ(QGPL/TWO)")
            check("authenticated reads preserve queue isolation", "one-private" in private_one["message"] and "two-private" not in private_one["message"] and "two-private" in private_two["message"] and "one-private" not in private_two["message"])
            stable = (root / ".messages/state.json").read_bytes()
            duplicate = call("CRTMSGQ", "MSGQ(QGPL/ONE)", "TEXT('replacement')", success=False)
            check("duplicate creation preserves object ID and existing messages", duplicate["code"] == "CPF0001" and os.getxattr(root / "QGPL/ONE", "user.l400.id").decode() == first["ID"] and (root / ".messages/state.json").read_bytes() == stable)
            for raw in [["MSGQ(QTEMP/TEMP)"], ["MSGQ(*LIBL/NEW)"], ["MSGQ(QGPL/../ESCAPE)"], ["MSGQ(QGPL/BAD)", "AUT(*ALL)"], ["MSGQ(QGPL/BAD)", "OWNER(ROOT)"], ["MSGQ(QGPL/BAD)", "FORCE(*YES)"], ["MSGQ(QGPL/BAD)", "TEXT(" + quote("é" * 129) + ")"]]:
                response = call("CRTMSGQ", *raw, success=False)
                check("unsafe or unsupported creation rejected without namespace effect: " + raw[0], response["code"] in ["CPF0001", "CPF0006"] and not (root / "QGPL/BAD").exists() and not (root / "ESCAPE").exists())
            call("CHGCURLIB", "CURLIB(QSYS)")
            current = create("CURRENT")
            check("unqualified creation follows authenticated current library", current["LIBRARY"] == "QSYS" and (root / "QSYS/CURRENT").exists())
            call("CHGCURLIB", "CURLIB(QGPL)")
            call("CRTSRCPF", "FILE(QGPL/QSRC)")
            source = "PGM PARM(&QUEUE &TEXT)\nDCL VAR(&QUEUE) TYPE(*CHAR) LEN(64)\nDCL VAR(&TEXT) TYPE(*CHAR) LEN(256)\nCRTMSGQ MSGQ(&QUEUE) TEXT(&TEXT)\nENDPGM\n"
            compile_program("MAKEQ", source)
            called = call("CALL", "PGM(QGPL/MAKEQ)", "PARM('QGPL/CLQUEUE' 'CL José 東京')")
            check("compiled CL creates private MSGQ through authenticated runtime", called["code"] == "CPF0000" and os.getxattr(root / "QGPL/CLQUEUE", "user.l400.objtype").decode() == "*MSGQ" and os.getxattr(root / "QGPL/CLQUEUE", "user.l400.text").decode() == "CL José 東京")
            with ThreadPoolExecutor(max_workers=2) as executor:
                def simultaneous(_):
                    peer = Session(endpoint)
                    try:
                        data = json.dumps({"version": 1, "command": "CRTMSGQ", "arguments": ["MSGQ(QGPL/RACE)"], "structured": True}).encode()
                        peer.socket.sendall(struct.pack("!I", len(data)) + data)
                        return json.loads(peer.receive(struct.unpack("!I", peer.receive(4))[0]))
                    finally:
                        peer.close()
                # Each independent connection gets one attempt; no hidden retries.
                racing = list(executor.map(simultaneous, range(2)))
            report["concurrent_responses"] = racing
            check("concurrent create publishes once and never adopts or overwrites", sum(item["code"] == "CPF0000" for item in racing) == 1 and (root / "QGPL/RACE").exists())
            inquiry = send("QGPL/ONE", "answer-me", "*INQ", "question")
            call("SNDRPY", "MSGQ(QGPL/ONE)", f"MSGKEY({inquiry})", "RPY('answered')", "KEY(reply)")
            for number in [one, inquiry]:
                call("L400ACKMSG", "MSGQ(QGPL/ONE)", f"MSGKEY({number})", f"KEY(ack-{number})")
            plan = row(call("L400RTNMSG", "MSGQ(QGPL/ONE)", "OP(*PLAN)", "KEEP(0)", f"OBJID({first['ID']})", structured=True))
            applied = call("L400RTNMSG", "MSGQ(QGPL/ONE)", "OP(*APPLY)", "KEEP(0)", f"OBJID({first['ID']})", f"PLAN({plan['PLAN']})", "KEY(retain)", "CONFIRM(*YES)", structured=True)
            check("newly created queue supports inquiry/reply/ACK and reviewed retention", row(applied)["REMOVE_COUNT"] == "2" and len(messages()["retention"]) == 1 and [m["queue_id"] for m in messages()["inquiries"]] == [second["ID"]])
            identities = {name: os.getxattr(root / "QGPL" / name, "user.l400.id").decode() for name in ["ONE", "TWO", "CLQUEUE", "RACE"]}
            stable = (root / ".messages/state.json").read_bytes()
            stop()
            start()
            check("runtime restart preserves queue IDs and exact retained history", identities == {name: os.getxattr(root / "QGPL" / name, "user.l400.id").decode() for name in identities} and (root / ".messages/state.json").read_bytes() == stable)
            retry = call("SNDPGMMSG", "TOMSGQ(QGPL/ONE)", "MSG('one-private')", "MSGTYPE(*INFO)", "KEY(shared)", structured=True)
            check("new queue retry after retirement/restart never resurrects payload", row(retry)["STATE"] == "REMOVED" and row(retry)["NUMBER"] == str(one) and (root / ".messages/state.json").read_bytes() == stable)
            report["final_snapshot"] = messages()
            report["identities"] = identities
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
