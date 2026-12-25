#!/usr/bin/env python3
"""Verify Unix peer identity and private storage with different UIDs in Docker.

The disposable container has no network and only three read-only binary mounts.
No host users, permissions or data roots are changed.
"""
import argparse
import json
from pathlib import Path
import select
import stat
import subprocess
import time
import uuid

from fixture_images import UBUNTU as IMAGE
from runtime_binary_fixture import stage_executables
from runtime_evidence import new_report, write_report


def run(*args, **kwargs):
    return subprocess.run(args, capture_output=True, text=True, timeout=30, **kwargs)


def private_nodes(name, root):
    """Require the actual service-owned directories, including the physical file."""
    paths = [root, root + "/QTEMP", root + "/QTEMP/PRIVATE"]
    nodes = run("docker", "exec", name, "stat", "-c", "%d:%i:%f:%u", *paths,
                check=True).stdout.splitlines()
    if len(nodes) != len(paths) or len(set(nodes)) != len(paths):
        raise ValueError("Missing or repeated private storage")
    for node in nodes:
        device, inode, mode, owner = node.split(":")
        if not device.isdigit() or not inode.isdigit() or int(mode, 16) != (stat.S_IFDIR | 0o700) or owner != "0":
            raise ValueError("Expected private service-owned directory")
    return nodes


def fresh_namespace(result, uid, profile, previous_jobs):
    """A missing PF proves isolation only when the same job can create and read its own."""
    replies = [json.loads(line) for line in result.stdout.splitlines()]
    if result.returncode != 1 or [r["code"] for r in replies] != [
            "CPF0000", "CPF9801", "CPF0000", "CPF0000", "CPF0000"]:
        raise ValueError("Expected a missing private file followed by a successful local write and read")
    session = replies[0]["session"]
    job = session["job_id"]
    if (not job or job in previous_jobs or session["uid"] != uid or session["profile"] != profile
            or any(r["session"] != session for r in replies[1:])):
        raise ValueError("Unexpected job, profile or UID on observer")
    if "authenticated" in result.stdout or f"local{uid}" not in replies[-1]["message"]:
        raise ValueError("Private record isolation failed")
    return job


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--bin-dir", type=Path, default=Path("target/debug"))
    parser.add_argument("--evidence", type=new_report)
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
        root_session = json.loads(root_response.stdout)["session"]
        check("simultaneous root session keeps its own UID", root_session["uid"] == 0
              and root_session["job_id"] != session["job_id"])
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
        original = private_nodes(name, job_root)
        seen = set(original)
        client.stdin.close()
        client.stdin = None
        stdout, stderr = client.communicate(timeout=10)
        if client.returncode:
            raise RuntimeError(stdout + stderr)
        deadline = time.monotonic() + 5
        log = f"/data/.interactive-logs/{session['job_id']}.json"
        while True:
            history = json.loads(run("docker", "exec", name, "cat", log, check=True).stdout)
            if history["closure"] is not None:
                break
            if time.monotonic() >= deadline:
                raise TimeoutError("No session closure observed")
            time.sleep(0.05)
        check("service recorded a clean close for the authenticated job",
              history["closure"] is True and history["session"] == session["job_id"]
              and history["uid"] == session["uid"] and history["profile"] == session["profile"])
        check("disconnect retains private storage with its original identity",
              private_nodes(name, job_root) == original)
        jobs = {session["job_id"], root_session["job_id"]}
        evidence["retained_job"] = session["job_id"]
        evidence["observers"] = []
        for uid, profile in [(65534, "NOBODY"), (0, "ROOT")]:
            observer = run("docker", "exec", "-i", "--user", f"{uid}:{uid}",
                           name, "/opt/l400-session", "--socket", "/run/probe/runtime.sock", "--json",
                           input="DSPPFM FILE(QTEMP/PRIVATE)\nCRTPF FILE(QTEMP/PRIVATE)\n"
                                 f"WRTPFM FILE(QTEMP/PRIVATE) KEY(A) DATA(local{uid})\n"
                                 "DSPPFM FILE(QTEMP/PRIVATE)\n")
            job = fresh_namespace(observer, uid, profile, jobs)
            jobs.add(job)
            nodes = private_nodes(name, f"/data/.jobs/{job}")
            check(f"UID {uid} uses a new private file under the same name",
                  seen.isdisjoint(nodes))
            evidence["observers"].append(dict(uid=uid, profile=profile, job_id=job))
            seen.update(nodes)
        check("observers did not replace the retained job or its file",
              private_nodes(name, job_root) == original)
        inaccessible = run("docker", "exec", "--user", "65534:65534", name, "ls", job_root)
        check("retained job stays inaccessible by direct path",
              inaccessible.returncode != 0 and "Permission denied" in inaccessible.stderr)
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
            write_report(args.evidence, evidence)


if __name__ == "__main__":
    main()
