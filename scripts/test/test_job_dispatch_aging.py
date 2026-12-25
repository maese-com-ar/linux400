#!/usr/bin/env python3
"""Confirmed dispatch-opportunity aging, persistent credit and actual C effects."""
import argparse
from contextlib import ExitStack
import hashlib
import json
import os
from pathlib import Path
import subprocess
import tempfile
import time

from test_runtime_database import Session

C_SOURCE = r'''
#include <errno.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <sys/resource.h>
#include <unistd.h>
extern uint32_t l400_command_buffer(const unsigned char *,uint32_t);
int main(int argc,char **argv) {
 if(argc!=4 || !getenv("L400_RUNTIME_FD") || getenv("L400_RUNTIME_SOCKET"))return 10;
 errno=0;int actual=getpriority(PRIO_PROCESS,0);if(errno || actual!=atoi(argv[2]))return 11;
 printf("AGING-NATIVE %s uid=%lu nice=%d\n",argv[1],(unsigned long)getuid(),actual);fflush(stdout);
 char text[256];int length=snprintf(text,sizeof(text),"SNDDTAQ DTAQ(QGPL/ORDERQ) MSG('%s')",argv[1]);
 if(length<0 || (size_t)length>=sizeof(text) || l400_command_buffer((const unsigned char *)text,(uint32_t)length))return 12;
 sleep((unsigned int)atoi(argv[3]));return 0;
}
'''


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
    report = {"result": "FAIL", "scope": "Native C and DTAQ effects; current UID private runtime; no wall-clock aging, foreign UID, cgroups, ARM64, ISO or full operational acceptance", "checks": [], "responses": [], "jobs": [], "source": C_SOURCE, "source_sha256": hashlib.sha256(C_SOURCE.encode()).hexdigest()}
    child = session = None
    parent_nice = os.getpriority(os.PRIO_PROCESS, 0)

    def check(label, valid):
        report["checks"].append({"label": label, "status": "PASS" if valid else "FAIL"})
        if not valid:
            raise AssertionError(label)
        print("PASS", label, flush=True)

    try:
        with ExitStack() as cleanup:
            directory = Path(cleanup.enter_context(tempfile.TemporaryDirectory(prefix="l400-job-aging-")))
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

            def row(number):
                table = call("WRKJOB", f"JOB({number})", structured=True)["tables"][0]
                return dict(zip(table["columns"], table["rows"][0]))

            def definition(name, priority, step, cls="INHERIT"):
                call("L400CRTJOBD", f"JOBD(QGPL/{name})", f"CLS(QGPL/{cls})", "JOBQ(QBATCH)",
                     f"JOBPTY({priority})", "CURLIB(QGPL)", "INLLIBL(QGPL QSYS)",
                     *([] if step is None else [f"AGESTEP({step})"]))

            def submit(name, marker, expected=None, pause=0, routing=None):
                if expected is None:
                    expected = parent_nice
                response = call("SBMJOB", f"CMD(CALL PGM(QGPL/ORDER) PARM('{marker}' {expected} {pause}))",
                                f"JOB({marker})", f"JOBD(QGPL/{name})", *([f"RTGDTA({routing})"] if routing else []))
                number = int(response["message"].split()[1])
                report["jobs"].append({"number": number, "marker": marker, "jobd": name})
                return number

            def drain(count):
                return [call("RCVDTAQ", "DTAQ(QGPL/ORDERQ)")["message"] for _ in range(count)]

            def completed(number):
                result = terminal(number)
                check("native C completion with verified nice: " + str(number), result["STATE"] == "Completed")
                return result

            def identity(name):
                path = root / "QGPL" / name
                return os.getxattr(path, "user.l400.id").decode(), hashlib.sha256(path.read_bytes()).hexdigest()

            def revise(source, target, *extra):
                objid, digest = identity(source)
                call("L400REVJOBD", f"FROMJOBD(QGPL/{source})", f"JOBD(QGPL/{target})", f"OBJID({objid})",
                     f"DIGEST({digest})", "CONFIRM(*YES)", *extra)
                return json.loads(call("L400DSPJOBD", f"JOBD(QGPL/{target})")["message"])

            start()
            check("actual UID and daemon/parent nice retained", session.info["uid"] == os.getuid() and os.getpriority(os.PRIO_PROCESS, child.pid) == parent_nice)
            call("CHGJOBQ", "JOBQ(QBATCH)", "MAXACT(1)")
            call("HLDJOBQ", "JOBQ(QBATCH)")
            call("CRTDTAQ", "DTAQ(QGPL/ORDERQ)")
            call("CRTSRCPF", "FILE(QGPL/AGESRC)")
            call("ADDPFM", "FILE(QGPL/AGESRC)", "MBR(ORDER)", "SRCTYPE(C)")
            revision = call("L400SRC", "OP(READ)", "FILE(QGPL/AGESRC)", "MBR(ORDER)", structured=True)["tables"][0]["rows"][0][1]
            call("L400SRC", "OP(WRITE)", "FILE(QGPL/AGESRC)", "MBR(ORDER)", f"CONTENT({quote(C_SOURCE)})", f"REVISION({revision})")
            call("CRTPGM", "PGM(QGPL/ORDER)", "SRCFILE(QGPL/AGESRC)", "SRCMBR(ORDER)")
            call("L400CRTCLS", "CLS(QGPL/LOW)", "RUNPTY(99)", "CPUSEC(2)", "MEMMB(256)", "TIMEOUT(10)")
            call("L400CRTCLS", "CLS(QGPL/INHERIT)", "CPUSEC(2)", "MEMMB(256)", "TIMEOUT(10)")
            definition("AGED", 3, 1, "LOW")
            definition("HIGH", 1, None)
            definition("LEGACY", 3, None)
            d = json.loads(call("L400DSPJOBD", "JOBD(QGPL/AGED)")["message"])
            check("JOBD4 captures bounded step and legacy creation stays JOBD2", d["version"] == 4 and d["aging_step"] == 1 and json.loads(call("L400DSPJOBD", "JOBD(QGPL/LEGACY)")["message"])["version"] == 2)
            old = submit("AGED", "OLD", 19)
            newer = [submit("HIGH", name) for name in ["FIRST", "SECOND", "THIRD"]]
            call("RLSJOBQ", "JOBQ(QBATCH)")
            for number in [old, *newer]:
                completed(number)
            check("real effects resolve aging then FIFO before later high-priority job", drain(4) == ["FIRST", "SECOND", "OLD", "THIRD"])
            v = row(old)
            check("base JOBPTY and RUNPTY preserved while credit improves effective priority", [v[k] for k in ["JOBPTY", "EFFECTIVE_JOBPTY", "AGESTEP", "AGECREDIT", "RUNPTY", "NICE_TARGET"]] == ["3", "1", "1", "2", "99", "19"] and "nice=19" in call("DSPJOBLOG", f"JOB({old})")["message"])
            check("default admission reports disabled aging and inherited priority as NULL", [row(newer[0])[k] for k in ["AGESTEP", "AGECREDIT", "RUNPTY", "NICE_TARGET"]] == [None] * 4)
            for _ in range(4):
                row(old)
            check("queries and idle scheduler ticks never add credit", row(old)["AGECREDIT"] == "2")

            call("HLDJOBQ", "JOBQ(QBATCH)")
            held = submit("AGED", "HELD", 19)
            call("HLDJOB", f"JOB({held})")
            high = [submit("HIGH", name) for name in ["H1", "H2"]]
            call("RLSJOBQ", "JOBQ(QBATCH)")
            for number in high:
                completed(number)
            check("held admission earns no credit during actual eligible claims", row(held)["STATE"] == "Held" and row(held)["AGECREDIT"] == "0")
            call("RLSJOB", f"JOB({held})")
            completed(held)
            check("explicit release keeps credit and actual held effects occur last", drain(3) == ["H1", "H2", "HELD"] and row(held)["AGECREDIT"] == "0")

            call("HLDJOBQ", "JOBQ(QBATCH)")
            partial = submit("AGED", "OLDPART", 19)
            first = submit("HIGH", "P1", pause=2)
            call("RLSJOBQ", "JOBQ(QBATCH)")
            deadline = time.monotonic() + 10
            while row(partial)["AGECREDIT"] != "1":
                if time.monotonic() > deadline:
                    raise TimeoutError("partial claim")
                time.sleep(.01)
            call("HLDJOBQ", "JOBQ(QBATCH)")
            completed(first)
            check("partially aged queued job remains unlaunched before restart", row(partial)["STATE"] == "Queued" and row(partial)["AGECREDIT"] == "1")
            before = state()["jobs"][str(partial)]
            stop()
            start()
            check("runtime restart preserves partial durable credit and policy", state()["jobs"][str(partial)] == before and row(partial)["EFFECTIVE_JOBPTY"] == "2")
            later = [submit("HIGH", name) for name in ["P2", "P3"]]
            call("RLSJOBQ", "JOBQ(QBATCH)")
            for number in [partial, *later]:
                completed(number)
            check("persisted partial aging advances once and survives actual launch", drain(4) == ["P1", "P2", "OLDPART", "P3"] and row(partial)["AGECREDIT"] == "2")

            call("HLDJOBQ", "JOBQ(QBATCH)")
            pinned = submit("AGED", "PINNED", 19)
            original = identity("AGED")
            middle = revise("AGED", "AGE2", "AGESTEP(2)")
            keep = revise("AGE2", "AGEKEEP")
            clear = revise("AGEKEEP", "AGECLEAR", "AGESTEP(*NONE)")
            check("reviewed revisions keep omitted policy and explicit clear restores JOBD3 lineage", middle["aging_step"] == keep["aging_step"] == 2 and clear["version"] == 3 and "aging_step" not in clear and clear["previous"]["spec"] == "QGPL/AGEKEEP")
            new = submit("AGE2", "NEW", 19)
            cleared = submit("AGECLEAR", "CLEAR", 19)
            captured = state()["jobs"]
            check("admitted policy is immutable and only new admissions see revision", captured[str(pinned)]["policy"]["aging_step"] == 1 and captured[str(new)]["policy"]["aging_step"] == 2 and "aging_step" not in captured[str(cleared)]["policy"] and "dispatch_age" not in captured[str(cleared)] and identity("AGED") == original)
            call("RLSJOBQ", "JOBQ(QBATCH)")
            for number in [pinned, new, cleared]:
                completed(number)
            check("revision jobs execute without changing original source", drain(3) == ["PINNED", "NEW", "CLEAR"] and identity("AGED") == original)

            subsystem_id = os.getxattr(root / "QSYS/QBATCHSBS", "user.l400.id").decode()
            objid, digest = identity("INHERIT")
            call("L400CRTRTG", "RTG(QGPL/AGEROUTE)", "SBS(QSYS/QBATCHSBS)", f"SBSID({subsystem_id})", "SEQ(1)", "CMPVAL(ROUTE)", "CLS(QGPL/INHERIT)", f"CLSID({objid})", f"CLSDIGEST({digest})", "CONFIRM(*YES)")
            routed = submit("AGED", "ROUTED", routing="ROUTE")
            completed(routed)
            captured = state()["jobs"][str(routed)]["policy"]
            check("routing keeps JOBD aging while selected class replaces RUNPTY", captured["aging_step"] == 1 and "run_priority" not in captured and row(routed)["AGECREDIT"] == "0" and drain(1) == ["ROUTED"])

            call("HLDJOBQ", "JOBQ(QBATCH)")
            denied = submit("AGED", "TAMPER", 19)
            payload = root / "QGPL/AGED"
            original_bytes = payload.read_bytes()
            try:
                forged = json.loads(original_bytes)
                forged["aging_step"] = 2
                payload.write_text(json.dumps(forged))
                call("RLSJOBQ", "JOBQ(QBATCH)")
                denied_row = terminal(denied)
                output = call("DSPJOBLOG", f"JOB({denied})")["message"]
                check("tampered aging policy is rejected before C effects or replacement adoption", denied_row["STATE"] == "Failed" and "Admitted definition changed" in output and "AGING-NATIVE" not in output)
            finally:
                payload.write_bytes(original_bytes)

            for value in ["0", "1001", "-1", "bad"]:
                response = call("L400CRTJOBD", "JOBD(QGPL/BAD)", "CLS(QGPL/LOW)", "CURLIB(QGPL)", "INLLIBL(QGPL QSYS)", f"AGESTEP({value})", success=False)
                check("invalid AGESTEP has no published object: " + value, response["code"] == "CPF9898" and not (root / "QGPL/BAD").exists())
            check("scheduler14 and unchanged parent/daemon nice", state()["version"] == 14 and os.getpriority(os.PRIO_PROCESS, 0) == parent_nice and os.getpriority(os.PRIO_PROCESS, child.pid) == parent_nice)
            stop()
            report["final_snapshot"] = state()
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
