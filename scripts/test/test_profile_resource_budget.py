#!/usr/bin/env python3
"""Actual-UID profile AS and active-attempt reservations across queues/subsystems; private fixtures only."""
import argparse
from contextlib import ExitStack
import hashlib
import json
import os
from pathlib import Path
import shutil
import time
import uuid
from command_schema import command_schema
from local_runtime_fixture import PrivateRuntime

C_SOURCE = r'''#include "@HEADER@"
#include <signal.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>
#include <unistd.h>
static volatile sig_atomic_t resumed;
static void on_continue(int sig) { (void)sig; resumed=1; }
static int call(const char *s) {
 uint32_t code=l400_command_buffer((const unsigned char*)s,(uint32_t)strlen(s));
 if(code) { unsigned char detail[1024]; uint32_t length=0; uint32_t status=l400_result_message(detail,sizeof(detail),&length);
  int shown=(status==0 && length<=sizeof(detail))?(int)length:0;
  fprintf(stderr,"NATIVE_RPC code=%u detail=%.*s request=%s\n",(unsigned)code,shown,(const char*)detail,s);fflush(stderr); }
 return (int)code;
}
int main(int argc,char **argv) {
 if(argc!=2 || strlen(argv[1])>16)return 10;
 char text[256];
 int n=snprintf(text,sizeof(text),"SNDDTAQ DTAQ(QGPL/PROFEVENT) MSG('%s:START')",argv[1]);
 if(n<0 || (size_t)n>=sizeof(text) || call(text))return 11;
 if(!strcmp(argv[1],"FIRST") || !strcmp(argv[1],"COUNTONE")) {
  if(call("RCVDTAQ DTAQ(QGPL/PROFHOLD) RCVFMT(*HEX) MAXLEN(1) WAIT(10)"))return 14;
  if(signal(SIGCONT,on_continue)==SIG_ERR)return 15;
  n=snprintf(text,sizeof(text),"SNDDTAQ DTAQ(QGPL/PROFEVENT) MSG('%s:NATIVE')",argv[1]);
  if(n<0 || (size_t)n>=sizeof(text) || call(text))return 16;
  /* RLSJOB must wake the real process before its next service command. */
  for(int i=0;i<500 && !resumed;i++)usleep(10000);
  if(!resumed)return 17;
 }
 if(call("RCVDTAQ DTAQ(QGPL/PROFREL) RCVFMT(*HEX) MAXLEN(1) WAIT(10)"))return 12;
 n=snprintf(text,sizeof(text),"SNDDTAQ DTAQ(QGPL/PROFEVENT) MSG('%s:END')",argv[1]);
 if(n<0 || (size_t)n>=sizeof(text) || call(text))return 13;
 printf("PROFILE_NATIVE uid=%lu token=%s\n",(unsigned long)getuid(),argv[1]);return 0;
}
'''

def row(response, index=0):
    table = response["tables"][index]
    return dict(zip(table["columns"], table["rows"][0]))

