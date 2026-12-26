#!/usr/bin/env python3
"""Actual native execution priority with immutable CLS/JOBD/routing and private jobs."""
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
#include <sched.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/resource.h>
#include <unistd.h>
extern uint32_t l400_command_buffer(const unsigned char *,uint32_t);
int main(int argc,char **argv) {
 if(argc<2 || !getenv("L400_RUNTIME_FD") || getenv("L400_RUNTIME_SOCKET"))return 10;
 errno=0;int actual=getpriority(PRIO_PROCESS,0);if(errno)return 11;
 int expected=atoi(argv[1]);
 printf("RUNPTY-NATIVE uid=%lu nice=%d policy=%d\n",(unsigned long)getuid(),actual,sched_getscheduler(0));
 fflush(stdout);
 if(actual!=expected)return 12;
 if(argc>2 && !strcmp(argv[2],"NEST")) {
  char text[128];int length=snprintf(text,sizeof(text),"CALL PGM(QGPL/NICEGET) PARM(%d)",expected);
  if(length<0 || (size_t)length>=sizeof(text) || l400_command_buffer((const unsigned char *)text,(uint32_t)length))return 13;
 }
 return 0;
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
    report = {"result": "FAIL", "scope": "Native C getpriority, current UID and fair-policy private runtime; no negative nice/realtime, cgroups, aging, ARM64, ISO or operational acceptance", "checks": [], "responses": [], "jobs": [], "source": C_SOURCE, "source_sha256": hashlib.sha256(C_SOURCE.encode()).hexdigest()}
    child = session = None
    parent_nice = os.getpriority(os.PRIO_PROCESS, 0)

    def check(label, valid):
        report["checks"].append({"label": label, "status": "PASS" if valid else "FAIL"})
        if not valid:
            raise AssertionError(label)
        print("PASS", label, flush=True)

    try:
        with ExitStack() as cleanup:
            directory = Path(cleanup.enter_context(tempfile.TemporaryDirectory(prefix="l400-job-priority-")))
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

            def definition(name, cls):
                call("L400CRTJOBD", f"JOBD(QGPL/{name})", f"CLS(QGPL/{cls})", "JOBQ(QBATCH)", "CURLIB(QGPL)", "INLLIBL(QGPL QSYS)")

            def submit(jobd, expected, nested=False, routing=None):
                text = f"CMD(CALL PGM(QGPL/NICEGET) PARM({expected}{' NEST' if nested else ''}))"
                response = call("SBMJOB", text, f"JOBD(QGPL/{jobd})", *([f"RTGDTA({routing})"] if routing else []))
                return int(response["message"].split()[1])

            def identity(name):
                path = root / "QGPL" / name
                return os.getxattr(path, "user.l400.id").decode(), hashlib.sha256(path.read_bytes()).hexdigest()

            def review_revision(source, target, value):
                objid, digest = identity(source)
                call("L400REVCLS", f"FROMCLS(QGPL/{source})", f"CLS(QGPL/{target})", f"OBJID({objid})", f"DIGEST({digest})", "CONFIRM(*YES)", f"RUNPTY({value})")

            start()
            daemon_nice = os.getpriority(os.PRIO_PROCESS, child.pid)
            check("actual current UID and fair-policy daemon retained", session.info["uid"] == os.getuid() and daemon_nice == parent_nice)
            call("CRTSRCPF", "FILE(QGPL/PRIOSRC)")
            call("ADDPFM", "FILE(QGPL/PRIOSRC)", "MBR(NICEGET)", "SRCTYPE(C)")
            revision = call("L400SRC", "OP(READ)", "FILE(QGPL/PRIOSRC)", "MBR(NICEGET)", structured=True)["tables"][0]["rows"][0][1]
            call("L400SRC", "OP(WRITE)", "FILE(QGPL/PRIOSRC)", "MBR(NICEGET)", f"CONTENT({quote(C_SOURCE)})", f"REVISION({revision})")
            call("CRTPGM", "PGM(QGPL/NICEGET)", "SRCFILE(QGPL/PRIOSRC)", "SRCMBR(NICEGET)")
            classes = [("HIGH", 1, 0), ("MIDDLE", 50, 10), ("LOW", 99, 19), ("INHERIT", "*INHERIT", daemon_nice)]
            for name, priority, _ in classes:
                call("L400CRTCLS", f"CLS(QGPL/{name})", f"RUNPTY({priority})", "CPUSEC(2)", "MEMMB(256)", "TIMEOUT(10)")
                document = json.loads(call("L400DSPCLS", f"CLS(QGPL/{name})")["message"])
                check("class captures explicit RUNPTY or unchanged inheritance: " + name, document.get("run_priority") == (None if priority == "*INHERIT" else priority) and document["version"] == (1 if priority == "*INHERIT" else 4))
                definition("JD" + name, name)
            for name, _, expected in classes:
                number = submit("JD" + name, expected, nested=name == "LOW")
                job = terminal(number)
                log_response = call("DSPJOBLOG", f"JOB({number})")
                output = log_response["message"]
                marker = f"RUNPTY-NATIVE uid={os.getuid()} nice={expected} "
                nested_succeeded = True
                if name == "LOW":
                    table = log_response["tables"][0]
                    history = [dict(zip(table["columns"], row)) for row in table["rows"]]
                    nested_succeeded = any(row["DEPTH"] == "1" and row["COMMAND"] == "CALL" and row["CODE"] == "CPF0000" for row in history)
                # The C buffer API caches the nested result; its output is not printed again.
                check("native child enforces nice target and nested call: " + name, job["STATE"] == "Completed" and output.count(marker) == 1 and nested_succeeded)
                report["jobs"].append({"name": name, "number": number, "row": job, "log": output, "captured": state()["jobs"][str(number)]["policy"]})
                check("daemon nice unchanged after child: " + name, os.getpriority(os.PRIO_PROCESS, child.pid) == daemon_nice)

            call("HLDJOBQ", "JOBQ(QBATCH)")
            queued = submit("JDLOW", 19)
            old_identity = identity("LOW")
            review_revision("LOW", "REVISED", 50)
            definition("JDREVISED", "REVISED")
            pinned = state()["jobs"][str(queued)]["policy"]
            check("queued admission pins old class priority across explicit revision", pinned["run_priority"] == 99 and identity("LOW") == old_identity)
            call("RLSJOBQ", "JOBQ(QBATCH)")
            check("queued old generation still launches at19 after class revision", terminal(queued)["STATE"] == "Completed" and " nice=19 " in call("DSPJOBLOG", f"JOB({queued})")["message"])
            revised = submit("JDREVISED", 10)
            check("new explicit revision affects only new admission", terminal(revised)["STATE"] == "Completed" and state()["jobs"][str(revised)]["policy"]["run_priority"] == 50)
            call("HLDJOBQ", "JOBQ(QBATCH)")
            denied = submit("JDLOW", 19)
            class_path = root / "QGPL/LOW"
            original_bytes = class_path.read_bytes()
            try:
                forged = json.loads(original_bytes)
                forged["run_priority"] = 1
                class_path.write_text(json.dumps(forged))
                call("RLSJOBQ", "JOBQ(QBATCH)")
                denied_row = terminal(denied)
                denied_output = call("DSPJOBLOG", f"JOB({denied})")["message"]
                check("changed priority bytes fail pinned class review before native execution", denied_row["STATE"] == "Failed" and "RUNPTY-NATIVE" not in denied_output and "class identity/content changed" in denied_output.lower())
            finally:
                # Restore only this test-owned deliberately corrupted immutable payload.
                class_path.write_bytes(original_bytes)
            review_revision("REVISED", "CLEARED", "*INHERIT")
            definition("JDCLEAR", "CLEARED")
            clear = json.loads(call("L400DSPCLS", "CLS(QGPL/CLEARED)")["message"])
            check("reviewed clear preserves lineage and restores absent policy", clear["version"] == 2 and "run_priority" not in clear and clear["previous"]["spec"] == "QGPL/REVISED")

            subsystem_id = os.getxattr(root / "QSYS/QBATCHSBS", "user.l400.id").decode()
            for name, cls, comparison, sequence in [("LOWROUTE", "LOW", "LOW", 1), ("INHROUTE", "INHERIT", "INHERIT", 2)]:
                objid, digest = identity(cls)
                call("L400CRTRTG", f"RTG(QGPL/{name})", "SBS(QSYS/QBATCHSBS)", f"SBSID({subsystem_id})", f"SEQ({sequence})", f"CMPVAL({comparison})", f"CLS(QGPL/{cls})", f"CLSID({objid})", f"CLSDIGEST({digest})", "CONFIRM(*YES)")
                entry = json.loads((root / "QGPL" / name).read_text())
                check("routing payload version carries selected class runtime priority: " + name, entry["version"] == (2 if cls == "LOW" else 1))
            routed = submit("JDHIGH", 19, routing="LOW")
            check("routing winning class overrides base priority in actual child", terminal(routed)["STATE"] == "Completed" and state()["jobs"][str(routed)]["policy"]["run_priority"] == 99)
            inherited = submit("JDLOW", daemon_nice, routing="INHERIT")
            check("routing inherited priority overrides explicit base without fallback", terminal(inherited)["STATE"] == "Completed" and "run_priority" not in state()["jobs"][str(inherited)]["policy"])

            for value in ["0", "100", "bad"]:
                failed = call("L400CRTCLS", "CLS(QGPL/BAD)", f"RUNPTY({value})", success=False)
                check("invalid RUNPTY leaves no class and preserves existing CPF envelope: " + value, failed["code"] == "CPF9898" and not (root / "QGPL/BAD").exists())
            check("scheduler snapshot explicitly versions runtime priority", state()["version"] >= 13)
            stop()
            # Only this new disposable daemon is deprioritized; parent/host are untouched.
            start(5)
            lowered = os.getpriority(os.PRIO_PROCESS, child.pid)
            check("separate daemon fixture alone inherits lower priority", lowered == parent_nice + 5 and os.getpriority(os.PRIO_PROCESS, 0) == parent_nice)
            blocked = submit("JDHIGH", 0)
            row = terminal(blocked)
            output = call("DSPJOBLOG", f"JOB({blocked})")["message"]
            check("explicit target cannot raise inherited priority and program never starts", row["STATE"] == "Failed" and "RUNPTY would raise inherited kernel priority" in output and "RUNPTY-NATIVE" not in output)
            clear_job = submit("JDCLEAR", lowered)
            check("cleared inheritance preserves actual nice5 after runtime restart", terminal(clear_job)["STATE"] == "Completed" and f" nice={lowered} " in call("DSPJOBLOG", f"JOB({clear_job})")["message"])
            check("child failures/clear never alter daemon or parent nice", os.getpriority(os.PRIO_PROCESS, child.pid) == lowered and os.getpriority(os.PRIO_PROCESS, 0) == parent_nice)
            stop()
            report["runtime_log"] = log.read_text(errors="replace")
            report["parent_nice_preserved"] = os.getpriority(os.PRIO_PROCESS, 0) == parent_nice
        report["result"] = "PASS"
    except Exception as error:
        report["error"] = repr(error)
        raise
    finally:
        args.evidence.parent.mkdir(parents=True, exist_ok=True)
        args.evidence.write_text(json.dumps(report, indent=2) + "\n")


if __name__ == "__main__":
    main()
