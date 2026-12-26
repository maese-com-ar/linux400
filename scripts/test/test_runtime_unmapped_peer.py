#!/usr/bin/env python3
"""Reject foreign overflow credentials before NSS or logical-session allocation."""
import argparse
import json
import os
from pathlib import Path
import subprocess
import tempfile
import uuid

from runtime_authority_probe import IMAGE
from runtime_binary_fixture import stage_executables
from test_runtime_database import Session, wait_until


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--bin-dir", type=Path, required=True)
    parser.add_argument("--evidence", type=Path, required=True)
    args = parser.parse_args()
    uid_map = Path("/proc/self/uid_map").read_text().split()
    gid_map = Path("/proc/self/gid_map").read_text().split()
    evidence = {"scope": "Actual restricted Cloud namespace, foreign Docker peers and synthetic socket/root; not ISO/full",
                "uid_map": uid_map, "gid_map": gid_map, "checks": [], "attempts": [], "result": "failed"}
    if uid_map != [str(os.geteuid()), "0", "1"] or gid_map != [str(os.getegid()), "0", "1"]:
        evidence.update(result="not_executed", reason="This negative kernel fixture requires a singleton receiver mapping to outer root")
        args.evidence.parent.mkdir(parents=True, exist_ok=True)
        args.evidence.write_text(json.dumps(evidence, indent=2) + "\n")
        raise SystemExit(77)
    binaries = args.bin_dir.resolve()
    container = "linux400-unmapped-peer-" + uuid.uuid4().hex
    created, daemon, owner, staged_owner = False, None, None, None

    def run(*command, **kwargs):
        result = subprocess.run(command, capture_output=True, text=True, check=True, timeout=30, **kwargs)
        return result.stdout.strip()

    def check(label, value):
        if not value:
            raise AssertionError(label)
        evidence["checks"].append(label)
        print("PASS", label, flush=True)

    with tempfile.TemporaryDirectory(prefix="l400-unmapped-") as temporary:
        directory = Path(temporary)
        root, socket = directory / "root", directory / "runtime.sock"
        log = directory / "runtime.log"
        try:
            run("docker", "image", "inspect", IMAGE, "--format", "{{.Id}}")
            staged_owner, staged = stage_executables([binaries / "l400-session"])
            run(str(binaries / "l400-bootstrap"), "--root", str(root), "--quiet")
            with log.open("w") as output:
                daemon = subprocess.Popen([str(binaries / "l400-runtime"), "--root", str(root), "--socket", str(socket)],
                                          stdout=output, stderr=output)

            def ready():
                if daemon.poll() is not None:
                    raise RuntimeError(log.read_text())
                return socket.exists() and "runtime ready" in log.read_text()

            wait_until(ready, "restricted-namespace runtime startup")
            owner = Session(socket)
            check("mapped service caller remains authenticated", owner.info["uid"] == os.geteuid())
            socket.chmod(0o666)  # Only the marked disposable socket, private host parent.
            run("docker", "create", "--name", container, "--network", "none", "--pid", "host",
                "--label", "linux400.purpose=unmapped-peer-test",
                "--mount", f"type=bind,source={socket},target=/runtime.sock,readonly",
                "--mount", f"type=bind,source={staged['l400-session']},target=/opt/l400-session,readonly",
                IMAGE, "sleep", "120")
            created = True
            run("docker", "start", container)
            before = {name: sorted(p.name for p in (root / name).iterdir()) for name in [".jobs", ".interactive-logs"]}
            for uid in [1, 65534]:
                result = subprocess.run(["docker", "exec", "--user", f"{uid}:{uid}",
                    "-e", "L400_USER=ROOT", "-e", "L400_GROUPS=ROOT", "-e", "USER=root", container,
                    "/opt/l400-session", "--socket", "/runtime.sock", "--command", "SESSION", "--json"],
                    capture_output=True, text=True, timeout=20)
                responses = [json.loads(line) for line in result.stdout.splitlines() if line.startswith("{")]
                evidence["attempts"].append({"requested_uid": uid, "returncode": result.returncode,
                                             "responses": responses, "stderr": result.stderr})
                check(f"foreign UID{uid} cannot authenticate as an overflow account",
                      result.returncode != 0 and all(r.get("code") != "CPF0000" and not r.get("session") for r in responses))
                after = {name: sorted(p.name for p in (root / name).iterdir()) for name in before}
                check(f"foreign UID{uid} creates no job or interactive history", after == before)
            check("rejected peers do not disrupt the mapped owner's session", owner.call("SESSION")["session"]["job_id"] == owner.info["job_id"])
            evidence["result"] = "passed"
        except Exception as error:
            evidence.update(error_type=type(error).__name__, error=str(error))
            raise
        finally:
            if owner is not None:
                owner.close()
            if created:
                subprocess.run(["docker", "rm", "-f", container], capture_output=True, timeout=20)
            if daemon is not None:
                daemon.terminate()
                daemon.wait(timeout=30)
            if staged_owner is not None:
                staged_owner.cleanup()
            evidence["runtime_log"] = log.read_text() if log.exists() else ""
            args.evidence.parent.mkdir(parents=True, exist_ok=True)
            args.evidence.write_text(json.dumps(evidence, indent=2) + "\n")
    print(json.dumps({"result": evidence["result"], "checks": len(evidence["checks"])}))


if __name__ == "__main__":
    main()
