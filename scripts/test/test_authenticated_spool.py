#!/usr/bin/env python3
"""Authenticated spool with real peer UIDs; disposable offline synthetic output only."""
import argparse
import json
import os
import re
from pathlib import Path
import select
import subprocess
import tempfile
import time
import uuid
from command_schema import command_schema
from runtime_binary_fixture import stage_executables

from fixture_images import UBUNTU as IMAGE


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--bin-dir", type=Path, default=Path("target/debug"))
    parser.add_argument("--evidence", type=Path, required=True)
    parser.add_argument("--writers", action="store_true")
    parser.add_argument("--queue-rename", action="store_true")
    parser.add_argument("--operator-ui", action="store_true")
    parser.add_argument("--continuous", action="store_true")
    parser.add_argument("--job-definitions", action="store_true")
    parser.add_argument("--batch-identities", action="store_true")
    parser.add_argument("--batch-lifecycle", action="store_true")
    args = parser.parse_args()
    try:
        expected_schema = int(command_schema())
    except (OSError, ValueError) as error:
        parser.error(str(error))
    scheduler_source = (Path(__file__).resolve().parents[2] / "libl400/src/scheduler.rs").read_text()
    scheduler_versions = re.findall(r"^const VERSION: u32 = ([0-9]+);$", scheduler_source, re.M)
    if len(scheduler_versions) != 1 or int(scheduler_versions[0]) < 1:
        parser.error("Cannot resolve the scheduler schema of this source tree")
    expected_scheduler_schema = int(scheduler_versions[0])
    if args.batch_lifecycle and not args.batch_identities:
        parser.error("--batch-lifecycle requires --batch-identities")
    if args.batch_identities and not args.job_definitions:
        parser.error("--batch-identities requires --job-definitions")
    binaries = [args.bin_dir / p for p in ["l400-runtime", "l400-session", "l400-bootstrap", "examples/spool_fixture"]]
    if args.operator_ui:
        binaries.append(args.bin_dir / "examples/spool_operator_probe")
    if args.continuous or args.batch_lifecycle:
        binaries.append(args.bin_dir / "examples/writer_operator_probe")
    if args.job_definitions:
        binaries.append(args.bin_dir / "examples/class_limits_probe")
    owner, staged = stage_executables(binaries)
    name = "linux400-spool-" + uuid.uuid4().hex[:12]
    evidence = {"scope": "Real peer authentication; synthetic OUTQ and destination; session-owned synthetic loop when requested; no real print/export, independent production daemon, retention, PRTF or full gate", "checks": [], "command_metadata_schema": expected_schema, "scheduler_schema": expected_scheduler_schema}
    created, daemon, clients = False, None, []

    def run(*argv):
        result = subprocess.run(argv, capture_output=True, text=True, timeout=30)
        if result.returncode:
            raise RuntimeError(result.stdout + result.stderr)
        return result.stdout.strip()

    def verify(label, condition):
        if not condition:
            raise AssertionError(label)
        evidence["checks"].append(label)
        print("PASS", label, flush=True)

    def ffi_failure_probe():
        with tempfile.TemporaryDirectory(prefix="l400-spool-ffi-") as directory:
            p = Path(directory)
            report = p / "private-report"
            before = b"SYNTHETIC_PRIVATE_CONTENT_MUST_NOT_LEAK"
            report.write_bytes(before)
            source = p / "probe.c"
            source.write_text('''#include "l400_runtime.h"
#include <stdio.h>
extern void l400_dspsplf(const char*);
extern void l400_crtjobq(const char*);
extern void l400_dltjobq(const char*);
int main(int argc,char**argv){
 if(argc!=2)return 3;
 l400_dspsplf(argv[1]);
 printf("CPF=%u\\n",l400_last_cpf_code());
 if(l400_last_cpf_code()==0)return 2;
 l400_crtjobq("JOBQ(NEWFFI)"); printf("CRT=%u\\n",l400_last_cpf_code());
 if(l400_last_cpf_code()!=9898)return 4;
 l400_dltjobq("JOBQ(KEEPFFI)"); printf("DLT=%u\\n",l400_last_cpf_code());
 return l400_last_cpf_code()!=9898?5:0;
}
''')
            executable = p / "probe"
            run("cc", str(source), "-I", "libl400/include", str(args.bin_dir / "libl400.a"), "-lm", "-ldl", "-lpthread", "-o", str(executable))
            environment = dict(os.environ, L400_RUNTIME_SOCKET=str(p / "missing.sock"), L400_SPOOL_DIR=directory)
            raw_root = p / "raw-root"
            (raw_root / "QSYS").mkdir(parents=True)
            kept = raw_root / "QSYS" / "KEEPFFI"
            kept.write_bytes(b"private-local-queue-must-stay")
            environment["L400_ROOT"] = str(raw_root)
            environment.pop("L400_RUNTIME_FD", None)
            result = subprocess.run([str(executable), f"SPLF({report})"], env=environment, capture_output=True, text=True, timeout=15)
            verify("configured FFI transport failure returns CPF error", result.returncode == 0 and "CPF=9898" in result.stdout)
            verify("no FFI fallback leaks synthetic local payload", before.decode() not in result.stdout + result.stderr)
            verify("FFI failure leaves local source unchanged", report.read_bytes() == before)
            verify("configured CRTJOBQ transport failure has no local fallback", "CRT=9898" in result.stdout and not (raw_root / "QSYS" / "NEWFFI").exists())
            verify("configured DLTJOBQ transport failure preserves local namespace", "DLT=9898" in result.stdout and kept.read_bytes() == b"private-local-queue-must-stay")

    def response(p):
        if not select.select([p.stdout], [], [], 15)[0]:
            raise TimeoutError("Spool client response")
        line = p.stdout.readline()
        if not line:
            raise RuntimeError(p.stderr.read())
        return json.loads(line)

    def client(uid):
        p = subprocess.Popen(["docker", "exec", "-i", "--user", f"{uid}:{uid}", "-e", "L400_USER=ROOT", "-e", "USER=root", name,
                              "/opt/l400-session", "--socket", "/run/probe/runtime.sock", "--json"],
                             stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True, bufsize=1)
        clients.append(p)
        handshake = response(p)
        verify(f"UID {uid} authenticated despite environment spoof", handshake["code"] == "CPF0000")
        verify(f"UID {uid} reported from kernel peer", handshake["session"]["uid"] == uid)
        return p, handshake["session"]["job_id"]

    def command(p, source, success=True):
        p.stdin.write(source + "\n")
        p.stdin.flush()
        result = response(p)
        if (result["code"] == "CPF0000") != success:
            raise AssertionError(f"{source}: {result}")
        verify(source.split()[0] + (" accepted" if success else " denied"), (result["code"] == "CPF0000") == success)
        return result

    def poll_writer(p, writer, predicate):
        deadline=time.monotonic()+10
        while time.monotonic()<deadline:
            p.stdin.write(f"L400DSPWTR WTR({writer})\n");p.stdin.flush()
            r=response(p)
            if r["code"]!="CPF0000": raise AssertionError(r)
            current=row(r)
            if predicate(current): return current
            time.sleep(0.05)
        raise TimeoutError("continuous writer did not settle")

    def poll_file(p, number):
        deadline=time.monotonic()+10
        while time.monotonic()<deadline:
            p.stdin.write(f"WRKSPLF SPLF({number})\n");p.stdin.flush()
            r=response(p)
            if r["code"]!="CPF0000": raise AssertionError(r)
            if row(r)["STATE"]=="Delivered": return
            time.sleep(0.05)
        raise TimeoutError("continuous output did not settle")

    def writer_ui(writer,uid=1001):
        result=json.loads(run("docker","exec","--user",f"{uid}:{uid}",name,"/opt/writer_operator_probe","/run/probe/runtime.sock","denied" if uid==65534 else "display",writer))
        verify("native writer UI authorized detail" if uid==1001 else "native writer UI denies foreign peer",result["result"]=="passed")
        for capture in result["captures"]:
            directory=args.evidence.parent/"display";directory.mkdir(parents=True,exist_ok=True)
            (directory/f"writer-{uid}-{capture['width']}x{capture['height']}.json").write_text(json.dumps(capture)+"\n")

    def row(result):
        table = result["tables"][0]
        return dict(zip(table["columns"], table["rows"][0]))

    def fixture(mode):
        return run("docker", "exec", name, "/opt/spool_fixture", mode, "/data")

    def ui(mode, number, text, uid=1001):
        output=run("docker","exec","--user",f"{uid}:{uid}","-e","L400_USER=ROOT",name,"/opt/spool_operator_probe","/run/probe/runtime.sock",mode,str(number),text)
        result=json.loads(output)
        verify("native authenticated spool UI "+mode,result["result"]=="passed")
        for capture in result["captures"]:
            directory=args.evidence.parent/"display";directory.mkdir(parents=True,exist_ok=True)
            (directory/f"spool-{mode}-{capture['width']}x{capture['height']}.json").write_text(json.dumps(capture)+"\n")

    def revoked_ui(number,text):
        p=subprocess.Popen(["docker","exec","-i","--user","1001:1001",name,"/opt/spool_operator_probe","/run/probe/runtime.sock","revoked",str(number),text],stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=subprocess.PIPE,text=True)
        clients.append(p)
        if not select.select([p.stdout],[],[],15)[0] or p.stdout.readline().strip()!="READY":
            raise RuntimeError("Spool UI revocation probe did not become ready")
        fixture("revoke")
        out,err=p.communicate("continue\n",timeout=15);clients.remove(p)
        verify("native spool UI purges content and metadata after actual revocation",p.returncode==0 and json.loads(out)["result"]=="passed")
        fixture("restore")

    def cancel_race_ui(number,text,producer):
        p=subprocess.Popen(["docker","exec","-i","--user","1001:1001",name,"/opt/spool_operator_probe","/run/probe/runtime.sock","cancel-review",str(number),text],stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=subprocess.PIPE,text=True)
        clients.append(p)
        if not select.select([p.stdout],[],[],15)[0] or p.stdout.readline().strip()!="READY":
            raise RuntimeError("Spool cancel review did not become ready")
        command(producer,"L400RUNWTR WTR(AUTHWTR)")
        out,err=p.communicate("continue\n",timeout=15);clients.remove(p)
        verify("native cancel confirmation refuses file delivered during review",p.returncode==0 and json.loads(out)["result"]=="passed")

    def start():
        nonlocal daemon
        daemon = subprocess.Popen(["docker", "exec", name, "sh", "-c", "echo $$ > /run/probe/runtime.pid; exec /opt/l400-runtime --root /data --socket /run/probe/runtime.sock"], stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
        if not select.select([daemon.stdout], [], [], 15)[0] or "runtime ready" not in daemon.stdout.readline():
            raise RuntimeError("Spool runtime startup failed")
        run("docker", "exec", name, "chmod", "0666", "/run/probe/runtime.sock")

    def close_clients():
        for p in clients:
            p.stdin.close()
            p.stdin = None
            p.communicate(timeout=15)
        clients.clear()

    def stop():
        nonlocal daemon
        close_clients()
        run("docker", "exec", name, "sh", "-c", "kill -TERM $(cat /run/probe/runtime.pid)")
        out, err = daemon.communicate(timeout=15)
        if daemon.returncode:
            raise RuntimeError(out + err)
        daemon = None

    try:
        ffi_failure_probe()
        create = ["docker", "create", "--name", name, "--network", "none", "--label", "linux400.purpose=authenticated-spool", "--tmpfs", "/data:rw,mode=0700", "--tmpfs", "/run/probe:rw,mode=0755"]
        create += ["--mount", "type=bind,source=/usr/share/zoneinfo,target=/usr/share/zoneinfo,readonly"]
        for base, path in staged.items():
            create += ["--mount", f"type=bind,source={path},target=/opt/{base},readonly"]
        run(*create, IMAGE, "sleep", "600")
        created = True
        run("docker", "start", name)
        run("docker", "exec", name, "sh", "-c", "groupadd -g 1001 compileuser; useradd -u 1001 -g 1001 compileuser; umask 077; printf linux400-test-only > /data/.synthetic-spool-fixture")
        run("docker", "exec", name, "/opt/l400-bootstrap", "--root", "/data", "--quiet")
        fixture("seed")
        start()
        producer, session = client(1001)
        other, _ = client(65534)
        operator, _ = client(0)
        verify("read-only empty list does not create private spool", command(producer, "WRKSPLF")["tables"][0]["rows"] == [])
        def inventory(client, selector):
            table = command(client, selector)["tables"][0]
            return [dict(zip(table["columns"], record)) for record in table["rows"]]
        def visible(client, selector):
            return [r["VISIBLE_FILES"] for r in inventory(client, selector)
                    if r["OUTQ"] == "QSYS/FIXOUTQ" and r["QUEUE_ID"] == "synthetic-spool-outq"]
        verify("empty authorized queue has no spool dependency",
               visible(producer, "WRKOUTQ") == ["0"] and
               visible(producer, "WRKOUTQ OUTQ(QSYS/*ALL)") == ["0"])
        for verb in ("HLDOUTQ", "RLSOUTQ", "WRKSPLF", "WRKOUTQ", "DSPOUTQ"):
            command(operator, f"{verb} OUTQ(QSYS/FIXOUTQ) OUTQID(replaced)", False)
        source = "L400SPOOL OUTQ(QSYS/FIXOUTQ) KEY(report-one) NAME(REPORT) TEXT('private synthetic á report')"
        first = row(command(producer, source))
        verify("producer identity and original session persisted", first["UID"] == "1001" and first["USER"] == "COMPILEUSER" and first["SESSION_ID"] == session and first["JOB"] is None)
        number = first["NUMBER"]
        verify("admission retry exact metadata", row(command(producer, source)) == first)
        command(producer, source.replace("á report", "changed"), False)
        command(other, source.replace("report-one", "other"), False)
        verify("other UID list has no private metadata", command(other, "WRKSPLF")["tables"][0]["rows"] == [])
        command(other, f"DSPSPLF SPLF({number})", False)
        verify("owner exact UTF8 content", row(command(producer, f"DSPSPLF SPLF({number})"))["CONTENT"] == "private synthetic á report")
        verify("counts exclude other owners unless queue authority permits inspection",
               visible(producer, "WRKOUTQ") == ["1"] and visible(operator, "WRKOUTQ") == ["1"]
               and visible(other, "WRKOUTQ") == ["0"])
        if args.operator_ui:
            ui("queues",number,"private synthetic á report")
            ui("display",number,"private synthetic á report")
            ui("denied",number,"private synthetic á report",65534)
            revoked_ui(number,"private synthetic á report")
        verify("operator ALL may inspect another owner's output", row(command(operator, f"DSPSPLF SPLF({number})"))["CONTENT"] == "private synthetic á report")
        for bad in ["SPLF('/tmp/local-spool')", f"SPLF({number}) USER(ROOT)", f"SPLF({number}) DEST('/tmp/export')", "SPLF(*LAST)"]:
            command(producer, "DSPSPLF " + bad, False)
        command(producer, "STRPRTWTR OUTQ(QSYS/FIXOUTQ)", False)
        command(producer, "HLDOUTQ OUTQ(QSYS/FIXOUTQ)", False)
        command(producer, f"HLDSPOOL SPLF({number})")
        command(producer, f"RLSSPOOL SPLF({number})")
        command(operator, "HLDOUTQ OUTQ(QSYS/FIXOUTQ)")
        verify("queue hold visible", row(command(operator, "DSPOUTQ OUTQ(QSYS/FIXOUTQ)"))["HELD"] == "YES")
        command(operator, "RLSOUTQ OUTQ(QSYS/FIXOUTQ)")
        fixture("revoke")
        command(producer, f"DSPSPLF SPLF({number})", False)
        command(producer, f"HLDSPOOL SPLF({number})", False)
        verify("revocation also purges queue metadata", not visible(producer, "WRKOUTQ"))
        verify("revocation purges list", command(producer, "WRKSPLF")["tables"][0]["rows"] == [])
        fixture("restore")
        command(producer, f"DSPSPLF SPLF({number})")
        stop()
        verify("synthetic effect durably claimed before lost acknowledgement", fixture("effect") == f"effect {number}")
        verify("fresh process interrupts writer, rejects mismatched receipt and does not rewrite effect", fixture("reconcile") == f"reconciled {number}")
        start()
        producer, new_session = client(1001)
        resumed = row(command(producer, source))
        verify("delivered receipt and original origin survive daemon replacement", resumed["STATE"] == "Delivered" and resumed["SESSION_ID"] == session and new_session != session)
        command(producer, f"DLTSPLF SPLF({number})", False)
        command(producer, f"DLTSPLF SPLF({number}) CONFIRM(*YES)")
        verify("cancelled retry cannot resurrect payload", row(command(producer, source))["STATE"] == "Cancelled")
        command(producer, f"DSPSPLF SPLF({number})", False)
        new = row(command(producer, source.replace("report-one", "second")))
        if args.writers:
            operator,_=client(0)
            command(producer,"L400CRTWTR OUTQ(QSYS/FIXOUTQ) WTR(AUTHWTR) DEST(FIXSINK)",False)
            fixture("grant-producer")
            w=row(command(producer,"L400CRTWTR OUTQ(QSYS/FIXOUTQ) WTR(AUTHWTR) DEST(FIXSINK)"))
            verify("writer owner and configuration session come from real peer",w["UID"]=="1001" and w["USER"]=="COMPILEUSER" and w["SESSION_ID"]==new_session)
            command(operator,"L400RUNWTR WTR(AUTHWTR)",False)
            command(producer,"L400RUNWTR WTR(AUTHWTR) USER(ROOT)",False)
            command(operator,"HLDOUTQ OUTQ(QSYS/FIXOUTQ)")
            verify("held OUTQ leaves authenticated dispatch stopped",row(command(producer,"L400RUNWTR WTR(AUTHWTR)"))["STATE"]=="Stopped")
            command(operator,"RLSOUTQ OUTQ(QSYS/FIXOUTQ)")
            fixture("restore")
            command(producer,"L400RUNWTR WTR(AUTHWTR)",False)
            fixture("grant-producer")
            command(producer,"L400RUNWTR WTR(AUTHWTR)")
            verify("bounded writer commits delivered spool and stopped state",row(command(producer,f"DSPSPLF SPLF({new['NUMBER']})"))["STATE"]=="Delivered" and row(command(producer,"L400DSPWTR WTR(AUTHWTR)"))["STATE"]=="Stopped")
            before=run("docker","exec",name,"sha256sum","/data/.spool/synthetic-output/2.json")
            effect=json.loads(run("docker","exec",name,"cat","/data/.spool/synthetic-output/2.json"))
            verify("synthetic effect records actual dispatch identity and exact payload",effect["actor"]["uid"]==1001 and effect["actor"]["session"]==new_session and effect["content"]=="private synthetic á report")
            command(producer,"L400RUNWTR WTR(AUTHWTR)")
            verify("idle dispatch cannot overwrite or repeat delivered output",run("docker","exec",name,"sha256sum","/data/.spool/synthetic-output/2.json")==before)
            command(producer,"L400RECONWTR WTR(AUTHWTR) ACTION(DELIVERED) CONFIRM(*YES)",False)
            recovery=row(command(producer,source.replace("report-one","writer-recovery")))
            stop()
            effect=fixture("effect-service").split()
            verify("offline lost-ack fixture retains authenticated writer identity",effect[0]=="effect-service" and effect[1]==recovery["NUMBER"])
            path=f"/data/.spool/synthetic-output/{effect[2]}.json"
            before=run("docker","exec",name,"sha256sum",path)
            start()
            producer,_=client(1001)
            operator,_=client(0)
            verify("fresh daemon marks lost-ack writer interrupted",row(command(producer,"L400DSPWTR WTR(AUTHWTR)"))["STATE"]=="Interrupted")
            command(producer,"L400RUNWTR WTR(AUTHWTR)",False)
            command(operator,"L400RECONWTR WTR(AUTHWTR) ACTION(DELIVERED) CONFIRM(*YES)",False)
            command(producer,"L400RECONWTR WTR(AUTHWTR) ACTION(DELIVERED)",False)
            fixture("restore")
            command(producer,"L400RECONWTR WTR(AUTHWTR) ACTION(DELIVERED) CONFIRM(*YES)",False)
            fixture("grant-producer")
            command(producer,"L400RECONWTR WTR(AUTHWTR) ACTION(DELIVERED) CONFIRM(*YES)")
            verify("authorized reconciliation settles exact existing effect without rewriting",row(command(producer,f"DSPSPLF SPLF({recovery['NUMBER']})"))["STATE"]=="Delivered" and run("docker","exec",name,"sha256sum",path)==before)
            if args.operator_ui:
                race=row(command(producer,source.replace("report-one","cancel-race")))
                cancel_race_ui(race["NUMBER"],"private synthetic á report",producer)
                verify("stale UI cancellation preserves delivered result",row(command(producer,f"DSPSPLF SPLF({race['NUMBER']})"))["STATE"]=="Delivered")
            if args.continuous:
                command(producer,"L400CRTWTR OUTQ(QSYS/FIXOUTQ) WTR(LOOP) DEST(LOOPSINK)")
                started=row(command(producer,"L400STARTWTR WTR(LOOP)"))
                verify("continuous worker is bound to actual initiating session",started["WORKER_SESSION"]==started["SESSION_ID"] and started["LOOP"]=="ACTIVE")
                command(producer,"L400STARTWTR WTR(LOOP)")
                command(producer,"HLDOUTQ OUTQ(QSYS/FIXOUTQ)")
                live_snapshot = run("docker", "exec", name, "cat", "/data/.spool/state.json")
                command(producer,"L400RECONWTR WTR(LOOP) ACTION(CANCEL) CONFIRM(*YES)",False)
                command(producer,"L400RUNWTR WTR(LOOP)",False)
                verify("live supervision blocks reconciliation and single dispatch without durable mutation",run("docker", "exec", name, "cat", "/data/.spool/state.json")==live_snapshot)
                command(producer,"RLSOUTQ OUTQ(QSYS/FIXOUTQ)")
                command(operator,"L400ENDWTR WTR(LOOP)",False)
                command(producer,"L400STARTWTR WTR(LOOP) USER(ROOT)",False)
                delivered=[]
                for key in ["continuous-one","continuous-two"]:
                    f=row(command(producer,source.replace("report-one",key)));poll_file(producer,f["NUMBER"]);delivered.append(f["NUMBER"])
                verify("continuous writer delivers later admissions without relaunch",len(delivered)==2)
                before=run("docker","exec",name,"sh","-c","sha256sum /data/.spool/synthetic-output/*.json")
                command(producer,"L400STARTWTR WTR(LOOP)")
                verify("repeat start produces no duplicate effect",run("docker","exec",name,"sh","-c","sha256sum /data/.spool/synthetic-output/*.json")==before)
                writer_ui("LOOP");writer_ui("LOOP",65534)
                stopper,_=client(1001);command(stopper,"L400ENDWTR WTR(LOOP)");poll_writer(stopper,"LOOP",lambda w:w["STATE"]=="Stopped")
                verify("controlled stop settles writer without altering outputs",run("docker","exec",name,"sh","-c","sha256sum /data/.spool/synthetic-output/*.json")==before)
                command(producer,"L400STARTWTR WTR(LOOP)")
                fixture("restore")
                time.sleep(0.3)
                later=row(command(producer,source.replace("report-one","after-revocation")))
                fixture("grant-producer")
                interrupted=row(command(producer,"L400DSPWTR WTR(LOOP)"))
                verify("idle current-authority revocation interrupts before later effect",interrupted["STATE"]=="Interrupted" and row(command(producer,f"WRKSPLF SPLF({later['NUMBER']})"))["STATE"]=="Ready" and run("docker","exec",name,"sh","-c","sha256sum /data/.spool/synthetic-output/*.json")==before)
                command(producer,"L400STARTWTR WTR(LOOP)",False)
                command(producer,"L400RECONWTR WTR(LOOP) ACTION(CANCEL) CONFIRM(*YES)")
                command(operator,"HLDOUTQ OUTQ(QSYS/FIXOUTQ)")
                command(producer,"L400STARTWTR WTR(LOOP)")
                producer.stdin.close();producer.stdin=None;producer.communicate(timeout=15);clients.remove(producer)
                poll_writer(stopper,"LOOP",lambda w:w["STATE"]=="Stopped")
                verify("initiating connection close stops worker without output",run("docker","exec",name,"sh","-c","sha256sum /data/.spool/synthetic-output/*.json")==before)
                producer,_=client(1001);command(producer,"L400STARTWTR WTR(LOOP)")
                run("docker","exec",name,"sh","-c","kill -KILL $(cat /run/probe/runtime.pid)")
                daemon.communicate(timeout=15);verify("discardable daemon killed with live writer",daemon.returncode!=0);daemon=None;close_clients();start()
                producer,_=client(1001);operator,_=client(0)
                recovered=row(command(producer,"L400DSPWTR WTR(LOOP)"))
                verify("restart marks continuous writer Interrupted without adoption or replay",recovered["STATE"]=="Interrupted" and recovered["WORKER_SESSION"] is None and run("docker","exec",name,"sh","-c","sha256sum /data/.spool/synthetic-output/*.json")==before)
                command(producer,"L400STARTWTR WTR(LOOP)",False)
                interrupted_snapshot = run("docker", "exec", name, "cat", "/data/.spool/state.json")
                fixture("restore")
                command(producer,"L400RECONWTR WTR(LOOP) ACTION(CANCEL) CONFIRM(*YES)",False)
                verify("restart reconciliation revalidates authority without adopting old session",run("docker", "exec", name, "cat", "/data/.spool/state.json")==interrupted_snapshot)
                fixture("grant-producer")
                command(producer,"L400RECONWTR WTR(LOOP) ACTION(CANCEL) CONFIRM(*YES)")
                command(producer,"L400STARTWTR WTR(LOOP)")
                stop();start();producer,_=client(1001)
                verify("controlled daemon shutdown joins idle continuous workers",row(command(producer,"L400DSPWTR WTR(LOOP)"))["STATE"]=="Stopped")
                command(producer,"RLSOUTQ OUTQ(QSYS/FIXOUTQ)")
            fixture("restore")
        # Explicit synthetic lifecycle on actual peer, with reviewed queue IDs.
        command(producer, "CRTOUTQ OUTQ(QSYS/LIFEQ)", False)
        fixture("grant-library")
        if args.job_definitions:
            fixture("batch-program")
            command(producer,"L400CRTCLS CLS(QSYS/BADCLS) CPUSEC(21)",False)
            command(producer,"L400CRTCLS CLS(QSYS/BOUNDCLS) CPUSEC(1) MEMMB(64) TIMEOUT(1)")
            foreign_class,_=client(65534)
            command(foreign_class,"L400DSPCLS CLS(QSYS/BOUNDCLS)",False)
            command(producer,"L400CRTJOBD JOBD(QSYS/BOUNDDESC) CLS(QSYS/BOUNDCLS) JOBPTY(7) CURLIB(QSYS) INLLIBL(QSYS QGPL)")
            command(producer,"L400CRTJOBD JOBD(QSYS/BAD) CLS(QSYS/BOUNDCLS) USER(ROOT) CURLIB(QSYS) INLLIBL(QSYS)",False)
            command(producer,"HLDJOBQ JOBQ(QBATCH)")
            n=int(command(producer,"SBMJOB CMD(CALL PGM(QSYS/DEFPROBE)) JOBD(QSYS/BOUNDDESC)")["message"].split()[1])
            verify("JOBD does not change authenticated submitting UID",row(command(producer,f"WRKJOB JOB({n})"))["UID"]=="1001")
            stop();start();producer,_=client(1001)
            verify("queued JOBD survives daemon recovery without automatic dispatch",row(command(producer,f"WRKJOB JOB({n})"))["STATE"]=="Queued")
            fixture("replace-class")
            command(producer,"RLSJOBQ JOBQ(QBATCH)")
            deadline=time.monotonic()+10
            while True:
                producer.stdin.write(f"WRKJOB JOB({n})\n");producer.stdin.flush();current=row(response(producer))
                if current["STATE"]=="Failed":break
                if time.monotonic()>deadline:raise TimeoutError("replaced class was not rejected")
                time.sleep(.05)
            verify("replacement class denies dispatch before process launch",current["PID"] is None)
            command(producer,"L400CRTCLS CLS(QSYS/GOODCLS) CPUSEC(1) MEMMB(64) TIMEOUT(1)")
            command(producer,"L400CRTJOBD JOBD(QSYS/GOODDESC) CLS(QSYS/GOODCLS) CURLIB(QSYS) INLLIBL(QSYS QGPL)")
            for param,expected in [("","Completed"),(" PARM('sleep')","Failed")]:
                n=int(command(producer,f"SBMJOB CMD(CALL PGM(QSYS/DEFPROBE){param}) JOBD(QSYS/GOODDESC)")["message"].split()[1]);deadline=time.monotonic()+10
                while True:
                    producer.stdin.write(f"WRKJOB JOB({n})\n");producer.stdin.flush();current=row(response(producer))
                    if current["STATE"]==expected:break
                    if time.monotonic()>deadline:raise TimeoutError("bounded class job did not settle")
                    time.sleep(.05)
                verify("class elapsed deadline terminates actual worker" if param else "bounded class native worker completed",current["STATE"]==expected)
                if not param:
                    log=command(producer,f"DSPJOBLOG JOB({n})")["message"]
                    verify("native child observes actual CPU and address-space limits","CPU=1 AS=67108864" in log)
            current_definition=json.loads(command(producer,"L400DSPJOBD JOBD(QSYS/GOODDESC)")["message"])
            state=json.loads(run("docker","exec",name,"cat","/data/.scheduler/state.json"))
            verify("new JOBD v2 captures exact persistent default queue identity",current_definition["version"]==2 and current_definition["queue_id"]==state["catalog_queues"]["QBATCH"]["queue_id"])
            command(producer,"L400CRTJOBD JOBD(QSYS/LEGACYDESC) CLS(QSYS/GOODCLS) CURLIB(QSYS) INLLIBL(QSYS QGPL)")
            command(producer,"HLDJOBQ JOBQ(QBATCH)")
            admitted_legacy=int(command(producer,"SBMJOB CMD(CALL PGM(QSYS/DEFPROBE)) JOBD(QSYS/LEGACYDESC)")["message"].split()[1])
            stop();fixture("legacy-definition-"+str(admitted_legacy));start();producer,_=client(1001)
            legacy_payload=json.loads(command(producer,"L400DSPJOBD JOBD(QSYS/LEGACYDESC)")["message"])
            verify("legacy definition inspection never synthesizes a queue identity",legacy_payload["version"]==1 and "queue_id" not in legacy_payload)
            before=run("docker","exec",name,"cat","/data/.scheduler/state.json")
            command(producer,"SBMJOB CMD(CALL PGM(QSYS/DEFPROBE)) JOBD(QSYS/LEGACYDESC)",False)
            command(producer,"SBMJOB CMD(CALL PGM(QSYS/DEFPROBE)) JOBD(QSYS/LEGACYDESC) JOBQ(QBATCH)",False)
            verify("legacy new admission denials preserve scheduler bytes",before==run("docker","exec",name,"cat","/data/.scheduler/state.json"))
            command(producer,"RLSJOBQ JOBQ(QBATCH)")
            deadline=time.monotonic()+10
            while True:
                producer.stdin.write(f"WRKJOB JOB({admitted_legacy})\n");producer.stdin.flush();historical=row(response(producer))
                if historical["STATE"]=="Completed":break
                if time.monotonic()>deadline:raise TimeoutError("proved historical v1 admission did not settle")
                time.sleep(.05)
            verify("existing legacy admission runs only with durable original binding",historical["PID"] is not None)
        if args.batch_identities:
            for target in ["jobq", "sbsd"]:
                operator, _ = client(0)
                command(producer, "HLDJOBQ JOBQ(QBATCH)")
                n = int(command(producer, "SBMJOB CMD(CALL PGM(QSYS/DEFPROBE)) JOBD(QSYS/GOODDESC)")["message"].split()[1])
                stop()
                fixture("replace-" + target)
                start()
                producer, _ = client(1001)
                operator, _ = client(0)
                before = run("docker", "exec", name, "cat", "/data/.scheduler/state.json")
                command(producer, "SBMJOB CMD(CALL PGM(QSYS/DEFPROBE)) JOBD(QSYS/GOODDESC)", False)
                command(producer, "RLSJOBQ JOBQ(QBATCH)", False)
                command(producer, f"ENDJOB JOB({n})", False)
                command(operator, f"WRKJOB JOB({n})", False)
                verify("replacement " + target + " cannot authorize or mutate prior durable decisions", before == run("docker", "exec", name, "cat", "/data/.scheduler/state.json"))
                history = row(command(producer, f"WRKJOB JOB({n})"))
                verify("owner retains history with no replacement correlation", history["STATE"] == "Queued" and history["SESSION_ID"] is None)
                stop()
                fixture("release-batch-offline")
                start()
                producer, _ = client(1001)
                deadline = time.monotonic() + 10
                while True:
                    producer.stdin.write(f"WRKJOB JOB({n})\n"); producer.stdin.flush()
                    current = row(response(producer))
                    if current["STATE"] == "Failed": break
                    if time.monotonic() > deadline: raise TimeoutError("replacement batch identity did not settle")
                    time.sleep(.05)
                verify("replacement " + target + " fails before native launch", current["PID"] is None and "identity changed" in current["RESULT"])
                stop(); start(); producer, _ = client(1001)
                current = row(command(producer, f"WRKJOB JOB({n})"))
                verify("failed original binding survives repeated recovery without replay", current["STATE"] == "Failed" and current["PID"] is None)
                fixture("restore-" + target)
            verify("synthetic catalog identity restored without scheduler rebinding", command(producer, "WRKJOBQ JOBQ(QBATCH)")["code"] == "CPF0000")
        if args.batch_lifecycle:
            sid = row(command(producer, "L400CRTSBSD SBS(QSYS/LIFESBS) TEXT('synthetic stopped subsystem')"))["OBJECT_ID"]
            qid = row(command(producer, "L400CRTJOBQ JOBQ(QSYS/LIFEJOBQ)"))["OBJECT_ID"]
            command(producer, "SBMJOB CMD(CALL PGM(QSYS/DEFPROBE)) JOBD(QSYS/GOODDESC) JOBQ(LIFEJOBQ)", False)
            stop(); start(); producer, _ = client(1001)
            snapshot = json.loads(run("docker", "exec", name, "cat", "/data/.scheduler/state.json"))
            verify("catalog-only objects survive recovery without registry adoption", "LIFEJOBQ" not in snapshot["queues"] and "LIFESBS" not in snapshot["subsystems"])
            foreign, _ = client(65534)
            command(foreign, f"L400ADDSBSD SBS(QSYS/LIFESBS) OBJID({sid})", False)
            command(producer, f"L400ADDSBSD SBS(QSYS/LIFESBS) OBJID(stale)", False)
            command(producer, f"L400ADDSBSD SBS(QSYS/LIFESBS) OBJID({sid}) MAXACT(65)", False)
            command(producer, f"L400ADDSBSD SBS(QSYS/LIFESBS) OBJID({sid})")
            command(producer, f"L400ADDJOBQE JOBQ(QSYS/LIFEJOBQ) OBJID({qid}) SBS(QSYS/LIFESBS) SBSID(stale)", False)
            registered = row(command(producer, f"L400ADDJOBQE JOBQ(QSYS/LIFEJOBQ) OBJID({qid}) SBS(QSYS/LIFESBS) SBSID({sid})"))
            verify("identity-reviewed queue registration starts held", registered["PHASE"] == "REGISTERED_HELD")
            stop();fixture("replace-jobq");start();producer,_=client(1001)
            before=run("docker","exec",name,"cat","/data/.scheduler/state.json")
            command(producer,"L400DSPJOBD JOBD(QSYS/GOODDESC)",False)
            command(producer,"SBMJOB CMD(CALL PGM(QSYS/DEFPROBE)) JOBD(QSYS/GOODDESC) JOBQ(LIFEJOBQ)",False)
            verify("explicit authorized queue override cannot bypass replaced JOBD default dependency",before==run("docker","exec",name,"cat","/data/.scheduler/state.json"))
            stop();fixture("restore-jobq");start();producer,_=client(1001)
            command(producer, f"L400DLTJOBQ JOBQ(QSYS/LIFEJOBQ) OBJID({qid}) CONFIRM(*YES)", False)
            n = int(command(producer, "SBMJOB CMD(CALL PGM(QSYS/DEFPROBE)) JOBD(QSYS/GOODDESC) JOBQ(LIFEJOBQ)")["message"].split()[1])
            stop(); start(); producer, _ = client(1001)
            verify("registered held queue and stopped subsystem survive recovery", row(command(producer, f"WRKJOB JOB({n})"))["STATE"] == "Queued")
            command(producer, "RLSJOBQ JOBQ(LIFEJOBQ)")
            verify("release queue does not start stopped subsystem", row(command(producer, f"WRKJOB JOB({n})"))["STATE"] == "Queued")
            command(producer, "STRSBS SBS(LIFESBS)")
            deadline = time.monotonic() + 10
            while True:
                producer.stdin.write(f"WRKJOB JOB({n})\n"); producer.stdin.flush(); current = row(response(producer))
                if current["STATE"] == "Completed": break
                if time.monotonic() > deadline: raise TimeoutError("registered batch queue did not dispatch")
                time.sleep(.05)
            verify("explicit subsystem start launches native job under reviewed associations", current["PID"] is not None and current["SUBSYSTEM"] == "LIFESBS")
            command(producer, "HLDJOBQ JOBQ(LIFEJOBQ)")
            command(producer, "ENDSBS SBS(LIFESBS)")
            command(producer, f"L400RMVJOBQE JOBQ(QSYS/LIFEJOBQ) OBJID({qid})", False)
            command(producer, f"L400DLTJOBQ JOBQ(QSYS/LIFEJOBQ) OBJID({qid}) CONFIRM(*YES)", False)
            command(producer, f"L400RMVSBSD SBS(QSYS/LIFESBS) OBJID({sid})", False)
            stop(); start(); producer, _ = client(1001)
            verify("terminal job history remains bound after rejected removal and recovery", row(command(producer, f"WRKJOB JOB({n})"))["STATE"] == "Completed")
            empty_sid = row(command(producer, "L400CRTSBSD SBS(QSYS/EMPTYSBS)"))["OBJECT_ID"]
            empty_qid = row(command(producer, "L400CRTJOBQ JOBQ(QSYS/EMPTYJOBQ)"))["OBJECT_ID"]
            command(producer, f"L400ADDSBSD SBS(QSYS/EMPTYSBS) OBJID({empty_sid})")
            command(producer, f"L400ADDJOBQE JOBQ(QSYS/EMPTYJOBQ) OBJID({empty_qid}) SBS(QSYS/EMPTYSBS) SBSID({empty_sid})")
            command(producer, f"L400RMVSBSD SBS(QSYS/EMPTYSBS) OBJID({empty_sid})", False)
            command(producer, f"L400RMVJOBQE JOBQ(QSYS/EMPTYJOBQ) OBJID({empty_qid})")
            stop(); start(); producer, _ = client(1001)
            snapshot = json.loads(run("docker", "exec", name, "cat", "/data/.scheduler/state.json"))
            verify("detached catalog queue survives recovery without automatic registration", "EMPTYJOBQ" not in snapshot["queues"])
            command(producer, f"L400DLTJOBQ JOBQ(QSYS/EMPTYJOBQ) OBJID({empty_qid})", False)
            command(producer, f"L400DLTJOBQ JOBQ(QSYS/EMPTYJOBQ) OBJID({empty_qid}) CONFIRM(*YES)")
            command(producer, f"L400RMVSBSD SBS(QSYS/EMPTYSBS) OBJID({empty_sid})")
            command(producer, f"L400DLTSBSD SBS(QSYS/EMPTYSBS) OBJID({empty_sid}) CONFIRM(*YES)")
            recreated = row(command(producer, "L400CRTJOBQ JOBQ(QSYS/EMPTYJOBQ)"))["OBJECT_ID"]
            verify("recreated unregistered job queue has a new identity", recreated != empty_qid)
            command(producer, f"L400DLTJOBQ JOBQ(QSYS/EMPTYJOBQ) OBJID({empty_qid}) CONFIRM(*YES)", False)
            command(producer, "L400CRTJOBD JOBD(QSYS/REFDESC) CLS(QSYS/GOODCLS) JOBQ(EMPTYJOBQ) CURLIB(QSYS) INLLIBL(QSYS QGPL)")
            command(producer, f"L400DLTJOBQ JOBQ(QSYS/EMPTYJOBQ) OBJID({recreated}) CONFIRM(*YES)", False)
            before = run("docker", "exec", name, "cat", "/data/.scheduler/state.json")
            listing=command(producer,"L400WRKSBS")
            verify("read-only registry lists admitted subsystem identity",any(r[0]=="QSYS/LIFESBS" and r[1]==sid for r in listing["tables"][0]["rows"]))
            detail=command(producer,f"L400DSPSBS SBS(QSYS/LIFESBS) OBJID({sid})")
            verify("registry detail preserves queue/subsystem relationship",detail["tables"][1]["rows"]==[["QSYS/LIFEJOBQ",qid,"HELD","1","QSYS/LIFESBS",sid]])
            command(producer,"L400DSPSBS SBS(QSYS/LIFESBS) OBJID(stale)",False)
            foreign,_=client(65534)
            command(foreign,"L400DSPSBS SBS(QSYS/LIFESBS)",False)
            hidden=command(foreign,"L400WRKSBS")
            verify("excluded peer cannot enumerate private registered subsystem",all(r[0]!="QSYS/LIFESBS" for r in hidden["tables"][0]["rows"]))
            registry_ui=json.loads(run("docker","exec","--user","1001:1001",name,"/opt/writer_operator_probe","/run/probe/runtime.sock","batch-registry","QSYS/LIFESBS"))
            verify("native read-only registry and detail render both widths",registry_ui["result"]=="passed" and len(registry_ui["captures"])==4)
            for screen in registry_ui["captures"]:
                directory=args.evidence.parent / "display";directory.mkdir(parents=True,exist_ok=True)
                (directory / f"batch-registry-{screen['mode']}-{screen['width']}x{screen['height']}.json").write_text(json.dumps(screen)+"\n")
            verify("registry inspection and cancellation preserve scheduler bytes",before==run("docker","exec",name,"cat","/data/.scheduler/state.json"))
            capture = json.loads(run("docker", "exec", "--user", "1001:1001", name, "/opt/writer_operator_probe", "/run/probe/runtime.sock", "batch-f4", "L400ADDJOBQE"))
            verify("native contextual F4 renders reviewed association IDs at both widths", capture["result"] == "passed" and capture["schema"] == expected_schema)
            for screen in capture["captures"]:
                directory = args.evidence.parent / "display"; directory.mkdir(parents=True, exist_ok=True)
                (directory / f"batch-f4-{screen['width']}x{screen['height']}.json").write_text(json.dumps(screen) + "\n")
            verify("native F4 cancel leaves scheduler decisions byte-identical", before == run("docker", "exec", name, "cat", "/data/.scheduler/state.json"))
        if args.batch_lifecycle:
            command(producer,"HLDJOBQ JOBQ(QBATCH)")
            legacy=int(command(producer,"SBMJOB CMD(CALL PGM(QSYS/DEFPROBE)) JOBD(QSYS/GOODDESC) JOB(LEGACY)")["message"].split()[1])
            stop();fixture("legacy-starting-"+str(legacy));start();producer,_=client(1001);administrator,_=client(0)
            record=row(command(producer,f"L400DSPLEG JOB({legacy})"))
            verify("legacy review retains unknown launch and pending uncertainty",record["RECORDED_PROCESS"]=="UNRECORDED" and record["ACK_PENDING"]=="YES")
            source=f"L400RCVLEG JOB({legacy}) LIBID({record['LIBID']}) REVIEW({record['REVIEW']}) CONFIRM(*YES)"
            before=run("docker","exec",name,"cat","/data/.scheduler/state.json")
            command(administrator,f"L400DSPLEG JOB({legacy})",False)
            command(administrator,source,False)
            command(producer,f"RCVJOB JOB({legacy}) CONFIRM(*YES)",False)
            command(producer,source.replace(record["REVIEW"],"stale"),False)
            command(producer,source.replace("*YES","*NO"),False)
            command(administrator,"GRTOBJAUT OBJ(QSYS) OBJTYPE(*LIB) USER(COMPILEUSER) AUT(*EXCLUDE)")
            command(producer,source,False)
            command(administrator,"GRTOBJAUT OBJ(QSYS) OBJTYPE(*LIB) USER(COMPILEUSER) AUT(*ALL)")
            verify("legacy denied decisions and role revocation preserve scheduler bytes",before==run("docker","exec",name,"cat","/data/.scheduler/state.json"))
            command(producer,source)
            after=json.loads(run("docker","exec",name,"cat","/data/.scheduler/state.json"))
            old=json.loads(before);old["jobs"][str(legacy)]["result"]="InterruptedAcknowledged"
            verify("legacy acknowledgement changes only reviewed result and preserves missing binding",after==old and "binding" not in after["jobs"][str(legacy)])
            command(producer,source,False)
            stop();start();producer,_=client(1001)
            recovered=row(command(producer,f"L400DSPLEG JOB({legacy})"))
            verify("legacy acknowledgement survives recovery without replay",recovered["RESULT"]=="ACKNOWLEDGED" and recovered["ACK_PENDING"]=="NO")
            nextjob=int(command(producer,"SBMJOB CMD(CALL PGM(QSYS/DEFPROBE)) JOBD(QSYS/GOODDESC) JOB(AFTERLEG)")["message"].split()[1])
            command(producer,"RLSJOBQ JOBQ(QBATCH)")
            deadline=time.monotonic()+10
            while True:
                producer.stdin.write(f"WRKJOB JOB({nextjob})\n");producer.stdin.flush();current=row(response(producer))
                if current["STATE"]=="Completed":break
                if time.monotonic()>deadline:raise TimeoutError("new pinned job did not dispatch after legacy acknowledgement")
                time.sleep(.05)
            original=row(command(producer,f"WRKJOB JOB({legacy})"))
            verify("only newly pinned native job dispatches after reviewed legacy recovery",current["PID"] is not None and original["STATE"]=="Interrupted" and original["PID"] is None and original["SESSION_ID"] is None)
        if args.batch_lifecycle:
            before=run("docker","exec",name,"cat","/data/.scheduler/state.json")
            command(producer,"L400CRTCLS CLS(QSYS/UNUSEDCLS)")
            command(producer,"L400CRTJOBD JOBD(QSYS/UNUSEDDESC) CLS(QSYS/UNUSEDCLS) CURLIB(QSYS) INLLIBL(QSYS QGPL)")
            cls=row(command(producer,"L400DSPDEF OBJ(QSYS/UNUSEDCLS) OBJTYPE(*CLS)"))
            desc=row(command(producer,"L400DSPDEF OBJ(QSYS/UNUSEDDESC) OBJTYPE(*JOBD)"))
            remove_cls=f"L400DLTCLS CLS(QSYS/UNUSEDCLS) OBJID({cls['OBJID']}) DIGEST({cls['DIGEST']}) CONFIRM(*YES)"
            remove_desc=f"L400DLTJOBD JOBD(QSYS/UNUSEDDESC) OBJID({desc['OBJID']}) DIGEST({desc['DIGEST']}) CONFIRM(*YES)"
            foreign,_=client(65534)
            command(foreign,remove_desc,False)
            command(producer,remove_desc.replace("*YES","*NO"),False)
            command(producer,remove_desc.replace(desc["DIGEST"],"stale"),False)
            command(producer,remove_cls,False)
            command(producer,remove_desc)
            command(producer,remove_cls)
            retained=row(command(producer,"L400DSPDEF OBJ(QSYS/GOODDESC) OBJTYPE(*JOBD)"))
            command(producer,f"L400DLTJOBD JOBD(QSYS/GOODDESC) OBJID({retained['OBJID']}) DIGEST({retained['DIGEST']}) CONFIRM(*YES)",False)
            retained_cls=row(command(producer,"L400DSPDEF OBJ(QSYS/GOODCLS) OBJTYPE(*CLS)"))
            command(producer,f"L400DLTCLS CLS(QSYS/GOODCLS) OBJID({retained_cls['OBJID']}) DIGEST({retained_cls['DIGEST']}) CONFIRM(*YES)",False)
            verify("reviewed definition removal and denials preserve all durable job history",before==run("docker","exec",name,"cat","/data/.scheduler/state.json"))
            stop();start();producer,_=client(1001)
            command(producer,"L400DSPDEF OBJ(QSYS/UNUSEDDESC) OBJTYPE(*JOBD)",False)
            command(producer,"L400CRTCLS CLS(QSYS/UNUSEDCLS)")
            command(producer,"L400CRTJOBD JOBD(QSYS/UNUSEDDESC) CLS(QSYS/UNUSEDCLS) CURLIB(QSYS) INLLIBL(QSYS QGPL)")
            definition_new=row(command(producer,"L400DSPDEF OBJ(QSYS/UNUSEDDESC) OBJTYPE(*JOBD)"))
            verify("recreated definition receives fresh identity after journal recovery",definition_new["OBJID"]!=desc["OBJID"])
            command(producer,remove_desc,False)
        if args.batch_lifecycle:
            command(producer,"HLDJOBQ JOBQ(QBATCH)")
            command(producer,"L400CRTCLS CLS(QSYS/REVBASECLS) CPUSEC(1) MEMMB(64) TIMEOUT(1)")
            command(producer,"L400CRTJOBD JOBD(QSYS/REVBASEJD) CLS(QSYS/REVBASECLS) JOBPTY(40) CURLIB(QSYS) INLLIBL(QSYS QGPL)")
            prior_job=int(command(producer,"SBMJOB CMD(CALL PGM(QSYS/DEFPROBE)) JOBD(QSYS/REVBASEJD)")["message"].split()[1])
            cls_source=row(command(producer,"L400DSPDEF OBJ(QSYS/REVBASECLS) OBJTYPE(*CLS)"))
            desc_source=row(command(producer,"L400DSPDEF OBJ(QSYS/REVBASEJD) OBJTYPE(*JOBD)"))
            original_desc=run("docker","exec",name,"cat","/data/QSYS/REVBASEJD")
            before=run("docker","exec",name,"cat","/data/.scheduler/state.json")
            cls_revision=f"L400REVCLS FROMCLS(QSYS/REVBASECLS) CLS(QSYS/REVCLS) OBJID({cls_source['OBJID']}) DIGEST({cls_source['DIGEST']}) CONFIRM(*YES) CPUSEC(2) MEMMB(128) TIMEOUT(2)"
            foreign,_=client(65534)
            command(foreign,cls_revision,False)
            command(producer,cls_revision.replace("*YES","*NO"),False)
            command(producer,cls_revision.replace(cls_source["DIGEST"],"stale"),False)
            next_class=row(command(producer,cls_revision))
            command(producer,cls_revision,False)
            revised_cls=json.loads(command(producer,"L400DSPCLS CLS(QSYS/REVCLS)")["message"])
            verify("class revision keeps source ID/hash lineage with a fresh immutable identity",revised_cls["version"]==2 and revised_cls["previous"]["id"]==cls_source["OBJID"] and revised_cls["previous"]["digest"]==cls_source["DIGEST"] and next_class["OBJID"]!=cls_source["OBJID"])
            desc_revision=f"L400REVJOBD FROMJOBD(QSYS/REVBASEJD) JOBD(QSYS/REVJOBD) OBJID({desc_source['OBJID']}) DIGEST({desc_source['DIGEST']}) CONFIRM(*YES) CLS(QSYS/REVCLS) CLSID({next_class['OBJID']}) CLSDIGEST({next_class['DIGEST']}) JOBPTY(9)"
            command(producer,desc_revision.replace(next_class["DIGEST"],"stale"),False)
            command(producer,desc_revision.replace(f"CLSID({next_class['OBJID']})", ""),False)
            next_desc=row(command(producer,desc_revision))
            revised_desc=json.loads(command(producer,"L400DSPJOBD JOBD(QSYS/REVJOBD)")["message"])
            verify("JOBD revision captures reviewed class and ancestor without editing source",revised_desc["version"]==3 and revised_desc["previous"]["id"]==desc_source["OBJID"] and revised_desc["class"]["id"]==next_class["OBJID"] and revised_desc["priority"]==9 and original_desc==run("docker","exec",name,"cat","/data/QSYS/REVBASEJD"))
            verify("revision creation and rejection never refresh admitted policies",before==run("docker","exec",name,"cat","/data/.scheduler/state.json"))
            capture=json.loads(run("docker","exec","--user","1001:1001",name,"/opt/writer_operator_probe","/run/probe/runtime.sock","revision-f4","L400REVJOBD"))
            verify("native F4 revision form exposes source and conditional dependency reviews",capture["result"]=="passed" and capture["schema"]==expected_schema and len(capture["captures"])==2)
            for screen in capture["captures"]:
                directory=args.evidence.parent/"display";directory.mkdir(parents=True,exist_ok=True)
                (directory/f"revision-f4-{screen['width']}x{screen['height']}.json").write_text(json.dumps(screen)+"\n")
            verify("F4 revision cancel preserves scheduler bytes",before==run("docker","exec",name,"cat","/data/.scheduler/state.json"))
            fresh_job=int(command(producer,"SBMJOB CMD(CALL PGM(QSYS/DEFPROBE)) JOBD(QSYS/REVJOBD)")["message"].split()[1])
            stop();start();producer,_=client(1001)
            verify("revision identity and lineage survive service and catalog journal recovery",row(command(producer,"L400DSPDEF OBJ(QSYS/REVJOBD) OBJTYPE(*JOBD)"))["OBJID"]==next_desc["OBJID"])
            command(producer,"RLSJOBQ JOBQ(QBATCH)")
            for job_number,limit in [(prior_job,"CPU=1 AS=67108864"),(fresh_job,"CPU=2 AS=134217728")]:
                deadline=time.monotonic()+10
                while True:
                    producer.stdin.write(f"WRKJOB JOB({job_number})\n");producer.stdin.flush();status=row(response(producer))
                    if status["STATE"]=="Completed":break
                    if time.monotonic()>deadline:raise TimeoutError("revision native job did not settle")
                    time.sleep(.05)
                verify("native job keeps its admitted original or revised resource policy",limit in command(producer,f"DSPJOBLOG JOB({job_number})")["message"])
            command(producer,f"L400DLTJOBD JOBD(QSYS/REVBASEJD) OBJID({desc_source['OBJID']}) DIGEST({desc_source['DIGEST']}) CONFIRM(*YES)",False)
            command(producer,f"L400DLTJOBD JOBD(QSYS/REVJOBD) OBJID({next_desc['OBJID']}) DIGEST({next_desc['DIGEST']}) CONFIRM(*YES)",False)
            command(producer,"L400CRTCLS CLS(QSYS/ANCESTOR)")
            ancestor=row(command(producer,"L400DSPDEF OBJ(QSYS/ANCESTOR) OBJTYPE(*CLS)"))
            descendant=row(command(producer,f"L400REVCLS FROMCLS(QSYS/ANCESTOR) CLS(QSYS/DESCENDANT) OBJID({ancestor['OBJID']}) DIGEST({ancestor['DIGEST']}) CONFIRM(*YES)"))
            command(producer,f"L400DLTCLS CLS(QSYS/ANCESTOR) OBJID({ancestor['OBJID']}) DIGEST({ancestor['DIGEST']}) CONFIRM(*YES)",False)
            command(producer,f"L400DLTCLS CLS(QSYS/DESCENDANT) OBJID({descendant['OBJID']}) DIGEST({descendant['DIGEST']}) CONFIRM(*YES)")
            command(producer,f"L400DLTCLS CLS(QSYS/ANCESTOR) OBJID({ancestor['OBJID']}) DIGEST({ancestor['DIGEST']}) CONFIRM(*YES)")
        if args.batch_lifecycle:
            command(producer,"HLDJOBQ JOBQ(QBATCH)")
            sbs=row(command(producer,"L400DSPSBS SBS(QSYS/QBATCHSBS)"))
            def route_source(name,seq,cls,comparison="*ANY"):
                return f"L400CRTRTG RTG(QSYS/{name}) SBS(QSYS/QBATCHSBS) SBSID({sbs['OBJID']}) SEQ({seq}) CMPVAL({comparison}) CLS({cls['OBJ']}) CLSID({cls['OBJID']}) CLSDIGEST({cls['DIGEST']}) CONFIRM(*YES)"
            def route_submit():
                return int(command(producer,"SBMJOB CMD(CALL PGM(QSYS/DEFPROBE)) JOBD(QSYS/REVBASEJD) RTGDTA(DATA)")["message"].split()[1])
            before=run("docker","exec",name,"cat","/data/.scheduler/state.json")
            capture=json.loads(run("docker","exec","--user","1001:1001",name,"/opt/writer_operator_probe","/run/probe/runtime.sock","routing-f4","L400CRTRTG"))
            (args.evidence.parent/"display"/"routing-f4.json").write_text(json.dumps(capture,indent=2)+"\n")
            verify("native routing F4 exposes reviewed class/subsystem and cancel preserves scheduler",capture["result"]=="passed" and capture["schema"]==expected_schema and len(capture["captures"])==2 and before==run("docker","exec",name,"cat","/data/.scheduler/state.json"))
            baseline=row(command(producer,route_source("RTGOLD",20,cls_source,"DATA")))
            before=run("docker","exec",name,"cat","/data/.scheduler/state.json")
            no_match=command(producer,"SBMJOB CMD(CALL PGM(QSYS/DEFPROBE)) JOBD(QSYS/REVBASEJD) RTGDTA(data)",False)
            verify("native routing exact comparison is case sensitive with no implicit default",before==run("docker","exec",name,"cat","/data/.scheduler/state.json"))
            old_route_job=route_submit()
            original=json.loads(run("docker","exec",name,"cat","/data/.scheduler/state.json"))["jobs"][str(old_route_job)]
            administrator,_=client(0)
            for cls in ["REVBASECLS","REVCLS"]:
                command(producer,f"GRTOBJAUT OBJ(QSYS/{cls}) OBJTYPE(*CLS) USER(ROOT) AUT(*USE)")
            private=row(command(administrator,route_source("RTGNEW",1,next_class)))
            before=run("docker","exec",name,"cat","/data/.scheduler/state.json")
            private_denial=command(producer,"SBMJOB CMD(CALL PGM(QSYS/DEFPROBE)) JOBD(QSYS/REVBASEJD) RTGDTA(DATA)",False)
            verify("routing denial does not disclose private match existence",private_denial["message"]==no_match["message"])
            verify("private winning route denies without fallback to authorized later rule",before==run("docker","exec",name,"cat","/data/.scheduler/state.json"))
            command(administrator,"GRTOBJAUT OBJ(QSYS/RTGNEW) OBJTYPE(*RTGE) USER(COMPILEUSER) AUT(*USE)")
            new_route_job=route_submit()
            snapshot=json.loads(run("docker","exec",name,"cat","/data/.scheduler/state.json"))
            verify("routing changes only future admissions and preserves authenticated UID",snapshot["jobs"][str(old_route_job)]==original and snapshot["jobs"][str(new_route_job)]["policy"]["routing"]["rule"]["id"]==private["OBJID"] and snapshot["jobs"][str(new_route_job)]["context"]["uid"]==1001)
            command(producer,route_source("RTGDUP",20,cls_source),False)
            command(producer,"SBMJOB CMD(CALL PGM(QSYS/DEFPROBE)) RTGDTA(DATA)",False)
            stop();start();producer,_=client(1001);administrator,_=client(0)
            recovered=json.loads(run("docker","exec",name,"cat","/data/.scheduler/state.json"))
            verify("restart preserves original routing admissions without reselection",recovered["version"]==expected_scheduler_schema and recovered["jobs"][str(old_route_job)]==snapshot["jobs"][str(old_route_job)] and recovered["jobs"][str(new_route_job)]==snapshot["jobs"][str(new_route_job)])
            command(producer,"RLSJOBQ JOBQ(QBATCH)")
            for number,limit in [(old_route_job,"CPU=1 AS=67108864"),(new_route_job,"CPU=2 AS=134217728")]:
                deadline=time.monotonic()+10
                while True:
                    producer.stdin.write(f"WRKJOB JOB({number})\n");producer.stdin.flush();status=row(response(producer))
                    if status["STATE"]=="Completed":break
                    if time.monotonic()>deadline:raise TimeoutError("routed job did not complete")
                    time.sleep(.05)
                verify("native CALL enforces captured routing class resource limits",limit in command(producer,f"DSPJOBLOG JOB({number})")["message"])
            command(producer,"HLDJOBQ JOBQ(QBATCH)")
            revoked=route_submit()
            command(administrator,"RVKOBJAUT OBJ(QSYS/RTGNEW) OBJTYPE(*RTGE) USER(COMPILEUSER) AUT(*ALL)")
            before=run("docker","exec",name,"cat","/data/.scheduler/state.json")
            command(producer,"SBMJOB CMD(CALL PGM(QSYS/DEFPROBE)) JOBD(QSYS/REVBASEJD) RTGDTA(DATA)",False)
            verify("revoked selected routing authority denies new admission atomically",before==run("docker","exec",name,"cat","/data/.scheduler/state.json"))
            stop();start();producer,_=client(1001);administrator,_=client(0)
            command(producer,"RLSJOBQ JOBQ(QBATCH)")
            deadline=time.monotonic()+10
            while True:
                producer.stdin.write(f"WRKJOB JOB({revoked})\n");producer.stdin.flush();status=row(response(producer))
                if status["STATE"]=="Failed":break
                if time.monotonic()>deadline:raise TimeoutError("revoked route dispatched or failed to settle")
                time.sleep(.05)
            verify("recovered job revalidates revoked route before CALL without fallback",status["PID"] is None and status["SESSION_ID"] is None)
            command(administrator,"GRTOBJAUT OBJ(QSYS/RTGNEW) OBJTYPE(*RTGE) USER(COMPILEUSER) AUT(*USE)")
            command(administrator,f"L400DLTRTG RTG(QSYS/RTGNEW) OBJID({private['OBJID']}) DIGEST({private['DIGEST']}) CONFIRM(*YES)",False)
            for cmd in [f"DLTOBJ OBJ(QSYS/RTGOLD) OBJTYPE(*RTGE) OBJID({baseline['OBJID']}) CONFIRM(*YES)",f"RNMOBJ OBJ(QSYS/RTGOLD) OBJTYPE(*RTGE) OBJID({baseline['OBJID']}) NEWNAME(MOVED)",f"CPYOBJ OBJ(QSYS/RTGOLD) OBJTYPE(*RTGE) OBJID({baseline['OBJID']}) TOOBJ(QGPL/COPY)"]:
                command(producer,cmd,False)
            verify("generic mutations retain the exact routing object identity",row(command(producer,"L400DSPRTG RTG(QSYS/RTGOLD)"))["OBJID"]==baseline["OBJID"])
            unused=row(command(producer,route_source("RTGUNUSED",100,cls_source)))
            command(producer,f"L400DLTRTG RTG(QSYS/RTGUNUSED) OBJID({unused['OBJID']}) DIGEST({unused['DIGEST']}) CONFIRM(*YES)")
            replacement=row(command(producer,route_source("RTGUNUSED",100,cls_source)))
            verify("reviewed unused route recreates with fresh identity",replacement["OBJID"]!=unused["OBJID"])
            command(producer,f"L400DLTRTG RTG(QSYS/RTGUNUSED) OBJID({unused['OBJID']}) DIGEST({unused['DIGEST']}) CONFIRM(*YES)",False)
            command(producer,f"L400DLTRTG RTG(QSYS/RTGUNUSED) OBJID({replacement['OBJID']}) DIGEST({replacement['DIGEST']}) CONFIRM(*YES)")
        if args.batch_lifecycle:
            command(producer,"HLDJOBQ JOBQ(QBATCH)")
            details=command(producer,"L400DSPSBS SBS(QSYS/QBATCHSBS)")
            sid=row(details)["OBJID"];qid=details["tables"][1]["rows"][0][1]
            def budget(scope,obj,id,value):
                return f"L400CHGBUD SCOPE({scope}) OBJ(QSYS/{obj}) OBJID({id}) ASMB({value}) CONFIRM(*YES)"
            def budget_view(scope,obj,id):
                return row(command(producer,f"L400DSPBUD SCOPE({scope}) OBJ(QSYS/{obj}) OBJID({id})"))
            command(producer,"CHGJOBQ JOBQ(QBATCH) MAXACT(4)")
            command(producer,"CHGSBSD SBS(QBATCHSBS) MAXACT(4)")
            command(producer,"L400CRTCLS CLS(QSYS/BUDCLS) CPUSEC(1) MEMMB(64) TIMEOUT(10)")
            command(producer,"L400CRTJOBD JOBD(QSYS/BUDJD) CLS(QSYS/BUDCLS) CURLIB(QSYS) INLLIBL(QSYS QGPL)")
            before=run("docker","exec",name,"cat","/data/.scheduler/state.json")
            capture=json.loads(run("docker","exec","--user","1001:1001",name,"/opt/writer_operator_probe","/run/probe/runtime.sock","budget-f4","L400CHGBUD"))
            (args.evidence.parent/"display"/"budget-f4.json").write_text(json.dumps(capture,indent=2)+"\n")
            verify("budget F4 exposes explicit scope identity declared AS and confirmation without mutation",capture["schema"]==expected_schema and len(capture["captures"])==2 and before==run("docker","exec",name,"cat","/data/.scheduler/state.json"))
            command(producer,budget("*JOBQ","QBATCH",qid,"64"))
            command(producer,budget("*SBS","QBATCHSBS",sid,"64"))
            before=run("docker","exec",name,"cat","/data/.scheduler/state.json")
            foreign,_=client(65534)
            command(foreign,f"L400DSPBUD SCOPE(*JOBQ) OBJ(QSYS/QBATCH) OBJID({qid})",False)
            command(foreign,budget("*JOBQ","QBATCH",qid,"128"),False)
            command(producer,budget("*JOBQ","QBATCH","stale","128"),False)
            command(producer,budget("*JOBQ","QBATCH",qid,"128").replace("*YES","*NO"),False)
            command(producer,"SBMJOB CMD(CALL PGM(QSYS/DEFPROBE))",False)
            command(producer,"SBMJOB CMD(CALL PGM(QSYS/DEFPROBE)) JOBD(QSYS/REVBASEJD) RTGDTA(DATA)",False)
            verify("resource denials preserve snapshot sequence and routed effective cost without fallback",before==run("docker","exec",name,"cat","/data/.scheduler/state.json"))
            first=int(command(producer,"SBMJOB CMD(CALL PGM(QSYS/DEFPROBE) PARM('sleep')) JOBD(QSYS/BUDJD)")["message"].split()[1])
            second=int(command(producer,"SBMJOB CMD(CALL PGM(QSYS/DEFPROBE) PARM('sleep')) JOBD(QSYS/BUDJD)")["message"].split()[1])
            saved=json.loads(run("docker","exec",name,"cat","/data/.scheduler/state.json"))
            stop();start();producer,_=client(1001)
            recovered=json.loads(run("docker","exec",name,"cat","/data/.scheduler/state.json"))
            verify("budget recovery preserves declarations routing and original pending policies",recovered["version"]==expected_scheduler_schema and recovered["resources"]==saved["resources"] and recovered["jobs"][str(first)]==saved["jobs"][str(first)] and recovered["jobs"][str(second)]==saved["jobs"][str(second)])
            command(producer,"RLSJOBQ JOBQ(QBATCH)")
            deadline=time.monotonic()+10
            while True:
                producer.stdin.write(f"WRKJOB JOB({first})\n");producer.stdin.flush();status=row(response(producer))
                if status["STATE"]=="Running":break
                if time.monotonic()>deadline:raise TimeoutError("budgeted first job did not start")
                time.sleep(.02)
            verify("aggregate budget serializes jobs despite four queue and subsystem slots",row(command(producer,f"WRKJOB JOB({second})"))["STATE"]=="Queued" and budget_view("*JOBQ","QBATCH",qid)["RESERVED_ASMB"]=="64")
            command(producer,f"HLDJOB JOB({first})")
            verify("held live job retains declared reservation and exposes declared-only scope",budget_view("*SBS","QBATCHSBS",sid)["RESERVED_ASMB"]=="64" and budget_view("*JOBQ","QBATCH",qid)["KIND"]=="DECLARED_CLASS_AS_ONLY")
            command(producer,budget("*JOBQ","QBATCH",qid,"128"))
            verify("subsystem ceiling still blocks a job after queue ceiling grows",row(command(producer,f"WRKJOB JOB({second})"))["STATE"]=="Queued")
            command(producer,budget("*SBS","QBATCHSBS",sid,"128"))
            deadline=time.monotonic()+10
            while True:
                producer.stdin.write(f"WRKJOB JOB({second})\n");producer.stdin.flush();status=row(response(producer))
                if status["STATE"]=="Running":break
                if time.monotonic()>deadline:raise TimeoutError("expanded budget did not admit second job")
                time.sleep(.02)
            verify("expanded budget admits next captured policy without refreshing either job",budget_view("*JOBQ","QBATCH",qid)["RESERVED_ASMB"]=="128" and json.loads(run("docker","exec",name,"cat","/data/.scheduler/state.json"))["jobs"][str(first)]["policy"]==saved["jobs"][str(first)]["policy"])
            command(producer,budget("*JOBQ","QBATCH",qid,"64"),False)
            command(producer,f"RLSJOB JOB({first})")
            for number in [first,second]:
                deadline=time.monotonic()+12
                while True:
                    producer.stdin.write(f"WRKJOB JOB({number})\n");producer.stdin.flush();status=row(response(producer))
                    if status["STATE"]=="Completed":break
                    if time.monotonic()>deadline:raise TimeoutError("budgeted job failed to complete")
                    time.sleep(.05)
            verify("completed jobs release declared reservations without deleting history",budget_view("*SBS","QBATCHSBS",sid)["RESERVED_ASMB"]=="0")
            command(producer,budget("*JOBQ","QBATCH",qid,"*NONE"))
            command(producer,budget("*SBS","QBATCHSBS",sid,"*NONE"))
            verify("confirmed budget removal is explicit and leaves captured policies intact",budget_view("*JOBQ","QBATCH",qid)["ASMB"] is None)
        if args.batch_lifecycle:
            command(producer,"HLDJOBQ JOBQ(QBATCH)")
            before=run("docker","exec",name,"cat","/data/.scheduler/state.json")
            capture=json.loads(run("docker","exec","--user","1001:1001",name,"/opt/writer_operator_probe","/run/probe/runtime.sock","calendar-f4","SBMJOB"))
            (args.evidence.parent/"display"/"calendar-f4.json").write_text(json.dumps(capture,indent=2)+"\n")
            verify("calendar F4 exposes explicit occurrence zone fold missed grace and cancellation",capture["schema"]==expected_schema and len(capture["captures"])==2 and before==run("docker","exec",name,"cat","/data/.scheduler/state.json"))
            def timed(at,zone="Etc/UTC",missed="*RUNONCE",fold="*REJECT",grace=0,route=False):
                base="SBMJOB CMD(CALL PGM(QSYS/DEFPROBE)) JOBD(QSYS/REVBASEJD) RTGDTA(DATA)" if route else "SBMJOB CMD(CALL PGM(QSYS/DEFPROBE)) JOBD(QSYS/BUDJD)"
                return f"{base} AT({at}) TIMEZONE({zone}) FOLD({fold}) MISSED({missed}) GRACE({grace})"
            for line in [timed("2026-03-08T02:30:00","America/New_York"),timed("2026-11-01T01:30:00","America/New_York"),timed("2026-02-29T00:00:00"),timed("2030-01-01T00:00:00","../UTC"),timed("2030-01-01T00:00:00",grace=86401),"SBMJOB CMD(CALL PGM(QSYS/DEFPROBE)) AT(2030-01-01T00:00:00)",timed("2030-01-01T00:00:00")+" NOW(1)"]:
                command(producer,line,False)
            verify("calendar invalid gaps ambiguity dates traversal partial and clock overrides are atomic",before==run("docker","exec",name,"cat","/data/.scheduler/state.json"))
            first=int(command(producer,timed("2026-11-01T01:30:00","America/New_York",fold="*FIRST"))["message"].split()[1])
            last=int(command(producer,timed("2026-11-01T01:30:00","America/New_York",fold="*LAST"))["message"].split()[1])
            a=row(command(producer,f"WRKJOB JOB({first})"));z=row(command(producer,f"WRKJOB JOB({last})"))
            verify("native reviewed fall fold captures distinct exact UTC offsets and timezone digest",int(z["DUE_UTC"])-int(a["DUE_UTC"])==3600 and a["OFFSET_SECONDS"]=="-14400" and z["OFFSET_SECONDS"]=="-18000" and len(a["TZ_DIGEST"])==64 and a["TZ_DIGEST"]==z["TZ_DIGEST"])
            ar=int(command(producer,timed("2030-01-01T00:00:00","America/Argentina/Buenos_Aires"))["message"].split()[1])
            verify("native fixed-footer zone supports explicit future offset",row(command(producer,f"WRKJOB JOB({ar})"))["OFFSET_SECONDS"]=="-10800")
            for number in [first,last,ar]:command(producer,f"ENDJOB JOB({number})")
            future=int(command(producer,timed("2030-01-01T00:00:00"))["message"].split()[1])
            runonce=int(command(producer,timed("2000-01-01T00:00:00"))["message"].split()[1])
            skipped=int(command(producer,timed("2000-01-01T00:00:00",missed="*SKIP"))["message"].split()[1])
            deadline=time.monotonic()+10
            while True:
                status=row(command(producer,f"WRKJOB JOB({skipped})"))
                if status["RESULT"]=="Missed":break
                if time.monotonic()>deadline:raise TimeoutError("missed calendar occurrence did not persist skip")
                time.sleep(.02)
            verify("native skipped occurrence persists explicit missed result without process or session",status["STATE"]=="Cancelled" and status["PID"] is None and status["SESSION_ID"] is None)
            saved=json.loads(run("docker","exec",name,"cat","/data/.scheduler/state.json"))
            foreign,_=client(65534)
            command(foreign,f"WRKJOB JOB({future})",False)
            stop();start();producer,_=client(1001)
            recovered=json.loads(run("docker","exec",name,"cat","/data/.scheduler/state.json"))
            verify("calendar restart preserves captured original policies bindings zones and outcomes",recovered["version"]==expected_scheduler_schema and all(recovered["jobs"][str(n)]==saved["jobs"][str(n)] for n in [future,runonce,skipped]))
            command(producer,"RLSJOBQ JOBQ(QBATCH)")
            deadline=time.monotonic()+12
            while True:
                status=row(command(producer,f"WRKJOB JOB({runonce})"))
                if status["STATE"]=="Completed":break
                if time.monotonic()>deadline:raise TimeoutError("late run-once occurrence did not complete")
                time.sleep(.05)
            verify("native late RUNONCE dispatch completes while future occurrence remains pending",row(command(producer,f"WRKJOB JOB({future})"))["STATE"]=="Queued")
            stop();start();producer,_=client(1001)
            verify("completed run-once and missed occurrences never replay after restart",row(command(producer,f"WRKJOB JOB({runonce})"))["STATE"]=="Completed" and row(command(producer,f"WRKJOB JOB({skipped})"))["RESULT"]=="Missed")
            command(producer,f"ENDJOB JOB({future})")
            command(producer,"HLDJOBQ JOBQ(QBATCH)")
            administrator,_=client(0)
            command(administrator,"GRTOBJAUT OBJ(QSYS/RTGNEW) OBJTYPE(*RTGE) USER(COMPILEUSER) AUT(*USE)")
            revoked=int(command(producer,timed("2000-01-01T00:00:00",route=True))["message"].split()[1])
            original=json.loads(run("docker","exec",name,"cat","/data/.scheduler/state.json"))["jobs"][str(revoked)]
            command(administrator,"RVKOBJAUT OBJ(QSYS/RTGNEW) OBJTYPE(*RTGE) USER(COMPILEUSER) AUT(*ALL)")
            command(producer,"RLSJOBQ JOBQ(QBATCH)")
            deadline=time.monotonic()+10
            while True:
                status=row(command(producer,f"WRKJOB JOB({revoked})"))
                if status["STATE"]=="Failed":break
                if time.monotonic()>deadline:raise TimeoutError("timed revoked routing job did not fail closed")
                time.sleep(.02)
            final=json.loads(run("docker","exec",name,"cat","/data/.scheduler/state.json"))["jobs"][str(revoked)]
            verify("calendar due dispatch revalidates revoked route before CALL preserving original admission",status["PID"] is None and status["SESSION_ID"] is None and final["policy"]==original["policy"] and final["occurrence"]==original["occurrence"])
        if args.batch_lifecycle:
            command(producer,"HLDJOBQ JOBQ(QBATCH)")
            before=run("docker","exec",name,"cat","/data/.scheduler/state.json")
            for line in [timed("2026-03-07T02:30:00","America/New_York")+" REPEAT(*DAILY) COUNT(3)",timed("2026-10-31T01:30:00","America/New_York")+" REPEAT(*DAILY) COUNT(3)",timed("2030-01-01T00:00:00")+" COUNT(3)",timed("2030-01-01T00:00:00")+" REPEAT(*DAILY) COUNT(1)",timed("2030-01-01T00:00:00")+" REPEAT(*DAILY) COUNT(33)"]:
                command(producer,line,False)
            verify("daily gap ambiguous future member partial parameters and count reject complete admission atomically",before==run("docker","exec",name,"cat","/data/.scheduler/state.json"))
            def series(at,zone="Etc/UTC",missed="*RUNONCE",fold="*REJECT",route=False,sleep=False):
                line=timed(at,zone,missed,fold,route=route)+" REPEAT(*DAILY) COUNT(3)"
                if sleep:line=line.replace("PGM(QSYS/DEFPROBE))","PGM(QSYS/DEFPROBE) PARM('sleep'))")
                first=int(command(producer,line)["message"].split()[1]);return list(range(first,first+3))
            spring=series("2026-03-07T03:30:00","America/New_York")
            rows=[row(command(producer,f"WRKJOB JOB({n})")) for n in spring]
            verify("native daily civil DST preserves wall time with23-hour interval and complete ordinal ledger",int(rows[1]["DUE_UTC"])-int(rows[0]["DUE_UTC"])==23*3600 and all(x["SERIES_ID"]==str(spring[0]) and x["ORDINAL"]==str(i+1) and x["COUNT"]=="3" and x["LOCAL_AT"].endswith("T03:30:00") for i,x in enumerate(rows)))
            early=series("2026-10-31T01:30:00","America/New_York",fold="*FIRST")
            late=series("2026-10-31T01:30:00","America/New_York",fold="*LAST")
            verify("native recurring fold review captures one UTC per day rather than duplicating repeated hour",int(row(command(producer,f"WRKJOB JOB({late[1]})"))["DUE_UTC"])-int(row(command(producer,f"WRKJOB JOB({early[1]})"))["DUE_UTC"])==3600)
            for number in spring+early+late:command(producer,f"ENDJOB JOB({number})")
            future=series("2030-01-01T00:00:00")
            skipped=series("2000-01-01T00:00:00",missed="*SKIP")
            deadline=time.monotonic()+10
            while True:
                skipped_rows=[row(command(producer,f"WRKJOB JOB({n})")) for n in skipped]
                if all(x["RESULT"]=="Missed" for x in skipped_rows):break
                if time.monotonic()>deadline:raise TimeoutError("recurring skipped members did not settle")
                time.sleep(.02)
            verify("all omitted recurring members persist Missed without PID or session and retain ledger",all(x["PID"] is None and x["SESSION_ID"] is None and x["SERIES_ID"]==str(skipped[0]) for x in skipped_rows))
            # Use existing reviewed budget IDs and captured64-MiB class, despite4 slots.
            command(producer,budget("*JOBQ","QBATCH",qid,"64"))
            command(producer,budget("*SBS","QBATCHSBS",sid,"64"))
            running=series("2000-01-01T00:00:00",sleep=True)
            saved=json.loads(run("docker","exec",name,"cat","/data/.scheduler/state.json"))
            stop();start();producer,_=client(1001)
            recovered=json.loads(run("docker","exec",name,"cat","/data/.scheduler/state.json"))
            verify("restart preserves entire recurring ledger and all original admissions without expansion",recovered["version"]==expected_scheduler_schema and recovered["next_number"]==saved["next_number"] and all(recovered["jobs"][str(n)]==saved["jobs"][str(n)] for n in future+skipped+running))
            command(producer,"RLSJOBQ JOBQ(QBATCH)")
            deadline=time.monotonic()+10
            while True:
                status=row(command(producer,f"WRKJOB JOB({running[0]})"))
                if status["STATE"]=="Running":break
                if time.monotonic()>deadline:raise TimeoutError("recurring first member did not start")
                time.sleep(.02)
            command(producer,f"HLDJOB JOB({running[0]})")
            verify("live held recurring member retains budget and prevents both later members starting",all(row(command(producer,f"WRKJOB JOB({n})"))["STATE"]=="Queued" for n in running[1:]) and budget_view("*JOBQ","QBATCH",qid)["RESERVED_ASMB"]=="64")
            command(producer,f"RLSJOB JOB({running[0]})")
            deadline=time.monotonic()+25
            while True:
                statuses=[row(command(producer,f"WRKJOB JOB({n})")) for n in running]
                if all(x["STATE"]=="Completed" for x in statuses):break
                if time.monotonic()>deadline:raise TimeoutError("budgeted recurring members failed to complete")
                time.sleep(.1)
            completed=json.loads(run("docker","exec",name,"cat","/data/.scheduler/state.json"))
            verify("recurring RUNONCE completes each original member once with distinct worker sessions",len({x["SESSION_ID"] for x in statuses})==3 and all(completed["jobs"][str(n)]["policy"]==saved["jobs"][str(n)]["policy"] for n in running))
            stop();start();producer,_=client(1001)
            verify("repeated restart adds no occurrence and preserves missed completed and future members",json.loads(run("docker","exec",name,"cat","/data/.scheduler/state.json"))["next_number"]==saved["next_number"] and all(row(command(producer,f"WRKJOB JOB({n})"))["STATE"]=="Completed" for n in running) and all(row(command(producer,f"WRKJOB JOB({n})"))["STATE"]=="Queued" for n in future))
            for number in future:command(producer,f"ENDJOB JOB({number})")
            command(producer,"HLDJOBQ JOBQ(QBATCH)")
            administrator,_=client(0)
            command(producer,budget("*JOBQ","QBATCH",qid,"128"));command(producer,budget("*SBS","QBATCHSBS",sid,"128"))
            command(administrator,"GRTOBJAUT OBJ(QSYS/RTGNEW) OBJTYPE(*RTGE) USER(COMPILEUSER) AUT(*USE)")
            revoked=series("2000-01-01T00:00:00",route=True)
            captured=json.loads(run("docker","exec",name,"cat","/data/.scheduler/state.json"))
            command(administrator,"RVKOBJAUT OBJ(QSYS/RTGNEW) OBJTYPE(*RTGE) USER(COMPILEUSER) AUT(*ALL)")
            command(producer,"RLSJOBQ JOBQ(QBATCH)")
            deadline=time.monotonic()+10
            while True:
                statuses=[row(command(producer,f"WRKJOB JOB({n})")) for n in revoked]
                if all(x["STATE"]=="Failed" for x in statuses):break
                if time.monotonic()>deadline:raise TimeoutError("revoked recurring routing did not fail closed")
                time.sleep(.02)
            final=json.loads(run("docker","exec",name,"cat","/data/.scheduler/state.json"))
            verify("every recurring member revalidates revoked routing before CALL without refresh or fallback",all(x["PID"] is None and x["SESSION_ID"] is None for x in statuses) and all(final["jobs"][str(n)]["policy"]==captured["jobs"][str(n)]["policy"] and final["jobs"][str(n)]["series"]==captured["jobs"][str(n)]["series"] for n in revoked))
            command(producer,budget("*JOBQ","QBATCH",qid,"*NONE"));command(producer,budget("*SBS","QBATCHSBS",sid,"*NONE"))
        if args.batch_lifecycle:
            command(producer,"HLDJOBQ JOBQ(QBATCH)")
            controlled=series("2030-01-01T00:00:00")
            def review_series(actor=None):
                if actor is None:actor=producer
                return row(command(actor,f"L400DSPSER SERIES({controlled[0]})"))
            def ctl(token,action,actor=None,confirm="*YES",expected=True):
                if actor is None:actor=producer
                return command(actor,f"L400CTLSER SERIES({controlled[0]}) ACTION({action}) REVIEW({token}) CONFIRM({confirm})",expected)
            def state():return json.loads(run("docker","exec",name,"cat","/data/.scheduler/state.json"))
            saved=state();review=review_series()
            verify("authorized series review contains complete pending count and exact token",review["COUNT"]=="3" and review["PENDING"]=="3" and review["CONTROLLABLE"]=="true" and len(review["REVIEW"])==64)
            before=run("docker","exec",name,"cat","/data/.scheduler/state.json")
            capture=json.loads(run("docker","exec","--user","1001:1001",name,"/opt/writer_operator_probe","/run/probe/runtime.sock","series-f4","L400CTLSER"))
            (args.evidence.parent/"display"/"series-f4.json").write_text(json.dumps(capture,indent=2)+"\n")
            verify("series F4 renders review action confirmation at both widths and cancel has no effect",capture["schema"]==expected_schema and len(capture["captures"])==2 and before==run("docker","exec",name,"cat","/data/.scheduler/state.json"))
            ctl(review["REVIEW"],"*HOLD",confirm="*NO",expected=False)
            ctl(review["REVIEW"],"*PURGE",expected=False)
            command(producer,f"L400DSPSER SERIES({controlled[1]})",False)
            command(producer,f"L400CTLSER SERIES({controlled[0]}) ACTION(*HOLD) REVIEW({review['REVIEW']}) CONFIRM(*YES) USER(ROOT)",False)
            verify("unconfirmed unsupported and non-origin series operations do not write",before==run("docker","exec",name,"cat","/data/.scheduler/state.json"))
            command(producer,f"HLDJOB JOB({controlled[1]})")
            ctl(review["REVIEW"],"*CANCEL",expected=False)
            ctl(review_series()["REVIEW"],"*HOLD")
            held=state()
            verify("reviewed HOLD changes every pending member atomically without modifying captured admission",all(held["jobs"][str(n)]["state"]=="Held" and {k:v for k,v in held["jobs"][str(n)].items() if k not in ["state","result"]}=={k:v for k,v in saved["jobs"][str(n)].items() if k not in ["state","result"]} for n in controlled))
            token=review_series()["REVIEW"]
            stop();start();producer,_=client(1001);administrator,_=client(0);foreign,_=client(65534)
            verify("restart preserves pending-only series review without expansion",review_series()["REVIEW"]==token and state()["next_number"]==saved["next_number"])
            for obj,kind in [("QBATCH","*JOBQ"),("QBATCHSBS","*SBSD")]:
                command(administrator,f"GRTOBJAUT OBJ(QSYS/{obj}) OBJTYPE({kind}) USER(NOBODY) AUT(*ALL)")
            token=review_series(foreign)["REVIEW"]
            command(administrator,"RVKOBJAUT OBJ(QSYS/QBATCHSBS) OBJTYPE(*SBSD) USER(NOBODY) AUT(*ALL)")
            before=run("docker","exec",name,"cat","/data/.scheduler/state.json")
            command(foreign,f"L400DSPSER SERIES({controlled[0]})",False)
            ctl(token,"*RELEASE",actor=foreign,expected=False)
            verify("confirmed subsystem authority revocation invalidates view and control even with reviewed token",before==run("docker","exec",name,"cat","/data/.scheduler/state.json"))
            command(administrator,"GRTOBJAUT OBJ(QSYS/QBATCHSBS) OBJTYPE(*SBSD) USER(NOBODY) AUT(*ALL)")
            token=review_series(foreign)["REVIEW"]
            command(administrator,"RVKOBJAUT OBJ(QSYS/QBATCH) OBJTYPE(*JOBQ) USER(NOBODY) AUT(*ALL)")
            command(foreign,f"L400DSPSER SERIES({controlled[0]})",False)
            ctl(token,"*CANCEL",actor=foreign,expected=False)
            verify("queue authority revocation also denies private aggregate and mutation",before==run("docker","exec",name,"cat","/data/.scheduler/state.json"))
            ctl(review_series()["REVIEW"],"*RELEASE")
            ctl(review["REVIEW"],"*CANCEL",expected=False)
            command(producer,f"ENDJOB JOB({controlled[0]})")
            terminal=state()["jobs"][str(controlled[0])]
            ctl(review_series()["REVIEW"],"*CANCEL")
            cancelled=state()
            verify("CANCEL preserves existing terminal history and original ledger sequence",cancelled["jobs"][str(controlled[0])]==terminal and cancelled["next_number"]==saved["next_number"] and all(cancelled["jobs"][str(n)]["state"]=="Cancelled" and cancelled["jobs"][str(n)]["series"]==saved["jobs"][str(n)]["series"] for n in controlled))
            ctl(review_series()["REVIEW"],"*RELEASE",expected=False)
            stop();start();producer,_=client(1001)
            verify("cancelled series stays terminal on recovery without new members or sessions",state()["next_number"]==saved["next_number"] and all(state()["jobs"][str(n)]==cancelled["jobs"][str(n)] for n in controlled))
            command(producer,"RLSJOBQ JOBQ(QBATCH)")
        if args.batch_lifecycle:
            command(producer,"HLDJOBQ JOBQ(QBATCH)")
            saved=state()
            assert all(j.get("series",{}).get("cadence","Daily")=="Daily" for j in saved["jobs"].values())
            old_token=row(command(producer,f"L400DSPSER SERIES({controlled[0]})"))["REVIEW"]
            legacy=json.loads(json.dumps(saved));legacy["version"]=8
            for j in legacy["jobs"].values():
                if "series" in j:j["series"].pop("cadence",None)
            stop()
            subprocess.run(["docker","exec","-i",name,"sh","-c","cat > /data/.scheduler/state.json"],input=json.dumps(legacy),text=True,capture_output=True,check=True,timeout=30)
            start();producer,_=client(1001);administrator,_=client(0)
            verify("native v8 daily ledger migration preserves complete admission resources history and job sequence",state()==saved and row(command(producer,f"L400DSPSER SERIES({controlled[0]})"))["REVIEW"]!=old_token)
            def weekly(at,zone="Etc/UTC",missed="*RUNONCE",fold="*REJECT",route=False):
                line=timed(at,zone,missed,fold,route=route)+" REPEAT(*WEEKLY) COUNT(3)"
                first=int(command(producer,line)["message"].split()[1]);return list(range(first,first+3))
            before=run("docker","exec",name,"cat","/data/.scheduler/state.json")
            for line in [timed("2026-03-01T02:30:00","America/New_York")+" REPEAT(*WEEKLY) COUNT(3)",timed("2026-10-25T01:30:00","America/New_York")+" REPEAT(*WEEKLY) COUNT(3)",timed("2030-01-01T00:00:00")+" REPEAT(*MONTHLY) COUNT(3)"]:
                command(producer,line,False)
            verify("weekly future DST gap ambiguity and unsupported cadence reject whole admission without sequence changes",before==run("docker","exec",name,"cat","/data/.scheduler/state.json"))
            civil=weekly("2026-03-01T03:30:00","America/New_York")
            statuses=[row(command(producer,f"WRKJOB JOB({n})")) for n in civil]
            verify("native weekly recurrence retains weekday wall time and167-hour DST interval",int(statuses[1]["DUE_UTC"])-int(statuses[0]["DUE_UTC"])==7*86400-3600 and statuses[1]["LOCAL_AT"]=="2026-03-08T03:30:00" and all(x["CADENCE"]=="*WEEKLY" for x in statuses))
            reviewed=row(command(producer,f"L400DSPSER SERIES({civil[0]})"))
            command(producer,f"L400CTLSER SERIES({civil[0]}) ACTION(*CANCEL) REVIEW({reviewed['REVIEW']}) CONFIRM(*YES)")
            skipped=weekly("2000-01-01T00:00:00",missed="*SKIP")
            deadline=time.monotonic()+10
            while True:
                statuses=[row(command(producer,f"WRKJOB JOB({n})")) for n in skipped]
                if all(x["STATE"]=="Cancelled" for x in statuses):break
                if time.monotonic()>deadline:raise TimeoutError("weekly SKIP did not persist every missed member")
                time.sleep(.02)
            verify("weekly SKIP preserves every original ordinal without process or session",all(x["RESULT"]=="Missed" and x["PID"] is None and x["SESSION_ID"] is None and x["CADENCE"]=="*WEEKLY" for x in statuses))
            launched=weekly("2000-01-01T00:00:00")
            saved=state();stop();start();producer,_=client(1001)
            verify("restart preserves weekly UTC cadence admission and full ledger without expansion",state()==saved)
            command(producer,"RLSJOBQ JOBQ(QBATCH)")
            deadline=time.monotonic()+15
            while True:
                statuses=[row(command(producer,f"WRKJOB JOB({n})")) for n in launched]
                if all(x["STATE"]=="Completed" for x in statuses):break
                if time.monotonic()>deadline:raise TimeoutError("weekly RUNONCE did not complete every member")
                time.sleep(.02)
            verify("weekly RUNONCE dispatches every original occurrence with distinct authenticated sessions",len({x["SESSION_ID"] for x in statuses})==3 and all(x["USER"]=="COMPILEUSER" and x["CADENCE"]=="*WEEKLY" for x in statuses))
            completed=state();stop();start();producer,_=client(1001);administrator,_=client(0)
            verify("completed weekly ledger survives repeated restart without replay or new job number",state()==completed)
            command(producer,"HLDJOBQ JOBQ(QBATCH)")
            command(administrator,"GRTOBJAUT OBJ(QSYS/RTGNEW) OBJTYPE(*RTGE) USER(COMPILEUSER) AUT(*USE)")
            revoked=weekly("2000-01-01T00:00:00",route=True)
            command(administrator,"RVKOBJAUT OBJ(QSYS/RTGNEW) OBJTYPE(*RTGE) USER(COMPILEUSER) AUT(*ALL)")
            for action in ["*HOLD","*RELEASE"]:
                reviewed=row(command(producer,f"L400DSPSER SERIES({revoked[0]})"))
                command(producer,f"L400CTLSER SERIES({revoked[0]}) ACTION({action}) REVIEW({reviewed['REVIEW']}) CONFIRM(*YES)")
            captured=state();command(producer,"RLSJOBQ JOBQ(QBATCH)")
            deadline=time.monotonic()+10
            while True:
                statuses=[row(command(producer,f"WRKJOB JOB({n})")) for n in revoked]
                if all(x["STATE"]=="Failed" for x in statuses):break
                if time.monotonic()>deadline:raise TimeoutError("revoked weekly routing did not deny every member")
                time.sleep(.02)
            final=state()
            verify("weekly RELEASE retains original routing and current revocation denies every CALL",all(x["PID"] is None and x["SESSION_ID"] is None for x in statuses) and all(final["jobs"][str(n)]["policy"]==captured["jobs"][str(n)]["policy"] and final["jobs"][str(n)]["series"]==captured["jobs"][str(n)]["series"] for n in revoked))
            command(producer,"HLDJOBQ JOBQ(QBATCH)")
            before=state()
            for line in [timed("2030-01-01T00:00:00")+" REPEAT(*DAILY) COUNT(*UNBOUNDED)",timed("2030-01-01T00:00:00")+" REPEAT(*DAILY) COUNT(*UNBOUNDED) WINDOW(33)",timed("2030-01-01T00:00:00")+" REPEAT(*DAILY) COUNT(3) WINDOW(2)"]:
                command(producer,line,False)
            verify("unbounded cursor requires explicit bounded window without numbers consumed",state()==before)
            cursor_response=command(producer,timed("2030-01-01T00:00:00")+" REPEAT(*DAILY) COUNT(*UNBOUNDED) WINDOW(2)")
            cursor=int(cursor_response["message"].split()[1]);initial=state()
            members=[j for j in initial["jobs"].values() if j.get("cursor",{}).get("cursor")==cursor]
            verify("native cursor stores captured TZif and initial complete bounded window",len(members)==2 and [j["cursor"]["ordinal"] for j in members]==[1,2] and initial["cursors"][str(cursor)]["next_ordinal"]==3 and initial["cursors"][str(cursor)]["template"]["zone"]["bytes"])
            displayed=row(command(producer,f"WRKJOB JOB({cursor})"))
            verify("job view exposes durable cursor identity independently of finite series",displayed["CURSOR_ID"]==str(cursor) and displayed["CURSOR_ORDINAL"]=="1" and displayed["SERIES_ID"] is None)
            viewed=row(command(producer,f"L400DSPCUR CURSOR({cursor})"))
            verify("cursor review reports current originals without granting authority",viewed["ORIGINAL_AUTH_CURRENT"]=="true" and viewed["WINDOW"]=="2" and viewed["CADENCE"]=="*DAILY")
            foreign,_=client(65534)
            command(foreign,f"L400DSPCUR CURSOR({cursor})",False)
            cursor_args=f"CURSOR({cursor}) ACTION(*HOLD) REVIEW({viewed['REVIEW']}) CONFIRM(*YES)"
            command(producer,cursor_args.replace("CURSOR", "L400CTLCUR CURSOR",1).replace("*YES","*NO"),False)
            command(producer,"L400CTLCUR "+cursor_args)
            command(producer,f"ENDJOB JOB({cursor}) OPTION(*IMMED)")
            held=state()
            verify("held cursor preserves freed ordinal until reviewed release",held["cursors"][str(cursor)]["status"]=="Held" and held["cursors"][str(cursor)]["next_ordinal"]==3)
            viewed=row(command(producer,f"L400DSPCUR CURSOR({cursor})"))
            command(producer,f"L400CTLCUR CURSOR({cursor}) ACTION(*RELEASE) REVIEW({viewed['REVIEW']}) CONFIRM(*YES)")
            def await_ordinal(expected):
                deadline=time.monotonic()+8
                while True:
                    snap=state()
                    if snap["cursors"][str(cursor)]["next_ordinal"]==expected:return snap
                    if time.monotonic()>deadline:raise TimeoutError(f"cursor position did not become {expected}")
                    time.sleep(.02)
            expanded=await_ordinal(4)
            third=next(j for j in expanded["jobs"].values() if j.get("cursor")=={"cursor":cursor,"ordinal":3})
            verify("tick advances position with one new member retaining captured context and zone",third["occurrence"]["local"]=="2030-01-03T00:00:00" and third["context"]==members[0]["context"] and expanded["cursors"][str(cursor)]["template"]==initial["cursors"][str(cursor)]["template"])
            command(administrator,"RVKOBJAUT OBJ(QSYS/QBATCH) OBJTYPE(*JOBQ) USER(COMPILEUSER) AUT(*ALL)")
            command(administrator,f"ENDJOB JOB({cursor+1}) OPTION(*IMMED)")
            denied=state();time.sleep(.4)
            verify("revoked original ALL prevents cursor generation despite released capacity",state()==denied and denied["cursors"][str(cursor)]["next_ordinal"]==4)
            viewed=row(command(administrator,f"L400DSPCUR CURSOR({cursor})"))
            verify("operator can diagnose original-owner revocation without using operator authority for tick",viewed["ORIGINAL_AUTH_CURRENT"]=="false")
            stop();start();producer,_=client(1001);administrator,_=client(0)
            verify("restart preserves revoked cursor position without replay",state()==denied)
            command(administrator,"GRTOBJAUT OBJ(QSYS/QBATCH) OBJTYPE(*JOBQ) USER(COMPILEUSER) AUT(*ALL)")
            restored=await_ordinal(5)
            fourth=next(j for j in restored["jobs"].values() if j.get("cursor")=={"cursor":cursor,"ordinal":4})
            verify("restored original authority resumes next ordinal without replacing old outcomes",fourth["occurrence"]["local"]=="2030-01-04T00:00:00" and restored["jobs"][str(cursor)]==denied["jobs"][str(cursor)] and restored["jobs"][str(cursor+1)]==denied["jobs"][str(cursor+1)])
            viewed=row(command(producer,f"L400DSPCUR CURSOR({cursor})"))
            command(producer,f"L400CTLCUR CURSOR({cursor}) ACTION(*CANCEL) REVIEW({viewed['REVIEW']}) CONFIRM(*YES)")
            saved=state();stop();start();producer,_=client(1001)
            verify("cancelled cursor stops generation and preserves complete ledger across restart",state()==saved and saved["cursors"][str(cursor)]["status"]=="Cancelled")
            administrator,_=client(0)
            command(administrator,"GRTOBJAUT OBJ(QSYS/RTGNEW) OBJTYPE(*RTGE) USER(COMPILEUSER) AUT(*USE)")
            routed=int(command(producer,timed("2030-01-01T00:00:00",route=True)+" REPEAT(*WEEKLY) COUNT(*UNBOUNDED) WINDOW(1)")["message"].split()[1])
            routed_saved=state()
            command(administrator,"RVKOBJAUT OBJ(QSYS/RTGNEW) OBJTYPE(*RTGE) USER(COMPILEUSER) AUT(*ALL)")
            command(producer,f"ENDJOB JOB({routed}) OPTION(*IMMED)")
            route_denied=state();time.sleep(.4)
            verify("cursor materializer revalidates captured routing authority without fallback",state()==route_denied and route_denied["cursors"][str(routed)]["next_ordinal"]==2)
            viewed=row(command(producer,f"L400DSPCUR CURSOR({routed})"))
            verify("weekly cursor reports original routing revocation and captured cadence",viewed["ORIGINAL_AUTH_CURRENT"]=="false" and viewed["CADENCE"]=="*WEEKLY" and route_denied["cursors"][str(routed)]["template"]==routed_saved["cursors"][str(routed)]["template"])
            command(producer,f"L400CTLCUR CURSOR({routed}) ACTION(*CANCEL) REVIEW({viewed['REVIEW']}) CONFIRM(*YES)")
            executed=int(command(producer,timed("2000-01-01T00:00:00")+" REPEAT(*DAILY) COUNT(*UNBOUNDED) WINDOW(1)")["message"].split()[1])
            command(producer,"RLSJOBQ JOBQ(QBATCH)")
            deadline=time.monotonic()+10
            while True:
                first_status=row(command(producer,f"WRKJOB JOB({executed})"))
                if first_status["STATE"]=="Completed":break
                if time.monotonic()>deadline:raise TimeoutError("cursor native CALL did not complete")
                time.sleep(.02)
            command(producer,"HLDJOBQ JOBQ(QBATCH)")
            deadline=time.monotonic()+10
            while True:
                executed_snapshot=state()
                executed_members=[j for j in executed_snapshot["jobs"].values() if j.get("cursor",{}).get("cursor")==executed]
                if any(j["state"]=="Queued" for j in executed_members) and not any(j["state"] in ["Starting","Running","RunningHeld","Ending","Interrupted"] for j in executed_members):break
                if time.monotonic()>deadline:raise TimeoutError("cursor workers did not settle under held queue")
                time.sleep(.02)
            completed_members=[j for j in executed_members if j["state"]=="Completed"]
            session_record=json.loads(run("docker","exec",name,"cat","/data/.scheduler/sessions.json"))
            completed_numbers={j["number"] for j in completed_members}
            sessions=[binding["session"] for binding in session_record["bindings"] if binding["number"] in completed_numbers]
            verify("real cursor CALL completes with distinct durable worker sessions and bounded pending window",first_status["SESSION_ID"] is not None and len(completed_members)>=1 and len(sessions)==len(completed_members) and len(sessions)==len(set(sessions)) and sum(j["state"]=="Queued" for j in executed_members)==1)
            verify("executed cursor preserves complete ordinal ledger and original admission",sorted(j["cursor"]["ordinal"] for j in executed_members)==list(range(1,len(executed_members)+1)) and all(j["context"]==executed_members[0]["context"] for j in executed_members))
            viewed=row(command(producer,f"L400DSPCUR CURSOR({executed})"))
            command(producer,f"L400CTLCUR CURSOR({executed}) ACTION(*CANCEL) REVIEW({viewed['REVIEW']}) CONFIRM(*YES)")
            completed_saved=state();completed_sessions=run("docker","exec",name,"cat","/data/.scheduler/sessions.json");stop();start();producer,_=client(1001)
            verify("executed cursor results sessions and cancelled pending ledger survive restart without replay",state()==completed_saved and run("docker","exec",name,"cat","/data/.scheduler/sessions.json")==completed_sessions)

        command(producer, "CRTOUTQ OUTQ(QSYS/LIFEQ) TEXT('synthetic queue')")
        qid=row(command(producer,"DSPOUTQ OUTQ(QSYS/LIFEQ)"))["QUEUE_ID"]
        foreign,_=client(65534)
        command(foreign, "DSPOUTQ OUTQ(QSYS/LIFEQ)", False)
        command(producer, f"DLTOBJ OBJ(QSYS/LIFEQ) OBJTYPE(*OUTQ) OBJID({qid}) CONFIRM(*YES)", False)
        command(producer, f"RNMOBJ OBJ(QSYS/LIFEQ) OBJTYPE(*OUTQ) OBJID({qid}) NEWNAME(OTHERQ)", False)
        command(producer, "CRTOUTQ OUTQ(QSYS/LIFEQ)", False)
        if args.queue_rename:
            rename = f"L400RNMOUTQ OUTQ(QSYS/LIFEQ) NEWNAME(RENAMEDQ) OBJID({qid}) CONFIRM(*YES)"
            command(foreign, rename, False)
            command(producer, rename.replace(qid, "stale"), False)
            command(producer, rename.replace("*YES", "*NO"), False)
            command(producer, rename.replace("NEWNAME(RENAMEDQ)", "NEWNAME(QGPL/RENAMEDQ)"), False)
            before_rename = run("docker", "exec", name, "cat", "/data/.spool/state.json")
            command(producer, rename)
            verify("unregistered OUTQ rename preserves exact queue identity", row(command(producer, "DSPOUTQ OUTQ(QSYS/RENAMEDQ)"))["QUEUE_ID"] == qid)
            command(producer, "DSPOUTQ OUTQ(QSYS/LIFEQ)", False)
            command(foreign, "DSPOUTQ OUTQ(QSYS/RENAMEDQ)", False)
            verify("namespace rename never mutates durable spool or writer registrations", before_rename == run("docker", "exec", name, "cat", "/data/.spool/state.json"))
            stop(); start(); producer, _ = client(1001)
            verify("renamed unregistered OUTQ survives daemon restart with old identity", row(command(producer, "DSPOUTQ OUTQ(QSYS/RENAMEDQ)"))["QUEUE_ID"] == qid)
            command(producer, f"L400RNMOUTQ OUTQ(QSYS/RENAMEDQ) NEWNAME(LIFEQ) OBJID({qid}) CONFIRM(*YES)")
        command(producer, f"DLTOUTQ OUTQ(QSYS/LIFEQ) OBJID({qid})", False)
        if args.queue_rename:
            foreign, _ = client(65534)
            fixture("ownership-profiles")
            before_owner = run("docker", "exec", name, "cat", "/data/.spool/state.json")
            command(foreign, "CHGOBJOWN OBJ(QSYS/LIFEQ) OBJTYPE(*OUTQ) NEWOWN(NOBODY)", False)
            command(producer, "CHGOBJOWN OBJ(QSYS/LIFEQ) OBJTYPE(*OUTQ) NEWOWN(NOBODY) OBJID(stale)", False)
            command(producer, "CHGOBJOWN OBJ(QSYS/LIFEQ) OBJTYPE(*OUTQ) NEWOWN(NOBODY) CUROWNAUT(*SAME)")
            verify("new owner receives direct authority without acceptance", row(command(foreign, "DSPOUTQ OUTQ(QSYS/LIFEQ)"))["QUEUE_ID"] == qid)
            command(producer, "DSPOUTQ OUTQ(QSYS/LIFEQ)")
            command(foreign, "CHGOBJOWN OBJ(QSYS/LIFEQ) OBJTYPE(*OUTQ) NEWOWN(COMPILEUSER)")
            command(foreign, "DSPOUTQ OUTQ(QSYS/LIFEQ)", False)
            command(producer, "CHGOBJOWN OBJ(QSYS/LIFEQ) OBJTYPE(*OUTQ) NEWOWN(NOBODY)")
            command(producer, "DSPOUTQ OUTQ(QSYS/LIFEQ)", False)
            verify("ownership never reassigns spool files or writer actors", before_owner == run("docker", "exec", name, "cat", "/data/.spool/state.json"))
            stop(); start(); producer, _ = client(1001); foreign, _ = client(65534)
            command(producer, "DSPOUTQ OUTQ(QSYS/LIFEQ)", False)
            command(foreign, "CHGOBJOWN OBJ(QSYS/LIFEQ) OBJTYPE(*OUTQ) NEWOWN(COMPILEUSER)")
            verify("direct transfer revocation survives restart and owner can return ownership", row(command(producer, "DSPOUTQ OUTQ(QSYS/LIFEQ)"))["QUEUE_ID"] == qid)
        command(producer, f"DLTOUTQ OUTQ(QSYS/LIFEQ) OBJID({qid}) CONFIRM(*YES)")
        command(producer, "CRTOUTQ OUTQ(QSYS/LIFEQ)")
        replacement=row(command(producer,"DSPOUTQ OUTQ(QSYS/LIFEQ)"))["QUEUE_ID"]
        verify("recreated OUTQ has new durable identity",replacement!=qid)
        command(producer, f"DLTOUTQ OUTQ(QSYS/LIFEQ) OBJID({qid}) CONFIRM(*YES)", False)
        command(producer, "L400CRTWTR OUTQ(QSYS/LIFEQ) WTR(LIFEWTR) DEST(SINK) OBJID(stale)", False)
        if args.continuous:
            capture=json.loads(run("docker","exec","--user","1001:1001",name,"/opt/writer_operator_probe","/run/probe/runtime.sock","configure","UIWTR"))
            verify("native writer configuration form completes reviewed stopped configuration",capture["result"]=="passed")
            for screen in capture["captures"]:
                directory=args.evidence.parent/"display";directory.mkdir(parents=True,exist_ok=True)
                (directory/f"writer-config-{screen['width']}x{screen['height']}.json").write_text(json.dumps(screen)+"\n")
            verify("UI configuration does not start output",row(command(producer,"L400DSPWTR WTR(UIWTR)"))["STATE"]=="Stopped")
        command(producer, f"L400CRTWTR OUTQ(QSYS/LIFEQ) WTR(LIFEWTR) DEST(SINK) OBJID({replacement})")
        verify("configured lifecycle writer remains stopped",row(command(producer,"L400DSPWTR WTR(LIFEWTR)"))["STATE"]=="Stopped")
        if args.queue_rename:
            before_registered = run("docker", "exec", name, "cat", "/data/.spool/state.json")
            command(producer, f"RNMOBJ OBJ(QSYS/LIFEQ) OBJTYPE(*OUTQ) NEWOBJ(REGISTEREDQ) OBJID({replacement})")
            before_state = json.loads(before_registered)
            after_state = json.loads(run("docker", "exec", name, "cat", "/data/.spool/state.json"))
            for queue in before_state["queues"]:
                if queue["identity"]["object_id"] == replacement:
                    queue["identity"]["name"] = "REGISTEREDQ"
            verify("empty registered OUTQ rename preserves stopped writer and all durable history", before_state == after_state and row(command(producer, "DSPOUTQ OUTQ(QSYS/REGISTEREDQ)"))["QUEUE_ID"] == replacement)
            command(producer, f"RNMOBJ OBJ(QSYS/REGISTEREDQ) OBJTYPE(*OUTQ) NEWOBJ(LIFEQ)")
        command(producer, f"DLTOUTQ OUTQ(QSYS/LIFEQ) OBJID({replacement}) CONFIRM(*YES)", False)
        stop();start();producer,_=client(1001)
        verify("OUTQ identity survives recovery",row(command(producer,"DSPOUTQ OUTQ(QSYS/LIFEQ)"))["QUEUE_ID"]==replacement)
        command(producer, f"DLTOUTQ OUTQ(QSYS/LIFEQ) OBJID({replacement}) CONFIRM(*YES)", False)
        fixture("replace")
        command(producer, f"DSPSPLF SPLF({new['NUMBER']})", False)
        verify("replacement OUTQ does not inherit existing files", command(producer, "WRKSPLF")["tables"][0]["rows"] == [])
        stop()
        evidence["result"] = "passed"
        evidence["count"] = len(evidence["checks"])
    finally:
        if created:
            subprocess.run(["docker", "rm", "-f", name], capture_output=True, timeout=30)
        for p in clients + ([daemon] if daemon else []):
            if p.poll() is None:
                p.kill()
            p.communicate(timeout=15)
        owner.cleanup()
        args.evidence.parent.mkdir(parents=True, exist_ok=True)
        args.evidence.write_text(json.dumps(evidence, ensure_ascii=False, indent=2) + "\n")


if __name__ == "__main__":
    main()
