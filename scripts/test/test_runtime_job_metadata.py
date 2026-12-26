#!/usr/bin/env python3
"""Real private job controls generated from runtime metadata, including JOBD inheritance."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
import time
from command_schema import command_schema
from local_runtime_fixture import PrivateRuntime


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--bin-dir", type=Path, required=True)
    parser.add_argument("--evidence", type=Path, required=True)
    args = parser.parse_args()
    if args.evidence.exists():
        parser.error("Preserve existing evidence")
    binaries = args.bin_dir.resolve()
    report = {"result": "FAIL", "scope": "Existing scheduler controls and new runtime metadata through private same-UID service/CLI/CL, actual C jobs and custom queue/JOBD inheritance. No native positive interrupted recovery, foreign UID, host cgroups, PG, ISO or full acceptance", "checks": [], "commands": [], "binaries_sha256": {name: hashlib.sha256((binaries / name).read_bytes()).hexdigest() for name in ["l400-runtime", "l400cmd", "clc", "c400c", "libl400.a"]}}
    runtime = None

    def check(label, passed):
        report["checks"].append({"label": label, "status": "PASS" if passed else "FAIL"})
        if not passed:
            raise AssertionError(label)
        print("PASS", label, flush=True)

    try:
        with PrivateRuntime(binaries) as runtime:
            call = runtime.call
            prompt = runtime.prompted
            expected = {"WRKACTJOB": ["SBS", "USER", "JOB", "SEQ", "OBJID", "TYPE"], "WRKUSRJOB": ["USER"], "WRKJOB": ["JOB", "TYPE", "SESSION"], "HLDJOB": ["JOB"], "RLSJOB": ["JOB"], "ENDJOB": ["JOB", "OPTION"], "WRKJOBQ": ["JOBQ"], "HLDJOBQ": ["JOBQ", "OBJID"], "RLSJOBQ": ["JOBQ", "OBJID"], "CHGJOBQ": ["JOBQ", "MAXACT", "OBJID"], "STRSBS": ["SBS"], "ENDSBS": ["SBS"], "CHGSBSD": ["SBS", "MAXACT"], "RCVJOB": ["JOB", "CONFIRM"], "DSPJOBLOG": ["JOB", "FROM", "MAXENT", "TYPE", "SESSION"]}
            for command, keys in expected.items():
                rows = runtime.metadata(command)
                check(command + " prompt matches actual durable parser fields and current catalog", [row["PARAMETER"] for row in rows] == keys and os.getxattr(runtime.root / "QSYS" / command, "user.l400.cmd.schema") == command_schema())
                if "OBJID" in keys and "JOBQ" in keys:
                    check(command + " defaults to QBATCH and keeps the reviewed ID optional",
                          rows[0]["DEFAULT"] == "QBATCH" and rows[-1]["REQUIRED"] == "false"
                          and rows[-1]["DEFAULT"] == "" and rows[-1]["TYPE"] == "CHAR")
            from runtime_interactive_jobs import exercise
            ended = exercise(runtime, check)
            active = prompt("WRKACTJOB")
            check("active job prompt supplies supported filters and no process id",
                  active == ["SBS(*ALL)", "USER(*ALL)", "JOB(*ALL)", "SEQ(*JOBNBR)"]
                  and call("WRKACTJOB", *active)["tables"][0]["rows"] == [])
            selected = call("WRKSBS")["tables"][0]
            row = next(r for r in selected["rows"] if r[0] == "QSYS/QBATCHSBS")
            current = prompt("WRKACTJOB", SBS=row[0], USER="*CURRENT", SEQ="*CPU", OBJID=f"'{row[1]}'")
            check("active list keeps the reviewed subsystem identity",
                  call("WRKACTJOB", *current)["tables"][0]["rows"] == [])
            for invalid in [("SBS(QBATCHSBS)", "OBJID(stale)"), ("OBJID(only)",), ("SBS(QTEMP/TMP)",),
                         ("SEQ(*UNKNOWN)",), ("JOB(12/USER)",), ("SBS(A)", "SBS(B)")]:
                check("reject invalid active job selection " + str(invalid),
                      call("WRKACTJOB", *invalid, success=False)["code"] != "CPF0000")
            call("CHGJOBQ", *prompt("CHGJOBQ", MAXACT=1))
            call("HLDJOBQ", *prompt("HLDJOBQ"))
            check("queue prompts use QBATCH default and apply bounded configured dispatch", runtime.state()["queues"]["QBATCH"]["held"] and runtime.state()["queues"]["QBATCH"]["max_active"] == 1 and "QBATCH" in call("WRKJOBQ", *prompt("WRKJOBQ"))["message"])
            before = runtime.state()
            mismatch = call("RLSJOBQ", *prompt("RLSJOBQ", OBJID="'wrong-id'"), success=False)
            check("reviewed queue identity mismatch cannot release QBATCH",
                  mismatch["code"] != "CPF0000" and runtime.state() == before)
            check("invalid zero queue maximum fails without persisted changes", call("CHGJOBQ", *prompt("CHGJOBQ", MAXACT=0), success=False)["code"] != "CPF0000" and runtime.state() == before)
            call("ENDSBS", *prompt("ENDSBS", SBS="QBATCHSBS"))
            call("CHGSBSD", *prompt("CHGSBSD", SBS="QBATCHSBS", MAXACT=2))
            check("subsystem prompts change only durable application dispatch settings", not runtime.state()["subsystems"]["QBATCHSBS"]["active"] and runtime.state()["subsystems"]["QBATCHSBS"]["max_active"] == 2)
            call("STRSBS", *prompt("STRSBS", SBS="QBATCHSBS"))
            runtime.compile_member("QUICK", '#include <stdio.h>\n#include <unistd.h>\nint main(void){printf("METADATA_NATIVE_UID=%lu\\n",(unsigned long)getuid());return 0;}\n', "C")
            number = call("SBMJOB", "CMD(CALL PGM(QGPL/QUICK))", "JOB(METACTL)")["message"].split()[1]
            check("job detail prompt treats JOB as durable number while held in queue", prompt("WRKJOB", JOB=number) == [f"JOB({number})"] and call("WRKJOB", *prompt("WRKJOB", JOB=number))["tables"][0]["rows"][0][0] == number)
            call("HLDJOB", *prompt("HLDJOB", JOB=number))
            check("hold prompt controls the queued job without PID conversion", runtime.state()["jobs"][number]["state"] == "Held")
            call("RLSJOB", *prompt("RLSJOB", JOB=number))
            check("release prompt preserves queue hold and returns only job state to Queued", runtime.state()["jobs"][number]["state"] == "Queued" and runtime.state()["queues"]["QBATCH"]["held"])
            before = runtime.state()
            check("reconcile prompt defaults to explicit NO and cannot acknowledge an ordinary queued attempt", prompt("RCVJOB", JOB=number) == [f"JOB({number})", "CONFIRM(*NO)"] and call("RCVJOB", *prompt("RCVJOB", JOB=number), success=False)["code"] != "CPF0000" and runtime.state() == before)
            check("confirmation YES cannot reconcile a non-interrupted queued attempt", call("RCVJOB", *prompt("RCVJOB", JOB=number, CONFIRM="*YES"), success=False)["code"] != "CPF0000" and runtime.state() == before)
            call("ENDJOB", *prompt("ENDJOB", JOB=number))
            check("end prompt emits only JOB and OPTION and cancels a pending attempt", prompt("ENDJOB", JOB=number) == [f"JOB({number})", "OPTION(*CNTRLD)"] and runtime.state()["jobs"][number]["state"] == "Cancelled")
            check("durable job log is queryable through generated metadata", call("DSPJOBLOG", *prompt("DSPJOBLOG", JOB=number))["code"] == "CPF0000")
            call("L400CRTJOBQ", "JOBQ(QSYS/INHERITQ)")
            queue_id = os.getxattr(runtime.root / "QSYS/INHERITQ", "user.l400.id").decode()
            subsystem_id = os.getxattr(runtime.root / "QSYS/QBATCHSBS", "user.l400.id").decode()
            call("L400ADDJOBQE", "JOBQ(QSYS/INHERITQ)", f"OBJID({queue_id})", "SBS(QSYS/QBATCHSBS)", f"SBSID({subsystem_id})", "MAXACT(1)")
            call("L400CRTCLS", "CLS(QGPL/CTXCLS)")
            call("L400CRTJOBD", "JOBD(QGPL/CTXDEF)", "CLS(QGPL/CTXCLS)", "JOBQ(INHERITQ)", "JOBPTY(7)", "CURLIB(QGPL)", "INLLIBL(QSYS QGPL)")
            submit = prompt("SBMJOB", CMD="CALL PGM(QGPL/QUICK)", JOBD="QGPL/CTXDEF", JOB="INHERITED")
            inherited = call("SBMJOB", *submit)["message"].split()[1]
            captured = runtime.state()["jobs"][inherited]
            check("generated submit prompt omits explicit queue and priority when JOBD is supplied", not any(argument.startswith(("JOBQ(", "JOBPTY(")) for argument in submit))
            check("actual submitted job inherits custom queue and priority7 instead of QBATCH/50", captured["queue"] == "INHERITQ" and captured["priority"] == 7 and captured["state"] == "Queued")
            call("RLSJOBQ", *prompt("RLSJOBQ", JOBQ="INHERITQ"))
            deadline = time.monotonic() + 8
            while runtime.state()["jobs"][inherited]["state"] != "Completed":
                if time.monotonic() > deadline:
                    raise TimeoutError("Inherited native C job did not complete")
                time.sleep(.05)
            check("inherited native C program actually executes under authenticated own UID", f"METADATA_NATIVE_UID={os.getuid()}" in call("DSPJOBLOG", *prompt("DSPJOBLOG", JOB=inherited))["message"] and runtime.state()["jobs"][inherited]["result"] == {"Exit": 0})
            cli_env = dict(runtime.env, L400_RUNTIME_SOCKET=str(runtime.endpoint), L400_ROOT=str(runtime.root))
            done = subprocess.run([str(binaries / "l400cmd"), "DSPJOBLOG", f"JOB({inherited})"], env=cli_env, capture_output=True, text=True, timeout=5)
            report["cli"] = {"exit": done.returncode, "stdout": done.stdout, "stderr": done.stderr}
            check("new service-only CLI alias path reads actual durable job log", done.returncode == 0 and "METADATA_NATIVE_UID=" in done.stdout)
            for command in ["HLDJOBQ", "RLSJOBQ", "CHGJOBQ", "STRSBS", "ENDSBS", "CHGSBSD", "RCVJOB", "DSPJOBLOG"]:
                done = subprocess.run([str(binaries / "l400cmd"), command], env=runtime.env, capture_output=True, text=True, timeout=5)
                check(command + " without runtime has no legacy or host fallback", done.returncode == 1 and "requires L400_RUNTIME_SOCKET" in done.stderr)
            runtime.compile_member("CTXHELP", "PGM\nDSPCMD CMD(ENDJOB)\nWRKJOBQ JOBQ(INHERITQ)\nENDPGM\n")
            check("CL uses projected runtime help and registered queue command", "durable job number" in call("CALL", "PGM(QGPL/CTXHELP)")["message"])
            before = runtime.state()
            for command, arguments in [("ENDJOB", ["PID(1)"]), ("ENDJOB", [f"JOB({inherited})", "CONFIRM(*YES)"]), ("WRKACTJOB", ["STATUS(*ALL)"]), ("WRKJOB", ["JOB(NOTNUMBER)"])]:
                check("legacy-only or invalid fields are rejected without effects: " + command + " " + " ".join(arguments), call(command, *arguments, success=False)["code"] != "CPF0000" and runtime.state() == before)
            runtime.stop()
            runtime.start()
            check("restart never adopts old interactive histories as live jobs",
                  len(call("WRKACTJOB", "TYPE(*INTERACT)")["tables"][0]["rows"]) == 1 and
                  not call("WRKJOB", *ended, success=False).get("tables"))
            check("restart preserves queue choice priority terminal outcome and next number", runtime.state()["next_number"] == before["next_number"] and runtime.state()["jobs"][inherited] == before["jobs"][inherited])
            report["not_executed"] = [{"test": "Native positive RCVJOB of interrupted attempt", "status": "NOT_EXECUTED", "reason": "This metadata fixture tests explicit refusal for queued attempts; no synthetic kernel/process recovery claim"}]
        report["result"] = "PASS"
    except Exception as error:
        report["error"] = repr(error)
    finally:
        if runtime:
            report["commands"] = runtime.calls
            report["runtime_log"] = runtime.runtime_log
        args.evidence.parent.mkdir(parents=True, exist_ok=True)
        args.evidence.write_text(json.dumps(report, indent=2) + "\n")
    if report["result"] != "PASS":
        raise SystemExit(report.get("error", "FAIL"))


if __name__ == "__main__":
    main()
