#!/usr/bin/env python3
"""Native MSGQ inquiry transport with real UIDs in a disposable offline container.

Offline ACLs and revocations are synthetic fixtures, not production migration.
"""
import argparse
import json
from pathlib import Path
import select
import subprocess
import time
import uuid
from runtime_binary_fixture import stage_executables

IMAGE = "ubuntu@sha256:3595d7fc4286a33fad0fd853a4063e654287a9c3787437d7937c94ca3f7a804e"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--bin-dir", type=Path, default=Path("target/debug"))
    parser.add_argument("--evidence", type=Path, required=True)
    args = parser.parse_args()
    names = ["l400-runtime", "l400-session", "l400-bootstrap", "examples/message_fixture"]
    fixture_owner, staged = stage_executables(args.bin_dir / name for name in names)
    name = "linux400-message-probe-" + uuid.uuid4().hex
    evidence = {"scope": "Authenticated inquiry subset; synthetic offline ACL fixtures; no real activation, full kernel, CL wait/MSGF or gate acceptance", "checks": []}
    created = False
    daemon = None
    clients = []

    def run(*arguments, check=True):
        result = subprocess.run(arguments, capture_output=True, text=True, timeout=30)
        if check and result.returncode:
            raise RuntimeError(result.stdout + result.stderr)
        return result

    def verify(label, condition):
        if not condition:
            raise AssertionError(label)
        evidence["checks"].append(label)
        print("PASS", label, flush=True)

    def response(client):
        if not select.select([client.stdout], [], [], 12)[0]:
            raise TimeoutError("message client response")
        line = client.stdout.readline()
        if not line:
            raise RuntimeError("message client ended: " + client.stderr.read())
        return json.loads(line)

    def client(uid, gid=None):
        gid = uid if gid is None else gid
        process = subprocess.Popen(["docker", "exec", "-i", "--user", f"{uid}:{gid}",
            "-e", "L400_USER=ROOT", "-e", "USER=root", "-e", "L400_GROUPS=ROOT", name,
            "/opt/l400-session", "--socket", "/run/probe/runtime.sock", "--json"],
            stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True, bufsize=1)
        clients.append(process)
        handshake = response(process)
        if handshake["code"] != "CPF0000":
            raise RuntimeError(handshake)
        return process, handshake["session"]

    def command(process, source, succeeds=True):
        process.stdin.write(source + "\n")
        process.stdin.flush()
        result = response(process)
        verify("command " + source.split()[0] + (" accepted" if succeeds else " denied"), (result["code"] == "CPF0000") == succeeds)
        return result

    def row(result):
        table = result["tables"][0]
        return dict(zip(table["columns"], table["rows"][0]))

    def close(process):
        if process.stdin:
            process.stdin.close()
            process.stdin = None
        process.communicate(timeout=12)
        clients.remove(process)

    def fixture(mode):
        return run("docker", "exec", name, "/opt/message_fixture", mode, "/data").stdout.strip()

    def start():
        nonlocal daemon
        daemon = subprocess.Popen(["docker", "exec", name, "sh", "-c",
            "echo $$ > /run/probe/runtime.pid; exec /opt/l400-runtime --root /data --socket /run/probe/runtime.sock"],
            stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
        if not select.select([daemon.stdout], [], [], 15)[0] or "runtime ready" not in daemon.stdout.readline():
            raise RuntimeError("Runtime startup failed")
        run("docker", "exec", name, "chmod", "0666", "/run/probe/runtime.sock")

    def stop():
        nonlocal daemon
        run("docker", "exec", name, "sh", "-c", "kill -TERM $(cat /run/probe/runtime.pid)")
        stdout, stderr = daemon.communicate(timeout=15)
        if daemon.returncode:
            raise RuntimeError(stdout + stderr)
        daemon = None

    try:
        create = ["docker", "create", "--name", name, "--network", "none", "--label", "linux400.purpose=authenticated-messages",
                  "--tmpfs", "/data:rw,mode=0700", "--tmpfs", "/run/probe:rw,mode=0755"]
        for binary in names:
            base = Path(binary).name
            create += ["--mount", f"type=bind,source={staged[base]},target=/opt/{base},readonly"]
        run(*create, IMAGE, "sleep", "600")
        created = True
        run("docker", "start", name)
        run("docker", "exec", name, "sh", "-c", "groupadd -g 1001 compileuser; useradd -u 1001 -g 1001 compileuser; printf linux400-test-only > /data/.synthetic-message-fixture")
        run("docker", "exec", name, "/opt/l400-bootstrap", "--root", "/data", "--quiet")
        original_qsysopr = fixture("fingerprint-qsysopr")
        fixture("seed")
        start()
        sender, sender_session = client(1001)
        operator, _ = client(65534)
        verify("sender identity ignores forged profile/group environment", sender_session["uid"] == 1001 and sender_session["profile"] == "COMPILEUSER")
        source = "SNDPGMMSG TOMSGQ(QSYS/FIXMSG) MSGTYPE(*INQ) KEY(native-one) MSG('Continue native job?')"
        sent = command(sender, source)
        sent_row = row(sent)
        number = sent_row["NUMBER"]
        verify("append-only admission exposes number/state only", set(sent_row) == {"NUMBER", "STATE"} and sent_row["STATE"] == "PENDING")
        command(sender, "DSPMSG MSGQ(QSYS/FIXMSG)", False)
        command(sender, f"SNDRPY MSGQ(QSYS/FIXMSG) MSGKEY({number}) KEY(no) RPY('Spoof')", False)
        command(sender, source + " USER(ROOT)", False)
        read = row(command(operator, f"DSPMSG MSGQ(QSYS/FIXMSG) MSGKEY({number})"))
        verify("operator sees bound original sender and source job", read["FROM_UID"] == "1001" and read["FROM_PROFILE"] == "COMPILEUSER" and read["FROM_JOB"] == sender_session["job_id"])
        command(operator, f"L400WAITMSG MSGQ(QSYS/FIXMSG) MSGKEY({number})", False)
        verify("raw storage remains inaccessible to sender", run("docker", "exec", "--user", "1001:1001", name, "ls", "/data", check=False).returncode != 0)
        pending = row(command(sender, f"L400WAITMSG MSGQ(QSYS/FIXMSG) MSGKEY({number})"))
        verify("zero wait preserves pending inquiry", pending["STATE"] == "PENDING" and not pending["REPLY"])
        sender.stdin.write(f"L400WAITMSG MSGQ(QSYS/FIXMSG) MSGKEY({number}) WAIT(3)\n")
        sender.stdin.flush()
        time.sleep(0.08)
        verify("sender remains waiting for an actual decision", not select.select([sender.stdout], [], [], 0)[0])
        reply = f"SNDRPY MSGQ(QSYS/FIXMSG) MSGKEY({number}) KEY(native-reply) RPY('Proceed native job')"
        command(operator, reply)
        received = response(sender)
        verify("concurrent operator reply resumes own result without queue read", received["code"] == "CPF0000" and row(received)["STATE"] == "ANSWERED" and row(received)["REPLY"] == "Proceed native job")
        command(operator, reply)
        command(operator, reply.replace("Proceed native job", "Conflict"), False)
        command(sender, "DSPMSG MSGQ(QSYS/FIXMSG)", False)
        close(sender)
        close(operator)
        stop()
        start()
        sender, restarted_session = client(1001)
        operator, _ = client(65534)
        verify("restart uses a fresh job identity", restarted_session["job_id"] != sender_session["job_id"])
        retry = row(command(sender, source))
        verify("restart retry preserves inquiry number and answered state", retry["NUMBER"] == number and retry["STATE"] == "ANSWERED")
        recovered = row(command(sender, f"L400WAITMSG MSGQ(QSYS/FIXMSG) MSGKEY({number})"))
        verify("restart returns persisted reply without consuming it", recovered["REPLY"] == "Proceed native job")
        history = row(command(operator, f"DSPMSG MSGQ(QSYS/FIXMSG) MSGKEY({number})"))
        verify("restart retains original source job instead of adopting it", history["FROM_JOB"] == sender_session["job_id"])
        second = row(command(sender, source.replace("native-one", "native-two")))["NUMBER"]
        timed_out = row(command(sender, f"L400WAITMSG MSGQ(QSYS/FIXMSG) MSGKEY({second}) WAIT(1)"))
        verify("timeout is explicit and leaves inquiry pending", timed_out["STATE"] == "TIMEOUT" and not timed_out["REPLY"])
        sender.stdin.write(f"L400WAITMSG MSGQ(QSYS/FIXMSG) MSGKEY({second}) WAIT(3)\n")
        sender.stdin.flush()
        time.sleep(0.08)
        fixture("revoke-sender")
        denied = response(sender)
        verify("revocation during wait denies delivery", denied["code"] != "CPF0000" and "tables" not in denied)
        command(sender, source, False)
        command(sender, f"L400WAITMSG MSGQ(QSYS/FIXMSG) MSGKEY({number})", False)
        fixture("revoke-operator")
        command(operator, reply, False)
        command(operator, "DSPMSG MSGQ(QSYS/FIXMSG)", False)
        root, _ = client(0)
        pending_after = row(command(root, f"DSPMSG MSGQ(QSYS/FIXMSG) MSGKEY({second})"))
        verify("revocation preserves unanswered durable inquiry", pending_after["STATE"] == "PENDING")
        verify("QSYSOPR metadata and permissions stay byte-identical", fixture("fingerprint-qsysopr") == original_qsysopr)
        close(sender)
        close(operator)
        close(root)
        stop()
        evidence["result"] = "passed"
        evidence["image"] = run("docker", "inspect", "--format", "{{.Image}}", name).stdout.strip()
    except Exception as error:
        evidence["result"] = "failed"
        evidence["error"] = str(error)
        raise
    finally:
        for process in clients:
            if process.poll() is None:
                process.terminate()
            try:
                process.communicate(timeout=5)
            except subprocess.TimeoutExpired:
                process.kill()
                process.communicate()
        if created:
            run("docker", "rm", "-f", name, check=False)
        if daemon is not None:
            daemon.communicate(timeout=10)
        fixture_owner.cleanup()
        args.evidence.parent.mkdir(parents=True, exist_ok=True)
        args.evidence.write_text(json.dumps(evidence, indent=2) + "\n")


if __name__ == "__main__":
    main()
