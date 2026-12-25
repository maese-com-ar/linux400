#!/usr/bin/env python3
"""Actual authenticated cardinality retention and retry/restart with synthetic messages."""
import argparse
from contextlib import ExitStack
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
    env = dict(os.environ)
    for key in ["L400_RUNTIME_SOCKET", "L400_RUNTIME_FD", "L400_ROOT", "L400_RUN_DIR", "L400_SPOOL_DIR"]:
        env.pop(key, None)
    report = {"result": "FAIL", "scope": "Actual current UID, authenticated messages/CL, explicit cardinality plans; no automatic age policy, foreign UID, ARM64, ISO, cgroups or operational acceptance", "checks": [], "responses": [], "jobs": []}
    child = session = None
    parent_nice = os.getpriority(os.PRIO_PROCESS, 0)

    def check(label, valid):
        report["checks"].append({"label": label, "status": "PASS" if valid else "FAIL"})
        if not valid:
            raise AssertionError(label)
        print("PASS", label, flush=True)

    try:
        with ExitStack() as cleanup:
            directory = Path(cleanup.enter_context(tempfile.TemporaryDirectory(prefix="l400-message-retention-")))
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

            def send(key, kind="*INFO", body=None):
                return int(row(call("SNDPGMMSG", "TOMSGQ(QSYS/QSYSOPR)", f"KEY({key})", f"MSGTYPE({kind})", f"MSG({quote(body or ('private-' + key))})", structured=True))["NUMBER"])

            def ack(number):
                call("L400ACKMSG", "MSGQ(QSYS/QSYSOPR)", f"MSGKEY({number})", f"KEY(ack-{number})")

            def plan(keep=1):
                result = call("L400RTNMSG", "MSGQ(QSYS/QSYSOPR)", "OP(*PLAN)", f"KEEP({keep})", f"OBJID({queue_id})", structured=True)
                check("plan includes no private text, reply or dedup keys", "private-" not in json.dumps(result) and "send-one" not in json.dumps(result))
                return row(result)

            def apply(digest, keep=1, key="batch", **options):
                return call("L400RTNMSG", "MSGQ(QSYS/QSYSOPR)", "OP(*APPLY)", f"KEEP({keep})", f"OBJID({queue_id})", f"PLAN({digest})", f"KEY({key})", "CONFIRM(*YES)", structured=True, **options)

            def snapshot():
                return json.loads((root / ".messages/state.json").read_text())

            def compile_program(name, source):
                call("ADDPFM", "FILE(QGPL/RTNSRC)", f"MBR({name})", "SRCTYPE(CLP)")
                revision = call("L400SRC", "OP(READ)", "FILE(QGPL/RTNSRC)", f"MBR({name})", structured=True)["tables"][0]["rows"][0][1]
                call("L400SRC", "OP(WRITE)", "FILE(QGPL/RTNSRC)", f"MBR({name})", f"CONTENT({quote(source)})", f"REVISION({revision})")
                call("CRTCLPGM", f"PGM(QGPL/{name})", "SRCFILE(QGPL/RTNSRC)", f"SRCMBR({name})")

            start()
            check("native runtime retains actual peer UID", session.info["uid"] == os.getuid())
            queue_id = os.getxattr(root / "QSYS/QSYSOPR", "user.l400.id").decode()
            first = send("send-one")
            pending = send("pending", "*INQ")
            second = send("two", "*DIAG")
            unread = send("unread")
            newest = send("newest")
            for number in [first, second, newest]:
                ack(number)
            before = (root / ".messages/state.json").read_bytes()
            planned = plan()
            check("KEEP1 targets oldest attended only and preserves pending/unread", planned["NUMBERS"] == f"{first} {second}" and planned["REMOVE_COUNT"] == "2" and planned["ATTENDED"] == "3")
            check("plan is read-only", (root / ".messages/state.json").read_bytes() == before)
            for extra in [["CONFIRM(*YES)"], ["KEEP(65)"], ["OP(*INVALID)"], ["OBJID(replaced)"]]:
                # Rebuild instead of duplicate keywords: parser must also preserve its diagnostic.
                fields = {"MSGQ": "QSYS/QSYSOPR", "OP": "*PLAN", "KEEP": "1", "OBJID": queue_id}
                for field in extra:
                    key, value = field.split("(", 1)
                    fields[key] = value[:-1]
                response = call("L400RTNMSG", *[f"{key}({value})" for key, value in fields.items()], success=False)
                check("invalid plan parameters leave snapshot unchanged: " + extra[0], response["code"] == "CPF0001" and (root / ".messages/state.json").read_bytes() == before)
            no_confirm = call("L400RTNMSG", "MSGQ(QSYS/QSYSOPR)", "OP(*APPLY)", "KEEP(1)", f"OBJID({queue_id})", f"PLAN({planned['PLAN']})", "KEY(batch)", success=False)
            check("apply requires explicit confirmation before any effect", no_confirm["code"] == "CPF0001" and (root / ".messages/state.json").read_bytes() == before)
            added = send("later")
            ack(added)
            changed = (root / ".messages/state.json").read_bytes()
            stale = apply(planned["PLAN"], success=False)
            check("changed queue invalidates plan without partial removal", stale["code"] == "CPF0001" and (root / ".messages/state.json").read_bytes() == changed)
            planned = plan()
            check("fresh plan includes all surplus attended and keeps newest", planned["NUMBERS"] == f"{first} {second} {newest}")
            call("CRTSRCPF", "FILE(QGPL/RTNSRC)")
            compile_program("PLANRTN", "PGM PARM(&QUEUE &ID)\nDCL VAR(&QUEUE) TYPE(*CHAR) LEN(32)\nDCL VAR(&ID) TYPE(*CHAR) LEN(128)\nL400RTNMSG MSGQ(&QUEUE) OP(*PLAN) KEEP(1) OBJID(&ID)\nENDPGM\n")
            cl_plan = call("CALL", "PGM(QGPL/PLANRTN)", f"PARM('QSYS/QSYSOPR' '{queue_id}')")
            check("compiled CL plan uses authenticated service and same review digest", planned["PLAN"] in cl_plan["message"] and "PLANNED" in cl_plan["message"] and (root / ".messages/state.json").read_bytes() == changed)
            compile_program("APPLYRTN", "PGM PARM(&QUEUE &ID &PLAN &KEY)\nDCL VAR(&QUEUE) TYPE(*CHAR) LEN(32)\nDCL VAR(&ID) TYPE(*CHAR) LEN(128)\nDCL VAR(&PLAN) TYPE(*CHAR) LEN(64)\nDCL VAR(&KEY) TYPE(*CHAR) LEN(128)\nL400RTNMSG MSGQ(&QUEUE) OP(*APPLY) KEEP(1) OBJID(&ID) PLAN(&PLAN) KEY(&KEY) CONFIRM(*YES)\nENDPGM\n")
            cl_apply = call("CALL", "PGM(QGPL/APPLYRTN)", f"PARM('QSYS/QSYSOPR' '{queue_id}' '{planned['PLAN']}' 'batch')")
            check("compiled CL applies reviewed plan through authenticated command bridge", "RECORDED" in cl_apply["message"] and planned["PLAN"] in cl_apply["message"])
            applied = row(apply(planned["PLAN"]))
            state = snapshot()
            check("single durable apply removes exact reviewed numbers and preserves protected records", applied["STATE"] == "RECORDED" and applied["NUMBERS"] == planned["NUMBERS"] and [m["number"] for m in state["inquiries"] if m["queue_id"] == queue_id] == [pending, unread, added])
            check("ledger and tombstones preserve original decision without payload", state["version"] == 9 and len(state["retention"]) == 1 and state["retention"][0]["numbers"] == [first, second, newest] and "private-send-one" not in json.dumps(state) and "private-two" not in json.dumps(state) and "private-newest" not in json.dumps(state))
            original_actor = state["retention"][0]["actor"]
            stable = (root / ".messages/state.json").read_bytes()
            check("same operation returns recorded result without mutation", row(apply(planned["PLAN"])) == applied and (root / ".messages/state.json").read_bytes() == stable)
            conflict = apply(planned["PLAN"], keep=0, success=False)
            check("conflicting operation key fails without mutation", conflict["code"] == "CPF0001" and (root / ".messages/state.json").read_bytes() == stable)
            retry = call("SNDPGMMSG", "TOMSGQ(QSYS/QSYSOPR)", "KEY(send-one)", "MSGTYPE(*INFO)", "MSG('private-send-one')", structured=True)
            check("retry of retired send reports removed without resurrection", row(retry) == {"NUMBER": str(first), "STATE": "REMOVED"} and (root / ".messages/state.json").read_bytes() == stable)
            stop()
            start()
            check("daemon restart preserves exact ledger and retry original actor/job", row(apply(planned["PLAN"])) == applied and snapshot()["retention"][0]["actor"] == original_actor and (root / ".messages/state.json").read_bytes() == stable)
            wrong_id = call("L400RTNMSG", "MSGQ(QSYS/QSYSOPR)", "OP(*APPLY)", "KEEP(1)", "OBJID(replaced)", f"PLAN({planned['PLAN']})", "KEY(batch)", "CONFIRM(*YES)", success=False)
            check("retry revalidates reviewed queue ID before returning old decision", wrong_id["code"] == "CPF0001" and (root / ".messages/state.json").read_bytes() == stable)
            # Existing ACK/removal paths must preserve schema9 after a batch decision.
            ack(unread)
            call("L400DLTMSG", "MSGQ(QSYS/QSYSOPR)", f"MSGKEY({unread})", "KEY(single)")
            check("legacy ACK and individual removal preserve schema9 ledger", snapshot()["version"] == 9 and len(snapshot()["retention"]) == 1)
            empty = plan(64)
            stable = (root / ".messages/state.json").read_bytes()
            check("empty apply records no artificial batch and preserves bytes", row(apply(empty["PLAN"], keep=64, key="empty"))["STATE"] == "NO_CHANGE" and (root / ".messages/state.json").read_bytes() == stable)
            healthy_bytes = (root / ".messages/state.json").read_bytes()
            stop()
            forged = json.loads(healthy_bytes)
            forged["version"] = 6
            (root / ".messages/state.json").write_text(json.dumps(forged))
            rejected = False
            try:
                start()
            except RuntimeError:
                rejected = True
            finally:
                stop()
            check("real startup rejects retention ledger smuggled into legacy schema", rejected and snapshot()["version"] == 6)
            (root / ".messages/state.json").write_bytes(healthy_bytes)
            start()
            check("restoring only synthetic payload preserves original batch retry after rejection", row(apply(planned["PLAN"])) == applied and (root / ".messages/state.json").read_bytes() == healthy_bytes)
            report["final_snapshot"] = snapshot()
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
