#!/usr/bin/env python3
"""Authenticated spool with real peer UIDs; disposable offline synthetic output only."""
import argparse
import json
import os
from pathlib import Path
import select
import subprocess
import tempfile
import uuid
from runtime_binary_fixture import stage_executables

IMAGE = "ubuntu@sha256:3595d7fc4286a33fad0fd853a4063e654287a9c3787437d7937c94ca3f7a804e"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--bin-dir", type=Path, default=Path("target/debug"))
    parser.add_argument("--evidence", type=Path, required=True)
    args = parser.parse_args()
    binaries = [args.bin_dir / p for p in ["l400-runtime", "l400-session", "l400-bootstrap", "examples/spool_fixture"]]
    owner, staged = stage_executables(binaries)
    name = "linux400-spool-" + uuid.uuid4().hex[:12]
    evidence = {"scope": "Real peer authentication; synthetic OUTQ and destination; no real print/export, writer daemon, retention, PRTF or full gate", "checks": []}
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
int main(int argc,char**argv){
 if(argc!=2)return 3;
 l400_dspsplf(argv[1]);
 printf("CPF=%u\\n",l400_last_cpf_code());
 return l400_last_cpf_code()==0?2:0;
}
''')
            executable = p / "probe"
            run("cc", str(source), "-I", "libl400/include", str(args.bin_dir / "libl400.a"), "-lm", "-ldl", "-lpthread", "-o", str(executable))
            environment = dict(os.environ, L400_RUNTIME_SOCKET=str(p / "missing.sock"), L400_SPOOL_DIR=directory)
            environment.pop("L400_RUNTIME_FD", None)
            result = subprocess.run([str(executable), f"SPLF({report})"], env=environment, capture_output=True, text=True, timeout=15)
            verify("configured FFI transport failure returns CPF error", result.returncode == 0 and "CPF=9898" in result.stdout)
            verify("no FFI fallback leaks synthetic local payload", before.decode() not in result.stdout + result.stderr)
            verify("FFI failure leaves local source unchanged", report.read_bytes() == before)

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

    def row(result):
        table = result["tables"][0]
        return dict(zip(table["columns"], table["rows"][0]))

    def fixture(mode):
        return run("docker", "exec", name, "/opt/spool_fixture", mode, "/data")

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
        for base, path in staged.items():
            create += ["--mount", f"type=bind,source={path},target=/opt/{base},readonly"]
        run(*create, IMAGE, "sleep", "600")
        created = True
        run("docker", "start", name)
        run("docker", "exec", name, "sh", "-c", "groupadd -g 1001 compileuser; useradd -u 1001 -g 1001 compileuser; printf linux400-test-only > /data/.synthetic-spool-fixture")
        run("docker", "exec", name, "/opt/l400-bootstrap", "--root", "/data", "--quiet")
        fixture("seed")
        start()
        producer, session = client(1001)
        other, _ = client(65534)
        operator, _ = client(0)
        verify("read-only empty list does not create private spool", command(producer, "WRKSPLF")["tables"][0]["rows"] == [])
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