def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--bin-dir", type=Path, required=True)
    parser.add_argument("--evidence", type=Path, required=True)
    parser.add_argument("--active-catalog-contention", action="store_true", help="Also mutate catalog while a native C wait and a queued peer are active")
    args = parser.parse_args()
    if args.evidence.exists():
        parser.error("Preserve existing evidence")
    source = C_SOURCE.replace("@HEADER@", str(Path(__file__).resolve().parents[2] / "libl400/include/l400_runtime.h"))
    report = {"result": "FAIL", "scope": "Actual existing NSS UID, private authenticated runtime and actual finite C jobs, profile declared-class-AS and active-attempt reservations across queues and subsystems; synthetic cold Starting-intent injection with no process/side effect, not physical crash. No new OS account, credentials, foreign UID execution, host settings/cgroups, PG/Oracle, installed ISO/full or physical reboot.", "checks": [], "source_sha256": hashlib.sha256(source.encode()).hexdigest()}
    runtime = None
    def check(label, valid):
        report["checks"].append({"label": label, "status": "PASS" if valid else "FAIL"})
        if not valid:
            raise AssertionError(label)
        print("PASS", label, flush=True)
    try:
        with PrivateRuntime(args.bin_dir) as runtime, ExitStack() as capture:
            def retain_private_evidence():
                if runtime.root.exists():
                    report["final_or_failed_state"] = runtime.state()
                    report["private_job_logs"] = {p.name: p.read_text(errors="replace")[-32768:] for p in (runtime.root / ".scheduler/logs").glob("*.log")}
            capture.callback(retain_private_evidence)
            call = runtime.call
            uid = runtime.session.info["uid"]
            profile = runtime.session.info["profile"]
            check("authenticated actual existing UID and NSS profile", uid == os.getuid() and profile == __import__("pwd").getpwuid(uid).pw_name.upper())
            runtime.stop()
            carrier = runtime.root / "QSYS" / profile
            assert not carrier.exists()
            shutil.copy2(runtime.root / "QSYS/QUSER", carrier)
            carrier.chmod(0o600)
            ident = uuid.uuid4().hex
            os.setxattr(carrier, "user.l400.id", ident.encode())
            # A private catalog fixture for the already-existing actual account.
            # No NSS/OS account, authentication secret or persistent access is created.
            runtime.start()
            target = ["SCOPE(*USRPRF)", f"OBJ(QSYS/{profile})", f"OBJID({ident})"]
            def budget():
                return row(call("L400DSPBUD", *target))
            def change(value, active=None, **options):
                args = [] if active is None else [f"MAXACTIVE({active})"]
                return call("L400CHGBUD", *target, f"UID({uid})", f"ASMB({value})", "CONFIRM(*YES)", *args, **options)
            def active_budget():
                return row(call("L400DSPBUD", *target), 1)
            def wait_for(predicate, label, seconds=8):
                deadline = time.monotonic() + seconds
                while time.monotonic() < deadline:
                    value = predicate()
                    if value:
                        return value
                    time.sleep(.02)
                raise TimeoutError(label)
            def job(number):
                return runtime.state()["jobs"][str(number)]
            def event():
                return call("RCVDTAQ", "DTAQ(QGPL/PROFEVENT)", "WAIT(5)")["message"]
            def release():
                call("SNDDTAQ", "DTAQ(QGPL/PROFREL)", "DATAHEX(01)")
            def hold_native(number, token):
                # A stopped process cannot pause an RPC already running on the service.
                denied = call("HLDJOB", f"JOB({number})", success=False)
                check(f"{token} refuses a false hold during RCVDTAQ",
                      denied["code"] == "CPF0001" and "Service work active" in denied["message"]
                      and job(number)["state"] == "Running")
                call("SNDDTAQ", "DTAQ(QGPL/PROFHOLD)", "DATAHEX(01)")
                check(f"{token} reached the native suspension barrier", f"{token}:NATIVE" in event())
                # The event is visible just before the worker's SNDDTAQ RPC returns.
                def try_hold():
                    try:
                        call("HLDJOB", f"JOB({number})")
                    except AssertionError as error:
                        if "Service work active" in str(error):
                            return False
                        raise
                    return True
                wait_for(try_hold, f"{token} native hold", seconds=3)
            params = {p["PARAMETER"]: p for p in runtime.metadata("L400CHGBUD")}
            check("command metadata explicitly exposes profile scope and optional reviewed UID", os.getxattr(runtime.root / "QSYS/L400CHGBUD", "user.l400.cmd.schema") == command_schema() and "*USRPRF" in params["SCOPE"]["VALUES"] and params["UID"]["REQUIRED"] == "false" and params["MAXACTIVE"]["DEFAULT"] == "*KEEP")
            viewed = call("L400DSPBUD", *target)
            check("read-only review returns observed UID before explicit configuration", row(viewed, 1)["UID"] == str(uid) and row(viewed)["ASMB"] is None)
            state_path = runtime.root / ".scheduler/state.json"
            before = state_path.read_bytes()
            call("L400CHGBUD", *target, "ASMB(128)", "CONFIRM(*YES)", success=False)
            call("L400CHGBUD", *target, f"UID({uid+1})", "ASMB(128)", "CONFIRM(*YES)", success=False)
            call("L400CHGBUD", *target, f"UID({uid})", "ASMB(128)", "CONFIRM(*NO)", success=False)
            check("missing UID, wrong reviewed UID and absent confirmation do not mutate", state_path.read_bytes() == before)
            cl_source = f"PGM\nL400CHGBUD SCOPE(*USRPRF) OBJ(QSYS/{profile}) OBJID('{ident}') UID({uid}) ASMB(128) CONFIRM(*YES)\nENDPGM\n"
            report["CL_source"] = cl_source
            runtime.compile_member("PROFCTL", cl_source)
            call("CALL", "PGM(QGPL/PROFCTL)")
            check("compiled CL uses same authenticated explicit profile UID control", budget()["ASMB"] == "128")
            saved = runtime.state()["resources"]["profiles"][profile]
            check("schema16 persists exact profile catalog ID and observed UID", runtime.state()["version"] == 16 and saved == {"uid": uid, "object_id": ident, "limit": {"declared_as_mb": 128}})
            idle_snapshot = state_path.read_bytes()
            call("CRTSRCPF", "FILE(QGPL/IDLESRC)")
            for index in range(12):
                call("ADDPFM", "FILE(QGPL/IDLESRC)", f"MBR(I{index:02})", "SRCTYPE(C)")
            check("idle batch polling permits catalog source mutations without scheduler writes", state_path.read_bytes() == idle_snapshot)
            before = state_path.read_bytes()
            call("SBMJOB", "CMD(WRKSYSSTS)", "JOB(NOCLASS)", success=False)
            check("new unclassified job cannot bypass profile cap or consume sequence", state_path.read_bytes() == before)
            if args.active_catalog_contention:
                call("CRTSRCPF", "FILE(QGPL/CONTSRC)")
                for index in range(64):
                    call("ADDPFM", "FILE(QGPL/CONTSRC)", f"MBR(M{index:02})", "SRCTYPE(C)")
            call("CRTDTAQ", "DTAQ(QGPL/PROFEVENT)")
            call("CRTDTAQ", "DTAQ(QGPL/PROFHOLD)")
            call("CRTDTAQ", "DTAQ(QGPL/PROFREL)")
            runtime.compile_member("PROFCAP", source, "C")
            call("L400CRTCLS", "CLS(QGPL/PROFCLS)", "MEMMB(128)", "CPUSEC(3)", "TIMEOUT(15)")
            call("L400CRTJOBD", "JOBD(QGPL/PROFJOB)", "CLS(QGPL/PROFCLS)", "JOBQ(QBATCH)", "CURLIB(QGPL)", "INLLIBL(QGPL QSYS)")
            call("L400CRTCLS", "CLS(QGPL/BIGPROF)", "MEMMB(256)", "CPUSEC(3)", "TIMEOUT(15)")
            call("L400CRTJOBD", "JOBD(QGPL/BIGJOB)", "CLS(QGPL/BIGPROF)", "JOBQ(QBATCH)", "CURLIB(QGPL)", "INLLIBL(QGPL QSYS)")
            before = state_path.read_bytes()
            call("SBMJOB", "CMD(CALL PGM(QGPL/PROFCAP) PARM(OVERSIZE))", "JOBD(QGPL/BIGJOB)", success=False)
            check("oversize captured class is rejected before admission or native effect", state_path.read_bytes() == before and row(call("DSPDTAQ", "DTAQ(QGPL/PROFEVENT)"))["COUNT"] == "0")
            call("L400CRTSBSD", "SBS(QSYS/PROFSBS)")
            sid = os.getxattr(runtime.root / "QSYS/PROFSBS", "user.l400.id").decode()
            call("L400CRTJOBQ", "JOBQ(QSYS/PROFQ)")
            qid = os.getxattr(runtime.root / "QSYS/PROFQ", "user.l400.id").decode()
            call("L400ADDSBSD", "SBS(QSYS/PROFSBS)", f"OBJID({sid})", "MAXACT(2)")
            call("L400ADDJOBQE", "JOBQ(QSYS/PROFQ)", f"OBJID({qid})", "SBS(QSYS/PROFSBS)", f"SBSID({sid})", "MAXACT(2)")
            call("STRSBS", "SBS(PROFSBS)")
            call("RLSJOBQ", "JOBQ(PROFQ)")
            configured = runtime.state()
            check("both distinct subsystems and queues are enabled before quota test", not configured["queues"]["QBATCH"]["held"] and not configured["queues"]["PROFQ"]["held"] and configured["subsystems"][configured["queues"]["QBATCH"]["subsystem"]]["active"] and configured["subsystems"]["PROFSBS"]["active"] and configured["queues"]["QBATCH"]["subsystem"] != "PROFSBS")
            def submit(token, queue="QBATCH"):
                return int(call("SBMJOB", f"CMD(CALL PGM(QGPL/PROFCAP) PARM({token}))", "JOBD(QGPL/PROFJOB)", f"JOBQ({queue})", f"JOB({token})")["message"].split()[1])
            a = submit("FIRST")
            check("first real C worker starts and reserves declared128MiB", "FIRST:START" in event() and budget()["RESERVED_ASMB"] == "128")
            b = submit("SECOND", "PROFQ")
            time.sleep(.15)
            check("same profile second queue and subsystem cannot exceed aggregate cap", job(b)["state"] == "Queued" and budget()["RESERVED_ASMB"] == "128" and row(call("DSPDTAQ", "DTAQ(QGPL/PROFEVENT)"))["COUNT"] == "0")
            before = state_path.read_bytes()
            change(64, success=False)
            check("budget cannot shrink below active reservation", state_path.read_bytes() == before)
            hold_native(a, "FIRST")
            wait_for(lambda: job(a)["state"] == "RunningHeld", "real worker hold")
            check("held real worker retains profile reservation and pending peer", budget()["RESERVED_ASMB"] == "128" and job(b)["state"] == "Queued")
            call("RLSJOB", f"JOB({a})")
            release()
            check("first explicit release finishes native worker", "FIRST:END" in event())
            wait_for(lambda: job(a)["state"] == "Completed", "first native completion")
            check("terminal release admits second queue only after capacity frees", "SECOND:START" in event() and budget()["RESERVED_ASMB"] == "128")
            release()
            check("second explicit release finishes its single native effect", "SECOND:END" in event())
            wait_for(lambda: job(b)["state"] == "Completed", "second native completion")
            wait_for(lambda: budget()["RESERVED_ASMB"] == "0", "profile reservation release")
            check("both actual native job logs bind current UID and distinct tokens", all(f"PROFILE_NATIVE uid={uid} token={token}" in (runtime.root / f".scheduler/logs/{number}.log").read_text() for number, token in [(a, "FIRST"), (b, "SECOND")]))
            count_cl = f"PGM\nL400CHGBUD SCOPE(*USRPRF) OBJ(QSYS/{profile}) OBJID('{ident}') UID({uid}) ASMB(512) MAXACTIVE(1) CONFIRM(*YES)\nENDPGM\n"
            runtime.compile_member("PROFACT", count_cl)
            call("CALL", "PGM(QGPL/PROFACT)")
            check("compiled CL sets explicit count ceiling independently of larger AS budget", budget()["ASMB"] == "512" and active_budget()["MAXACTIVE"] == "1" and active_budget()["RESERVED_JOBS"] == "0")
            before = state_path.read_bytes()
            for invalid in [0, 1025, "bad"]:
                change(512, invalid, success=False)
            qbatchid = os.getxattr(runtime.root / "QSYS/QBATCH", "user.l400.id").decode()
            call("L400CHGBUD", "SCOPE(*JOBQ)", "OBJ(QSYS/QBATCH)", f"OBJID({qbatchid})", "ASMB(512)", "MAXACTIVE(1)", "CONFIRM(*YES)", success=False)
            check("invalid counts and wrong scope preserve durable state", state_path.read_bytes() == before)
            prompted_queue = runtime.prompted("L400CHGBUD", SCOPE="*JOBQ", OBJ="QSYS/QBATCH", OBJID=qbatchid, ASMB="512", CONFIRM="*YES")
            call("L400CHGBUD", *prompted_queue)
            call("L400CHGBUD", "SCOPE(*JOBQ)", "OBJ(QSYS/QBATCH)", f"OBJID({qbatchid})", "ASMB(*NONE)", "CONFIRM(*YES)")
            check("metadata-prompted legacy JOBQ accepts default KEEP without profile policy", active_budget()["MAXACTIVE"] == "1" and row(call("L400DSPBUD", "SCOPE(*JOBQ)", "OBJ(QSYS/QBATCH)", f"OBJID({qbatchid})"))["ASMB"] is None)
            first_count = submit("COUNTONE")
            check("first count-limited native worker reserves one slot", "COUNTONE:START" in event() and active_budget()["RESERVED_JOBS"] == "1")
            second_count = submit("COUNTTWO", "PROFQ")
            time.sleep(.15)
            check("count ceiling blocks another queue with enough declared AS for both", job(second_count)["state"] == "Queued" and budget()["ASMB"] == "512" and budget()["RESERVED_ASMB"] == "128" and active_budget()["MAXACTIVE"] == "1" and row(call("DSPDTAQ", "DTAQ(QGPL/PROFEVENT)"))["COUNT"] == "0")
            if args.active_catalog_contention:
                source_id = os.getxattr(runtime.root / "QGPL/CONTSRC", "user.l400.id").decode()
                call("CPYOBJ", "OBJ(QGPL/CONTSRC)", "OBJTYPE(*FILE)", "TOOBJ(QGPL/CONTCPY)", f"OBJID({source_id})")
                table = call("WRKMBRPDM", "FILE(QGPL/CONTCPY)")["tables"][0]
                for index in range(12):
                    call("ADDPFM", "FILE(QGPL/IDLESRC)", f"MBR(A{index:02})", "SRCTYPE(C)")
                check("active C wait survives complete64member project copy and catalog writes while peer stays blocked", len(table["rows"]) == 64 and job(first_count)["state"] == "Running" and job(second_count)["state"] == "Queued" and active_budget()["RESERVED_JOBS"] == "1" and budget()["RESERVED_ASMB"] == "128")
            change(512)
            hold_native(first_count, "COUNTONE")
            wait_for(lambda: job(first_count)["state"] == "RunningHeld", "count worker hold")
            check("omitted count control preserves ceiling and RunningHeld reserves one slot", active_budget()["MAXACTIVE"] == "1" and active_budget()["RESERVED_JOBS"] == "1" and job(second_count)["state"] == "Queued")
            call("RLSJOB", f"JOB({first_count})")
            change(512, "*NONE")
            check("explicit count clear admits pending peer while AS reservation remains", "COUNTTWO:START" in event() and active_budget()["MAXACTIVE"] is None and active_budget()["RESERVED_JOBS"] == "2" and budget()["RESERVED_ASMB"] == "256")
            before = state_path.read_bytes()
            change(512, 1, success=False)
            change("*NONE", "*NONE", success=False)
            check("count reduction below active attempts and ambiguous whole clear fail atomically", state_path.read_bytes() == before)
            release()
            release()
            endings = [event(), event()]
            wait_for(lambda: all(job(n)["state"] == "Completed" for n in [first_count, second_count]), "both count native completions")
            check("both native count attempts finish once and release slots", all(any(token + ":END" in value for value in endings) for token in ["COUNTONE", "COUNTTWO"]) and active_budget()["RESERVED_JOBS"] == "0")
            call("CALL", "PGM(QGPL/PROFACT)")
            call("HLDJOBQ", "JOBQ(QBATCH)")
            c = submit("BOUNDARY")
            runtime.stop()
            snapshot = runtime.state()
            assert snapshot["jobs"][str(c)]["state"] == "Queued"
            snapshot["jobs"][str(c)]["state"] = "Starting"
            # Synthetic cold claim-before-spawn boundary, not a killed host or
            # power-loss claim. There was never a process or an effect for c.
            state_path.write_text(json.dumps(snapshot))
            runtime.start()
            check("cold Starting keeps one uncertain slot with spare AS capacity", job(c)["state"] == "Interrupted" and budget()["ASMB"] == "512" and budget()["RESERVED_ASMB"] == "128" and active_budget()["RESERVED_JOBS"] == "1" and active_budget()["MAXACTIVE"] == "1" and job(c)["process"] is None)
            call("RLSJOBQ", "JOBQ(QBATCH)")
            d = submit("RECOVERED", "PROFQ")
            time.sleep(.15)
            check("restart does not replay uncertain attempt or dispatch around its reservation", job(d)["state"] == "Queued" and row(call("DSPDTAQ", "DTAQ(QGPL/PROFEVENT)"))["COUNT"] == "0")
            for index in range(12):
                call("ADDPFM", "FILE(QGPL/IDLESRC)", f"MBR(B{index:02})", "SRCTYPE(C)")
            check("uncertain full profile poll permits catalog writes without process or claim", job(c)["state"] == "Interrupted" and job(c)["process"] is None and job(d)["state"] == "Queued" and active_budget()["RESERVED_JOBS"] == "1" and budget()["RESERVED_ASMB"] == "128")
            call("RCVJOB", f"JOB({c})", "CONFIRM(*YES)")
            check("explicit reviewed acknowledgement releases capacity for one pending job", "RECOVERED:START" in event() and budget()["RESERVED_ASMB"] == "128")
            release()
            check("recovered pending native job finishes once", "RECOVERED:END" in event())
            wait_for(lambda: job(d)["state"] == "Completed", "recovered completion")
            wait_for(lambda: budget()["RESERVED_ASMB"] == "0", "recovered reservation release")
            call("DLTOBJ", f"OBJ(QSYS/{profile})", "OBJTYPE(*USRPRF)", f"OBJID({ident})", "CONFIRM(*YES)", success=False)
            call("RNMOBJ", f"OBJ(QSYS/{profile})", "OBJTYPE(*USRPRF)", "NEWNAME(PROFALIAS)", f"OBJID({ident})", success=False)
            check("existing specialized USRPRF lifecycle blocks generic identity detachment", carrier.exists() and os.getxattr(carrier, "user.l400.id") == ident.encode())
            call("HLDJOBQ", "JOBQ(PROFQ)")
            before = state_path.read_bytes()
            stale_target = ["SCOPE(*USRPRF)", f"OBJ(QSYS/{profile})", "OBJID(stale-review)"]
            call("L400DSPBUD", *stale_target, success=False)
            call("L400CHGBUD", *stale_target, f"UID({uid})", "ASMB(64)", "CONFIRM(*YES)", success=False)
            check("stale reviewed catalog identity cannot rebind control or observation", state_path.read_bytes() == before and os.getxattr(carrier, "user.l400.id") == ident.encode())
            change("*NONE")
            check("explicit removal retains history without profile limit or output replay", profile not in runtime.state().get("resources", {}).get("profiles", {}) and budget()["RESERVED_ASMB"] == "0" and row(call("DSPDTAQ", "DTAQ(QGPL/PROFEVENT)"))["COUNT"] == "0")
            report["result"] = "PASS"
    finally:
        if runtime:
            report["commands"] = runtime.calls
            report["runtime_log"] = runtime.runtime_log
        report["passed"] = sum(c["status"] == "PASS" for c in report["checks"])
        args.evidence.parent.mkdir(parents=True, exist_ok=True)
        args.evidence.write_text(json.dumps(report, indent=2) + "\n")

if __name__ == "__main__":
    main()
