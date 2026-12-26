#!/usr/bin/env python3
"""Existing classified >30s batch, actual same UID, C/DTAQ, no PG or containers."""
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
#include <string.h>
#include <sys/resource.h>
#include <time.h>
#include <unistd.h>
extern uint32_t l400_command_buffer(const unsigned char *,uint32_t);
static int send(const char *mode,const char *stage) {
 char command[256];errno=0;int nice=getpriority(PRIO_PROCESS,0);if(errno)return 20;
 int n=snprintf(command,sizeof(command),"SNDDTAQ DTAQ(QGPL/LONGQ) MSG('%s %s uid=%lu nice=%d pid=%ld')",mode,stage,(unsigned long)getuid(),nice,(long)getpid());
 if(n<0 || (size_t)n>=sizeof(command))return 21;
 return l400_command_buffer((const unsigned char*)command,(uint32_t)n)?22:0;
}
int main(int argc,char **argv) {
 if(argc!=2 || (!strcmp(argv[1],"LONG")?0:strcmp(argv[1],"SHORT")))return 10;
 int result=send(argv[1],"START");if(result)return result;
 struct timespec left={.tv_sec=!strcmp(argv[1],"LONG")?35:3,.tv_nsec=0},remaining;
 while(nanosleep(&left,&remaining)) {if(errno!=EINTR)return 11;left=remaining;}
 printf("NATIVE_LONG_FINISH mode=%s\n",argv[1]);fflush(stdout);
 return send(argv[1],"END");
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
    report = {"result": "FAIL", "scope": "Existing D05AF/AG/AN same-UID native C and sled DTAQ, private runtime host45/class40, actual35s/priority/hold/restart; declared AS only, no PostgreSQL, aggregate kernel resources, containers, foreign UID, ARM64, installed ISO or full acceptance", "checks": [], "commands": [], "source": C_SOURCE, "source_sha256": hashlib.sha256(C_SOURCE.encode()).hexdigest(), "observations": {}}
    child = session = None
    parent_nice = os.getpriority(os.PRIO_PROCESS, 0)

    def check(label, passed):
        report["checks"].append({"label": label, "status": "PASS" if passed else "FAIL"})
        if not passed:
            raise AssertionError(label)
        print("PASS", label, flush=True)

    def row(response):
        table = response["tables"][0]
        return dict(zip(table["columns"], table["rows"][0]))

    def proc_start(pid):
        try:
            stat = Path(f"/proc/{pid}/stat").read_text()
            return stat[stat.rfind(")") + 1:].split()[19]
        except FileNotFoundError:
            return None

    try:
        with ExitStack() as cleanup:
            directory = Path(cleanup.enter_context(tempfile.TemporaryDirectory(prefix="l400-long-local-")))
            root, endpoint, log = directory / "root", directory / "runtime.sock", directory / "runtime.log"
            subprocess.run([str(binaries / "l400-bootstrap"), "--root", str(root), "--quiet"], env=env, check=True, capture_output=True)
            root.chmod(0o700)
            config = directory / "toolchain.json"
            config.write_text(json.dumps({"library_directory": str(binaries), "c": str(binaries / "c400c")}))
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

            def start(ceiling=45):
                nonlocal child, session
                with log.open("a") as stream:
                    child = subprocess.Popen([str(binaries / "l400-runtime"), "--root", str(root), "--socket", str(endpoint), "--toolchain-config", str(config), "--batch-execution-seconds", str(ceiling)], env=env, stdout=stream, stderr=stream)
                deadline = time.monotonic() + 10
                while session is None:
                    if child.poll() is not None or time.monotonic() > deadline:
                        raise RuntimeError(log.read_text())
                    try:
                        session = Session(endpoint)
                    except (FileNotFoundError, ConnectionRefusedError):
                        time.sleep(.01)

            def call(command, *arguments, success=True):
                response = session.call(command, *arguments, succeeds=success, structured=True)
                report["commands"].append({"command": command, "arguments": arguments, "response": response, "monotonic": time.monotonic()})
                return response

            def state():
                return json.loads((root / ".scheduler/state.json").read_text())

            def job(number):
                return row(call("WRKJOB", f"JOB({number})"))

            def terminal(number, maximum=8):
                deadline = time.monotonic() + maximum
                while True:
                    result = job(number)
                    if result["STATE"] in ["Completed", "Failed", "Interrupted", "Cancelled", "Ended"]:
                        return result
                    if time.monotonic() > deadline:
                        raise TimeoutError("job " + str(number))
                    time.sleep(.2)

            def budget():
                return row(call("L400DSPBUD", "SCOPE(*JOBQ)", "OBJ(QSYS/QBATCH)", f"OBJID({queue_id})"))

            def receive():
                return call("RCVDTAQ", "DTAQ(QGPL/LONGQ)", "WAIT(5)")["message"]

            def submit(jobd, mode):
                return int(call("SBMJOB", f"CMD(CALL PGM(QGPL/LONGGET) PARM({mode}))", f"JOBD(QGPL/{jobd})")["message"].split()[1])

            start()
            check("private runtime authenticates actual UID and preserves daemon nice", session.info["uid"] == os.getuid() and os.getpriority(os.PRIO_PROCESS, child.pid) == parent_nice)
            call("CHGJOBQ", "JOBQ(QBATCH)", "MAXACT(1)")
            call("CRTDTAQ", "DTAQ(QGPL/LONGQ)")
            call("CRTSRCPF", "FILE(QGPL/LONGSRC)")
            call("ADDPFM", "FILE(QGPL/LONGSRC)", "MBR(LONGGET)", "SRCTYPE(C)")
            revision = call("L400SRC", "OP(READ)", "FILE(QGPL/LONGSRC)", "MBR(LONGGET)")["tables"][0]["rows"][0][1]
            call("L400SRC", "OP(WRITE)", "FILE(QGPL/LONGSRC)", "MBR(LONGGET)", f"CONTENT({quote(C_SOURCE)})", f"REVISION({revision})")
            call("CRTPGM", "PGM(QGPL/LONGGET)", "SRCFILE(QGPL/LONGSRC)", "SRCMBR(LONGGET)")
            for name, timeout in [("LONGLIMIT", 40), ("SHORTLIMIT", 1)]:
                call("L400CRTCLS", f"CLS(QGPL/{name})", f"TIMEOUT({timeout})", "CPUSEC(2)", "MEMMB(128)", "RUNPTY(99)")
                call("L400CRTJOBD", f"JOBD(QGPL/JD{name[0]})", f"CLS(QGPL/{name})", "JOBQ(QBATCH)", "CURLIB(QGPL)", "INLLIBL(QGPL QSYS)")
            queue_id = os.getxattr(root / "QSYS/QBATCH", "user.l400.id").decode()
            call("L400CHGBUD", "SCOPE(*JOBQ)", "OBJ(QSYS/QBATCH)", f"OBJID({queue_id})", "ASMB(256)", "CONFIRM(*YES)")
            long_job = submit("JDL", "LONG")
            session.close()
            session = Session(endpoint)
            started_message = receive()
            started = time.monotonic()
            active = job(long_job)
            pid = int(active["PID"])
            ticks = proc_start(pid)
            check("native long child starts after submitter disconnect with actual UID/nice", started_message.startswith(f"LONG START uid={os.getuid()} nice=19 pid={pid}") and ticks is not None)
            check("captured host45/class40 policy reserves declared128MiB", active["HOST_EXECUTION_SECONDS"] == "45" and active["EFFECTIVE_EXECUTION_SECONDS"] == "40" and active["RUNPTY"] == "99" and budget()["RESERVED_ASMB"] == "128" and budget()["KIND"] == "DECLARED_CLASS_AS_ONLY")
            captured = state()["jobs"][str(long_job)]["policy"]
            call("HLDJOB", f"JOB({long_job})")
            held = job(long_job)
            check("actual running hold retains same process and declared reservation", held["STATE"] == "RunningHeld" and proc_start(pid) == ticks and budget()["RESERVED_ASMB"] == "128")
            time.sleep(.25)
            call("RLSJOB", f"JOB({long_job})")
            check("release preserves captured class priority and elapsed budget", job(long_job)["STATE"] == "Running" and state()["jobs"][str(long_job)]["policy"] == captured)
            # Bounded waiting, no repeated command polling during the35s interval.
            while True:
                remaining = 31 - (time.monotonic() - started)
                if remaining <= 0:
                    break
                time.sleep(min(.2, remaining))
            after30 = time.monotonic() - started
            running = job(long_job)
            active_rows = call("WRKACTJOB")["tables"][0]
            active_numbers = {dict(zip(active_rows["columns"], values))["NUMBER"] for values in active_rows["rows"]}
            report["observations"]["after30_seconds"] = after30
            check("real >30s observation remains Running/CURRENT in active jobs", after30 >= 31 and running["STATE"] == "Running" and running["PROCESS_OBSERVATION"] == "CURRENT" and str(long_job) in active_numbers and proc_start(pid) == ticks)
            finished_message = receive()
            elapsed = time.monotonic() - started
            finished = terminal(long_job)
            report["observations"]["long_elapsed_seconds"] = elapsed
            report["observations"]["long_terminal"] = finished
            check("actual35s classified job completes once under captured40s deadline", elapsed >= 34 and finished_message.startswith(f"LONG END uid={os.getuid()} nice=19 pid={pid}") and finished["STATE"] == "Completed" and finished["RESULT"] == "Exit(0)")
            check("terminal child identity is no longer current and reservations release", proc_start(pid) != ticks and budget()["RESERVED_ASMB"] == "0" and os.getpriority(os.PRIO_PROCESS, child.pid) == parent_nice)

            short_job = submit("JDS", "SHORT")
            short_started = receive()
            short_pid = int(short_started.split("pid=")[1])
            short_ticks = proc_start(short_pid)
            deadline_started = time.monotonic()
            timed_out = terminal(short_job)
            deadline_elapsed = time.monotonic() - deadline_started
            short_log = call("DSPJOBLOG", f"JOB({short_job})")["message"]
            report["observations"]["short_terminal"] = timed_out
            check("existing explicit1s class deadline fails rather than adopting host45", timed_out["STATE"] == "Failed" and deadline_elapsed < 4 and "elapsed execution deadline exceeded" in short_log and "NATIVE_LONG_FINISH" not in short_log)
            check("expired native child is reaped without END effect or leaked reservation", short_ticks is not None and proc_start(short_pid) != short_ticks and row(call("DSPDTAQ", "DTAQ(QGPL/LONGQ)"))["COUNT"] == "0" and budget()["RESERVED_ASMB"] == "0")
            call("HLDJOBQ", "JOBQ(QBATCH)")
            pending = submit("JDL", "LONG")
            pending_state = state()["jobs"][str(pending)]
            report["observations"]["queued_capture"] = pending_state
            check("held queued admission pins host45/class40 without an active reservation", pending_state["host_execution_seconds"] == 45 and pending_state["policy"] == captured and pending_state["state"] == "Queued" and budget()["RESERVED_ASMB"] == "0")
            stop()
            start(30)
            check("restart under lower host does not rewrite queued captured policy", state()["jobs"][str(pending)]["host_execution_seconds"] == 45 and state()["jobs"][str(pending)]["policy"] == captured)
            call("RLSJOBQ", "JOBQ(QBATCH)")
            rejected = terminal(pending)
            report["observations"]["lower_ceiling_terminal"] = rejected
            check("lower current host rejects before native spawn with explicit LaunchError", rejected["STATE"] == "Failed" and "LaunchError" in rejected["RESULT"] and "current host ceiling" in rejected["RESULT"] and rejected["PID"] is None)
            check("pre-spawn failure produces no queue effect and releases declared reservation", row(call("DSPDTAQ", "DTAQ(QGPL/LONGQ)"))["COUNT"] == "0" and budget()["RESERVED_ASMB"] == "0")
            saved = state()
            stop()
            start(45)
            observed = state()
            check("second restart preserves all terminal outcomes without automatic replay", observed["next_number"] == saved["next_number"] and all(observed["jobs"][str(n)]["state"] == saved["jobs"][str(n)]["state"] for n in [long_job, short_job, pending]) and row(call("DSPDTAQ", "DTAQ(QGPL/LONGQ)"))["COUNT"] == "0")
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
