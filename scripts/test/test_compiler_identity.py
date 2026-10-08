#!/usr/bin/env python3
"""Exercise privileged compiler admission with two kernel UIDs in a disposable VM-like container.

The controlled compiler fixture checks its credentials and private-file access;
real compiler semantics are covered separately by test_service_compilation.py.
"""
import argparse
import json
from pathlib import Path
import select
import subprocess
import tempfile
import time
import uuid

IMAGE = "ubuntu@sha256:3595d7fc4286a33fad0fd853a4063e654287a9c3787437d7937c94ca3f7a804e"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--bin-dir", type=Path, default=Path("target/debug"))
    parser.add_argument("--evidence", type=Path)
    args = parser.parse_args()
    binaries = args.bin_dir.resolve()
    name = "linux400-compiler-identity-" + uuid.uuid4().hex
    evidence = {"scope": "Compiler privilege boundary with controlled fixture; not full sandbox certification", "checks": []}
    processes = []
    created = False

    def run(*arguments, **kwargs):
        return subprocess.run(arguments, capture_output=True, text=True, timeout=40, check=True, **kwargs)

    def check(label, value):
        if not value:
            raise AssertionError(label)
        evidence["checks"].append(label)
        print("PASS", label, flush=True)

    def response(client):
        if not select.select([client.stdout], [], [], 40)[0]:
            raise TimeoutError("Compiler client response")
        line = client.stdout.readline()
        if not line:
            raise RuntimeError(client.stderr.read())
        return json.loads(line)

    def command(client, text, succeeds=True):
        client.stdin.write(text + "\n")
        client.stdin.flush()
        result = response(client)
        if (result["code"] == "CPF0000") != succeeds:
            raise AssertionError(result)
        return result

    try:
        run("docker", "create", "--name", name, "--network", "none", "--label",
            "linux400.purpose=compiler-identity", IMAGE, "sleep", "240")
        created = True
        run("docker", "start", name)
        run("docker", "exec", name, "sh", "-c",
            "mkdir -p /opt/l400/lib /data /run/probe; chmod 700 /data; "
            "mkdir /run/probe/workers; chmod 777 /run/probe/workers; "
            "printf secret > /data/secret; touch /opt/l400/lib/libl400.a; "
            "groupadd -g 1001 compileuser; useradd -u 1001 -g 1001 compileuser")
        for binary in ["l400-runtime", "l400-session", "l400-bootstrap"]:
            run("docker", "cp", str(binaries / binary), f"{name}:/opt/l400/{binary}")
        run("docker", "cp", str(binaries / "examples/runtime_client_probe"), f"{name}:/opt/l400/runtime_client_probe")
        with tempfile.TemporaryDirectory(prefix="l400-call-id-") as build:
            program = Path(build) / "identity"
            run("cc", "-Wall", "-Wextra", "-Werror", "-x", "c", "-o", str(program), "-", input='''
#include <stdio.h>
#include <stdlib.h>
#include <unistd.h>
#include <string.h>
#include <sys/prctl.h>
int main(int argc,char **argv) {
 printf("uid=%u gid=%u\\n", (unsigned)getuid(), (unsigned)getgid());
 if(getuid()==0 || getgroups(0,0)!=0 || prctl(PR_GET_NO_NEW_PRIVS,0,0,0,0)!=1) return 2;
 FILE *secret=fopen("/data/secret","r");
 if(secret) { fclose(secret); return 3; }
 if(getenv("PGPASSWORD") || !getenv("L400_RUNTIME_FD")) return 4;
 if(argc==2 && !strcmp(argv[1],"WAIT")) {
  int child=fork();
  if(child<0) return 5;
  if(!child) { for(;;) pause(); }
  FILE *pids=fopen("/run/probe/workers/pids","w");
  if(!pids) return 6;
  fprintf(pids,"%d %d\\n",(int)getpid(),child); fclose(pids);
  for(;;) pause();
 }
 return 0;
}
''')
            run("docker", "cp", str(program), f"{name}:/opt/l400/identity")
        fixture = """#!/bin/sh
set -eu
test "$(id -u)" != 0
test "$(id -G | wc -w)" = 1
test "$(awk '/NoNewPrivs:/ {print $2}' /proc/self/status)" = 1
test ! -r /data/secret
test -z "${L400_RUNTIME_SOCKET-}${PGPASSWORD-}"
if grep -q LINK source.c; then ln -s /data/secret program; else cp /opt/l400/identity program; fi
printf 'worker-uid=%s worker-gid=%s\n' "$(id -u)" "$(id -g)"
"""
        config = json.dumps({"library_directory": "/opt/l400/lib", "c": "/opt/l400/compiler"})
        for path, value in [("/opt/l400/compiler", fixture), ("/opt/l400/toolchain.json", config)]:
            run("docker", "exec", "-i", name, "sh", "-c", f"cat > {path}", input=value)
        run("docker", "exec", name, "sh", "-c",
            "chown -R 0:0 /opt/l400; "
            "chmod 755 /opt/l400/compiler /opt/l400/identity /opt/l400/l400-runtime /opt/l400/l400-session /opt/l400/l400-bootstrap /opt/l400/runtime_client_probe; "
            "chmod 600 /opt/l400/toolchain.json")
        run("docker", "exec", name, "/opt/l400/l400-bootstrap", "--root", "/data", "--quiet")
        daemon = subprocess.Popen(["docker", "exec", "-e", "PGPASSWORD=service-secret", name,
            "sh", "-c", "echo $$ > /run/probe/runtime.pid; exec /opt/l400/l400-runtime --root /data --socket /run/probe/runtime.sock --toolchain-config /opt/l400/toolchain.json"], stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
        processes.append(daemon)
        if not select.select([daemon.stdout], [], [], 10)[0]:
            raise TimeoutError("Runtime startup")
        if "runtime ready" not in daemon.stdout.readline():
            raise RuntimeError(daemon.stderr.read())
        run("docker", "exec", name, "chmod", "666", "/run/probe/runtime.sock")
        def operator(source):
            output = run("docker", "exec", name, "/opt/l400/l400-session", "--socket", "/run/probe/runtime.sock", "--json", "--command", source)
            result = json.loads(output.stdout)
            if result["code"] != "CPF0000":
                raise AssertionError(result)
            return result

        operator("GRTOBJAUT OBJ(QSYS/QGPL) OBJTYPE(*LIB) USER(COMPILEUSER) AUT(*CHANGE)")
        for uid, gid, expected in [(1001, 1001, 1001), (0, 0, 65534)]:
            client = subprocess.Popen(["docker", "exec", "-i", "--user", f"{uid}:{gid}", name,
                "/opt/l400/l400-session", "--socket", "/run/probe/runtime.sock", "--json"],
                stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True, bufsize=1)
            processes.append(client)
            info = response(client)["session"]
            area = f"QGPL/AREA{uid}"
            command(client, f"CRTDTAARA DTAARA({area}) TYPE(*CHAR) LEN(8) VALUE(ABC)")
            command(client, f"CHGDTAARA DTAARA({area}) POS(4) LEN(3) VALUE(X)")
            data = command(client, f"DSPDTAARA DTAARA({area})")["message"]
            check(f"UID {uid} data area persists fixed length and range padding", data == "ABCX    " and len(data) == 8)
            check(f"UID {uid} data area partial read is exact", command(client, f"RTVDTAARA DTAARA({area}) POS(3) LEN(4)")["message"] == "CX  ")
            client.stdin.write(f"CHGDTAARA DTAARA({area}) POS(8) LEN(2) VALUE(Z)\n")
            client.stdin.flush()
            check(f"UID {uid} invalid data area update is rejected", response(client)["code"] != "CPF0000")
            check(f"UID {uid} invalid update preserves data area", command(client, f"DSPDTAARA DTAARA({area})")["message"] == "ABCX    ")
            denied = subprocess.run(["docker", "exec", "--user", "65534:65534", name,
                "/opt/l400/l400-session", "--socket", "/run/probe/runtime.sock", "--json",
                "--command", f"DSPDTAARA DTAARA({area})"], capture_output=True, text=True, timeout=10)
            rejection = json.loads(denied.stdout)
            check(f"UID {uid} private data area rejects another kernel UID", rejection["code"] != "CPF0000" and "ABCX" not in rejection["message"])
            command(client, "CRTSRCPF FILE(QTEMP/SRC)")
            command(client, "ADDPFM FILE(QTEMP/SRC) MBR(MAIN) SRCTYPE(C)")
            result = command(client, "CRTPGM PGM(QTEMP/PROGRAM) SRCFILE(QTEMP/SRC) SRCMBR(MAIN)")
            check(f"UID {uid} compiler ran without administrative credentials", f"worker-uid={expected} " in result["message"])
            path = f"/data/.jobs/{info['job_id']}/QTEMP/PROGRAM"
            # Use the service's object view; clients cannot read raw catalog paths.
            described = command(client, "DSPOBJD OBJ(QTEMP/PROGRAM)")
            check(f"UID {uid} owns published program", info["profile"] in described["message"])
            check(f"UID {uid} session identity unchanged by compiler", command(client, "SESSION")["session"]["uid"] == uid)
            called = command(client, "CALL PGM(QTEMP/PROGRAM)")
            check(f"UID {uid} native CALL runs without administrative credentials", f"uid={expected}" in called["message"])
            # Pending batch uses a permanent program and independent session.
            command(client, f"CRTPGM PGM(QGPL/BATCH{uid}) SRCFILE(QTEMP/SRC) SRCMBR(MAIN)")
            operator("HLDJOBQ JOBQ(QBATCH)")
            submitted = json.loads(run("docker", "exec", "--user", f"{uid}:{gid}", name,
                "/opt/l400/runtime_client_probe", "/run/probe/runtime.sock", "--batch-submit", f"QGPL/BATCH{uid}").stdout)
            number = submitted["number"]
            check(f"UID {uid} real TUI submits batch with authenticated identity", submitted["uid"] == uid and submitted["profile"] == info["profile"] and submitted["runtime_job_id"] != info["job_id"])
            def batch_row():
                result = operator(f"WRKJOB JOB({number})")
                table = result["tables"][0]
                return dict(zip(table["columns"], table["rows"][0]))
            check(f"UID {uid} held queue preserves authenticated pending batch", batch_row()["STATUS"] == "JOBQ" and int(batch_row()["UID"]) == uid)
            controls = json.loads(run("docker", "exec", "--user", f"{uid}:{gid}",
                "-e", "L400_RUNTIME_SOCKET=/run/probe/runtime.sock", name,
                "/opt/l400/runtime_client_probe", "/run/probe/runtime.sock", "--job-controls", str(number)).stdout)
            for label in controls["checks"]:
                check(f"UID {uid} {label}", True)
            own_table = command(client, "WRKUSRJOB")["tables"][0]
            own_rows = [dict(zip(own_table["columns"], row)) for row in own_table["rows"]]
            check(f"UID {uid} current-user list excludes other owners", bool(own_rows) and all(int(row["UID"]) == uid for row in own_rows))
            all_table = command(client, "WRKUSRJOB USER(*ALL)")["tables"][0]
            all_rows = [dict(zip(all_table["columns"], row)) for row in all_table["rows"]]
            check(f"UID {uid} all-user list preserves authority visibility", len(all_rows) >= 2 if uid == 0 else all(int(row["UID"]) == uid for row in all_rows))
            run("docker", "exec", name, "test", "-f", path)
            client.stdin.close()
            client.wait(timeout=10)
            check(f"UID {uid} pending batch survives submitter disconnect", batch_row()["STATUS"] == "JOBQ")
            if uid == 1001:
                run("docker", "exec", name, "sh", "-c", 'kill -TERM "$(cat /run/probe/runtime.pid)"')
                daemon.wait(timeout=10)
                if daemon.returncode != 0:
                    raise AssertionError("Runtime shutdown before pending recovery")
                daemon = subprocess.Popen(["docker", "exec", "-e", "PGPASSWORD=service-secret", name,
                    "sh", "-c", "echo $$ > /run/probe/runtime.pid; exec /opt/l400/l400-runtime --root /data --socket /run/probe/runtime.sock --toolchain-config /opt/l400/toolchain.json"], stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
                processes.append(daemon)
                if not select.select([daemon.stdout], [], [], 10)[0] or "runtime ready" not in daemon.stdout.readline():
                    raise TimeoutError("Runtime restart with pending batch")
                run("docker", "exec", name, "chmod", "666", "/run/probe/runtime.sock")
                check("held pending batch survives daemon restart without execution", batch_row()["STATUS"] == "JOBQ")
                recovered = json.loads(run("docker", "exec", "--user", "1001:1001", name,
                    "/opt/l400/l400-session", "--socket", "/run/probe/runtime.sock", "--json",
                    "--command", "DSPDTAARA DTAARA(QGPL/AREA1001)").stdout)
                check("data area survives real daemon restart under its owner", recovered["code"] == "CPF0000" and recovered["message"] == "ABCX    ")
            operator("RLSJOBQ JOBQ(QBATCH)")
            deadline = time.monotonic() + 15
            while batch_row()["STATUS"] not in ["COMPLETED", "FAILED", "INTERRUPTED"]:
                if time.monotonic() >= deadline:
                    raise TimeoutError("Batch completion")
                time.sleep(0.02)
            check(f"UID {uid} batch has an observed successful result", batch_row()["STATUS"] == "COMPLETED" and batch_row()["RESULT"] == "Exit(0)")
            log = operator(f"DSPJOBLOG JOB({number})")["message"]
            check(f"UID {uid} batch executor preserves privilege boundary", f"uid={expected}" in log and "CPF0000" in log)

        check("runtime remains alive after both compiler identities", daemon.poll() is None)
        for reason in ["disconnect", "shutdown"]:
            run("docker", "exec", name, "rm", "-f", "/run/probe/workers/pids")
            waiting = subprocess.Popen(["docker", "exec", "-i", "--user", "1001:1001", name,
                "sh", "-c", "echo $$ > /run/probe/workers/client; exec /opt/l400/l400-session --socket /run/probe/runtime.sock --json"],
                stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True, bufsize=1)
            processes.append(waiting)
            response(waiting)
            command(waiting, "CRTSRCPF FILE(QTEMP/SRC)")
            command(waiting, "ADDPFM FILE(QTEMP/SRC) MBR(MAIN) SRCTYPE(C)")
            command(waiting, "CRTPGM PGM(QTEMP/PROGRAM) SRCFILE(QTEMP/SRC) SRCMBR(MAIN)")
            waiting.stdin.write("CALL PGM(QTEMP/PROGRAM) PARM(WAIT)\n")
            waiting.stdin.flush()
            deadline = time.monotonic() + 10
            while True:
                observed = subprocess.run(["docker", "exec", name, "cat", "/run/probe/workers/pids"], capture_output=True, text=True, timeout=5)
                if observed.returncode == 0 and len(observed.stdout.split()) == 2:
                    worker_pids = [int(pid) for pid in observed.stdout.split()]
                    break
                if time.monotonic() > deadline:
                    raise TimeoutError("Native CALL process startup")
                time.sleep(0.05)
            if reason == "disconnect":
                run("docker", "exec", name, "sh", "-c", 'kill -KILL "$(cat /run/probe/workers/client)"')
                waiting.wait(timeout=10)
            else:
                run("docker", "exec", name, "sh", "-c", 'kill -TERM "$(cat /run/probe/runtime.pid)"')
                daemon.wait(timeout=10)
                check("service shutdown cancels a blocked native CALL", daemon.returncode == 0)
            for pid in worker_pids:
                deadline = time.monotonic() + 5
                while True:
                    state = subprocess.run(["docker", "exec", name, "cat", f"/proc/{pid}/stat"], capture_output=True, text=True, timeout=5)
                    if state.returncode != 0 or state.stdout.split()[2] == "Z":
                        break
                    if time.monotonic() > deadline:
                        raise TimeoutError(f"Native process {pid} remains alive after {reason}")
                    time.sleep(0.05)
                check(f"native CALL process {pid} stopped on {reason}", True)
            if reason == "disconnect":
                check("client disconnect does not stop the service", daemon.poll() is None)
        evidence["image"] = run("docker", "inspect", "--format", "{{.Image}}", name).stdout.strip()
    finally:
        if created:
            subprocess.run(["docker", "rm", "-f", name], capture_output=True, timeout=20)
        for process in processes:
            if process.poll() is None:
                process.terminate()
            process.wait(timeout=10)
    if args.evidence:
        args.evidence.parent.mkdir(parents=True, exist_ok=True)
        args.evidence.write_text(json.dumps(evidence, indent=2) + "\n")


if __name__ == "__main__":
    main()
