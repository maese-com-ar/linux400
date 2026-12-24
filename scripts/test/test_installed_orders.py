#!/usr/bin/env python3
"""Exercise the exact ISO's Alpine userspace in a disposable offline container.

This covers Linux accounts, PostgreSQL, authenticated tools and local storage.
Firmware, the kernel, the installer and boot require the separate VM test.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import stat
import subprocess
import tempfile
import uuid


def digest(path):
    with path.open("rb") as source:
        return hashlib.file_digest(source, "sha256").hexdigest()


def extract(iso, work, log):
    squash = work / "root.squashfs"
    tree = work / "rootfs"
    for command in [
        ["xorriso", "-osirrox", "on", "-indev", iso, "-extract", "/live/rootfs.squashfs", squash],
        ["unsquashfs", "-processors", "2", "-no-progress", "-d", tree, squash],
    ]:
        # unsquashfs applies the caller's umask to unprivileged file creation.
        # Preserve the ISO executable modes inside the private 0700 directory.
        subprocess.run(command, check=True, stdout=log, stderr=subprocess.STDOUT, timeout=240,
                       umask=0 if command[0] == "unsquashfs" else 0o077)
    # The temporary tree is owned by this unprivileged runner. Never execute
    # the helper on the host. The container probe needs no set-ID commands.
    helper = tree / "bin/bbsuid"
    info = helper.lstat()
    if not stat.S_ISREG(info.st_mode) or not info.st_size or helper.resolve() != helper:
        raise ValueError("Invalid Alpine BusyBox helper")
    helper.chmod(0o500)
    if (tree / "opt/l400/profile").read_text().strip() != "artifact_profile=degraded":
        raise ValueError("Kernel enforcement is only exercised in a full VM")
    if os.path.lexists(tree / "l400/.synthetic-spool-fixture"):
        raise ValueError("Release medium contains synthetic spool fixture")
    return tree


def verify(evidence, expected):
    """Re-read the exact guest transcript, including the scenario and ordered checks."""
    result = json.loads((evidence / "RESULT.json").read_text())
    log = evidence / "orders.log"
    lines = log.read_text().splitlines()
    witness, = [json.loads(line) for line in lines if line.startswith('{"checks":')]
    if (result["iso_sha256"] != expected or digest(log) != result["logs_sha256"]
            or not re.fullmatch("sha256:[0-9a-f]{64}", result["image"])
            or result["scope"] != "isolated installed userland with real local accounts"
            or result["result"] != "PASS" or not result["checks"]
            or result["checks"] != [line[5:] for line in lines if line.startswith("PASS ")]
            or witness != {key: result[key] for key in ("result", "checks", "scope")}
            or "Traceback (most recent call last):" in lines):
        raise ValueError("Missing or changed application evidence")
    return result


def run(iso, expected, evidence):
    if os.getuid() == 0:
        raise ValueError("Use an unprivileged account with local Docker")
    if not re.fullmatch("[0-9a-f]{64}", expected) or digest(iso) != expected:
        raise ValueError("ISO hash mismatch")
    evidence.mkdir(parents=True)
    tests = Path(__file__).resolve().parent
    tag = "linux400-orders:" + uuid.uuid4().hex
    with (tempfile.TemporaryDirectory(prefix="iso-", dir=evidence) as temporary,
          (evidence / "extract.log").open("wb") as log):
        tree = extract(iso, Path(temporary), log)
        if digest(iso) != expected:
            raise ValueError("ISO changed during extraction")
        if any((tree / path).is_symlink() for path in ["mnt", "probe"]):
            raise ValueError("Invalid container mountpoint")
        imported = False
        try:
            with subprocess.Popen(["tar", "--numeric-owner", "--owner=0", "--group=0", "-cf", "-", "."],
                                  cwd=tree, stdout=subprocess.PIPE) as source:
                try:
                    image = subprocess.check_output(["docker", "import", "-", tag], stdin=source.stdout,
                                                    text=True, timeout=240).strip()
                    imported = True
                finally:
                    source.stdout.close()
                if source.wait(timeout=20) or not re.fullmatch("sha256:[0-9a-f]{64}", image):
                    raise RuntimeError("Incomplete image import")
            command = ["docker", "run", "--rm", "--pull=never", "--name", tag.replace(":", "-"),
                       "--ulimit", "nofile=4096:4096", "--pids-limit", "240", "--cpus", "2",
                       "--memory", "3g", "--network", "none", "--tmpfs", "/mnt/l400-test:mode=0755,size=400m",
                       "-e", "L400_DISPOSABLE=installed-orders", "-e", "PYTHONDONTWRITEBYTECODE=1",
                       "-v", f"{tests}:/probe:ro", image, "/bin/sh", "-c",
                       "trap 'tail -16 /run/l400/runtime.log >&2' EXIT; "
                       "python3 -B -u /probe/installed_order_probe.py"]
            with (evidence / "orders.log").open("w") as out:
                try:
                    subprocess.run(command, stdout=out, stderr=subprocess.STDOUT, check=True, timeout=600)
                except subprocess.TimeoutExpired:
                    subprocess.run(["docker", "rm", "-f", tag.replace(":", "-")], timeout=20)
                    raise
            lines = (evidence / "orders.log").read_text().splitlines()
            result, = [json.loads(line) for line in lines if line.startswith('{"checks":')]
            if (result["result"] != "PASS" or not result["checks"]
                    or result["checks"] != [line[5:] for line in lines if line.startswith("PASS ")]):
                raise ValueError("Inconsistent application checks")
            result.update(iso_sha256=expected, image=image, logs_sha256=digest(evidence / "orders.log"))
            (evidence / "RESULT.json").write_text(json.dumps(result, indent=2) + "\n")
            print(f"PASS {len(result['checks'])} installed userland checks ({expected})")
        finally:
            if imported:
                subprocess.run(["docker", "image", "rm", tag], stdout=log, check=True, timeout=60)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--iso", required=True, type=Path)
    parser.add_argument("--iso-sha256", required=True)
    parser.add_argument("--evidence-dir", required=True, type=Path)
    parser.add_argument("--verify-only", action="store_true")
    args = parser.parse_args()
    if args.verify_only:
        if digest(args.iso) != args.iso_sha256:
            raise ValueError("ISO hash mismatch")
        verify(args.evidence_dir.resolve(), args.iso_sha256)
    else:
        run(args.iso.resolve(), args.iso_sha256, args.evidence_dir.resolve())
