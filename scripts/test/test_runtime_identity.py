#!/usr/bin/env python3
"""Verify Unix peer identity and private storage with different UIDs in Docker.

The disposable container has no network and only three read-only binary mounts.
No host users, permissions or data roots are changed.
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


def run(*args, **kwargs):
    return subprocess.run(args, capture_output=True, text=True, timeout=30, **kwargs)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--bin-dir", type=Path, default=Path("target/debug"))
    parser.add_argument("--evidence", type=Path)
    parser.add_argument("--image", default=IMAGE)
    args = parser.parse_args()
    name = "linux400-identity-probe-" + uuid.uuid4().hex
    binaries = ["l400-runtime", "l400-session", "l400cmd"]
    fixture_owner, staged = stage_executables(args.bin_dir / binary for binary in binaries)
    create = ["docker", "create", "--name", name, "--network", "none",
              "--label", "linux400.purpose=identity-probe",
              "--tmpfs", "/data:rw,mode=0700", "--tmpfs", "/run/probe:rw,mode=0755"]
    for binary in binaries:
        path = staged[binary]
        create += ["--mount", f"type=bind,source={path},target=/opt/{binary},readonly"]
    create += ["--entrypoint", "/opt/l400-runtime", args.image,
               "--root", "/data", "--socket", "/run/probe/runtime.sock"]
    created = False
    client = None
    evidence = {"scope": "D02/D03 prototype: cross-UID identity; not full security acceptance", "checks": []}

    def check(label, condition):
        if not condition:
            raise AssertionError(label)
        evidence["checks"].append(label)
        print("PASS", label, flush=True)

    def response():
        if not select.select([client.stdout], [], [], 10)[0]:
            raise TimeoutError("Client response")
        line = client.stdout.readline()
        if not line:
            raise RuntimeError("Client ended without a response")
        return json.loads(line)

    def command(source):
        client.stdin.write(source + "\n")
        client.stdin.flush()
        result = response()
        if result["code"] != "CPF0000":
            raise RuntimeError(result)
        return result

    try:
        result = run(*create)
        if result.returncode:
            raise RuntimeError(result.stderr)
        created = True
        run("docker", "start", name, check=True)
        deadline = time.monotonic() + 20
        while True:
            logs = run("docker", "logs", name)
            if "runtime ready" in logs.stdout:
                break
            if run("docker", "inspect", "--format", "{{.State.Running}}", name).stdout.strip() != "true":
                raise RuntimeError(logs.stdout + logs.stderr)
            if time.monotonic() >= deadline:
                raise TimeoutError("Runtime startup")
            time.sleep(0.05)
        evidence["image"] = run("docker", "inspect", "--format", "{{.Image}}", name, check=True).stdout.strip()
        # Allow any local account to connect in this isolated test. Authorization
        # must still derive from SO_PEERCRED, not from socket write permission.
        run("docker", "exec", name, "chmod", "0666", "/run/probe/runtime.sock", check=True)
        inaccessible = run("docker", "exec", "--user", "65534:65534", name, "ls", "/data")
        check("raw storage access denied to client UID", inaccessible.returncode != 0)
        client = subprocess.Popen(["docker", "exec", "-i", "--user", "65534:65534",
            "-e", "L400_USER=ROOT", "-e", "USER=root", "-e", "L400_GROUPS=ROOT",
            name, "/opt/l400-session", "--socket", "/run/probe/runtime.sock", "--json"],
            stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True, bufsize=1)
        session = response()["session"]
        check("kernel UID used despite forged environment", session["uid"] == 65534)
        check("profile resolved from peer account", session["profile"] == "NOBODY")
        root_response = run("docker", "exec", name, "/opt/l400-session", "--socket", "/run/probe/runtime.sock", "--json", "--command", "SESSION", check=True)
        check("simultaneous root session keeps its own UID", json.loads(root_response.stdout)["session"]["uid"] == 0)
        check("unprivileged session identity remains isolated", command("SESSION")["session"]["uid"] == 65534)
        command("CRTPF FILE(QTEMP/PRIVATE)")
        command("WRTPFM FILE(QTEMP/PRIVATE) KEY(A) DATA(authenticated)")
        read = command("DSPPFM FILE(QTEMP/PRIVATE)")
        check("unprivileged client operates through service", "authenticated" in read["message"])
        job_root = f"/data/.jobs/{session['job_id']}"
        inspected = run("docker", "exec", "-e", f"L400_ROOT={job_root}", name,
                        "/opt/l400cmd", "DSPOBJD", "OBJ(QTEMP/PRIVATE)")
        check("created object belongs to peer profile", inspected.returncode == 0 and "NOBODY" in inspected.stdout)
        direct = run("docker", "exec", "--user", "65534:65534", "-e", f"L400_ROOT={job_root}", name,
                     "/opt/l400cmd", "DSPPFM", "FILE(QTEMP/PRIVATE)")
        check("direct runtime path cannot bypass private storage", direct.returncode != 0)
        client.stdin.close()
        client.stdin = None
        stdout, stderr = client.communicate(timeout=10)
        if client.returncode:
            raise RuntimeError(stdout + stderr)
        deadline = time.monotonic() + 5
        while run("docker", "exec", name, "test", "-e", job_root).returncode == 0:
            if time.monotonic() >= deadline:
                raise TimeoutError("QTEMP cleanup")
            time.sleep(0.05)
        check("disconnect removes private job storage", True)
        evidence["result"] = "passed"
    except Exception as error:
        evidence["result"] = "failed"
        evidence["error"] = str(error)
        raise
    finally:
        if client and client.poll() is None:
            client.kill()
            client.communicate(timeout=10)
        if created:
            run("docker", "rm", "-f", "-v", name)
        fixture_owner.cleanup()
        if args.evidence:
            args.evidence.parent.mkdir(parents=True, exist_ok=True)
            args.evidence.write_text(json.dumps(evidence, indent=2) + "\n")


if __name__ == "__main__":
    main()
