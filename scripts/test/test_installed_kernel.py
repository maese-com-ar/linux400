#!/usr/bin/env python3
"""Instrument a private snapshot after a successful two-IPL UEFI qualification.

The test shim is a separate initramfs layer, never installed on the medium.
The kernel and original early boot come from the recorded ISO. The disk image
is opened with snapshot=on, no host device, shared directory or network.
"""
import argparse
import gzip
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile
import uuid

from installed_evidence import transcript
from test_ci_iso_install import verify_digest, verify_receipt
from workday_review import read, unique_keys

TESTS = Path(__file__).resolve().parent
FILES = ["installed_kernel_probe.py", "installed_order_probe.py", "installed_toolchain_probe.py", "installed_jobs_probe.py",
         "installed_messages_probe.py", "installed_authority_probe.py", "installed_editor_probe.py", "installed_operations_probe.py",
         "installed_profile_probe.py", "installed_catalog_probe.py", "installed_save_probe.py",
         "installed_file_save_probe.py", "installed_restore_decision_probe.py", "installed_uid_probe.py", "installed_writer_probe.py",
         "installed_application_probe.py",
         "installed_order_display.py", "installed_order_faults.py", "installed_daily_probe.py", "installed_export_probe.py",
         "terminal_client.py", "test_ci_iso_boot.py",
         "order_report_probe.py", "test_runtime_database.py", "fixture_images.py", "runtime_g06_readiness.py"]
SHIM = """#!/bin/busybox sh
set -eu
/bin/busybox grep -q '^    exec switch_root /mnt/newroot /sbin/init$' /init
exec /bin/busybox sh -c "$(/bin/busybox sed 's|^    exec switch_root /mnt/newroot /sbin/init$|    /bin/busybox cp -a /probe /mnt/newroot/run/; exec switch_root /mnt/newroot /run/probe/launch|' /init)"
"""
LAUNCH = """#!/bin/sh
export PATH=/usr/local/sbin:/usr/local/bin:/opt/l400/bin:/usr/sbin:/usr/bin:/sbin:/bin
unset LD_LIBRARY_PATH
mkdir -p /dev/pts
grep -qs ' /dev/pts devpts ' /proc/mounts || mount -t devpts devpts /dev/pts || exit 1
/usr/bin/python3 -B -u /run/probe/installed_kernel_probe.py || {
    echo L400-TEST-FAILED
    tail -30 /run/l400/runtime.log
}
sync
poweroff -f
"""


def digest(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def layer(directory, identifier, pool, scenario=None, *, capacity=None, prior_review=False, degraded_orders=False):
    probe = directory / "probe"
    probe.mkdir()
    if prior_review:
        (probe / "console-review").touch()
    files = FILES + (["installed_backup_probe.py", "installed_disaster_probe.py"] if scenario else [])
    for name in files:
        shutil.copyfile(TESTS / name, probe / name)
    launch = LAUNCH.replace("installed_kernel_probe.py", "installed_backup_probe.py") if scenario else LAUNCH
    if degraded_orders:
        if capacity is not None or scenario or pool != "-" or not prior_review:
            raise ValueError("Expected a separate degraded snapshot after console review")
        launch = LAUNCH.replace("installed_kernel_probe.py", "installed_degraded_probe.py")
        name = "installed_degraded_probe.py"
        shutil.copyfile(TESTS / name, probe / name)
    if capacity is not None:
        if scenario:
            raise ValueError("Choose a single installed test scenario")
        launch = LAUNCH.replace("installed_kernel_probe.py", "installed_capacity_probe.py")
        path = "installed_capacity_probe.py"
        shutil.copyfile(TESTS / path, probe / path)
        (probe / "capacity.json").write_text(json.dumps(capacity, sort_keys=True))
    for name, script in [("init", SHIM), ("launch", launch)]:
        path = probe / name
        path.write_text(script)
        path.chmod(0o755)
    (probe / "environment").write_text(f"{identifier} {pool} {scenario or ''}".rstrip() + "\n")
    names = ["probe", *sorted(str(p.relative_to(directory)) for p in probe.iterdir())]
    options = ["cpio", "--quiet", "-o", "-H", "newc", "--owner", "0:0"]
    if capacity is not None or degraded_orders:
        # Rebuild the exact private layer at review time, across temporary
        # directories, filesystem inode allocation, umasks and wall clocks.
        for name in names:
            path = directory / name
            path.chmod(0o755 if name in ("probe", "probe/init", "probe/launch") else 0o644)
            os.utime(path, (0, 0))
        options.append("--reproducible")
    archive = subprocess.check_output(options,
                                      input=("\n".join(names) + "\n").encode(), cwd=directory)
    if capacity is not None or degraded_orders:
        return gzip.compress(archive, compresslevel=9, mtime=0)
    return gzip.compress(archive, mtime=0)


def policy(stage, output, accel):
    """Qualify the exact installed ELFs separately on a diskless test root."""
    files = ["opt/l400/bin/l400-loader", "opt/l400/bin/l400-runtime", "opt/l400/hooks/l400-ebpf"]
    with (output / "policy.log").open("xb") as log:
        subprocess.run(["unsquashfs", "-processors", "2", "-no-progress", "-d", stage / "files",
                        stage / "squashfs", *files], check=True, stdout=log, stderr=subprocess.STDOUT, umask=0o022)
        loader, runtime, bpf = [stage / "files" / entry for entry in files]
        for path in [loader, runtime, bpf]:
            if path.resolve(strict=True) != path or not path.is_file():
                raise ValueError("Invalid kernel test artifact")
        subprocess.run([sys.executable, "-B", TESTS / "test_kernel_policy_vm.py", "--accel", accel,
                        "--kernel", stage / "kernel", "--loader", loader, "--runtime", runtime,
                        "--bpf", bpf, "--output", output / "policy"], check=True, stdout=log,
                       stderr=subprocess.STDOUT, umask=0o022)
    result = json.loads((output / "policy/result.json").read_text())
    if not result["passed"] or any(digest(path) != result[name + "_sha256"] for name, path in [
            ("kernel", stage / "kernel"), ("runtime", runtime), ("loader", loader), ("bpf", bpf)]):
        raise ValueError("Kernel policy artifact mismatch")
    return result


def verify(output, report, disk):
    """Replay both guests against the original disk and this revision's test inventory."""
    result = read(output / "RESULT.json")
    log = output / "guest.log"
    serial = log.read_text(errors="replace")
    marker = "L400-TEST-PASS "
    line, checks = transcript(serial.splitlines(), marker, "snapshot", "application", "shutdown")
    witness = json.loads(line.removeprefix(marker), object_pairs_hook=unique_keys)
    identifier = result["environment"]
    pool = report["catalog_pool_guid"]
    argv = result["argv"]
    if not isinstance(argv, list) or not all(isinstance(a, str) for a in argv):
        raise ValueError("Invalid snapshot arguments")

    def argument(option):
        if argv.count(option) != 1 or argv[-1] == option:
            raise ValueError(f"Expected one value for {option}")
        return argv[argv.index(option) + 1]

    if (result["status"] != "passed" or result["iso_sha256"] != report["iso_sha256"]
            or result["source_commit"] != report["source_commit"] or result["pool"] != pool
            or not re.fullmatch(r"[1-9][0-9]{0,19}", pool)
            or result["scope"] != "instrumented offline disk snapshot after two UEFI boots"
            or result["log_sha256"] != digest(log) or "L400-TEST-FAILED" in serial
            or serial.count(marker) != 1 or result["checks"] != checks
            or witness != {"environment": identifier, "pool": pool, "checks": checks}
            or not isinstance(identifier, str) or str(uuid.UUID(identifier, version=4)) != identifier
            or argument("-uuid") != identifier or argument("-nic") != "none"
            or argument("-drive") != f"if=virtio,format=qcow2,snapshot=on,file={disk}"
            or disk.is_symlink() or not disk.is_file() or result["disk_sha256"] != digest(disk)):
        raise ValueError("Missing or mismatched kernel qualification evidence")
    policy_dir = output / "policy"
    separate = read(policy_dir / "result.json")
    console = policy_dir / "console.log"
    raw = console.read_text()
    end, checks = transcript(raw.splitlines(), "L400_KERNEL_VM_PASS", "diskless")
    if (end != "L400_KERNEL_VM_PASS" or "L400_KERNEL_VM_FAIL" in raw
            or separate["passed"] is not True or separate["checks"] != len(checks)
            or separate["scope"] != "real-kernel-authorities-exec-metadata-namespace-and-loader-lifecycle"
            or separate["harness_sha256"] != digest(TESTS / "test_kernel_policy_vm.py")
            or separate["probe_sha256"] != digest(TESTS / "fixtures/kernel_policy_probe.c")
            or result["policy"] != separate or result["policy_log_sha256"] != digest(console)):
        raise ValueError("Missing or mismatched diskless policy evidence")
    return separate


def run(iso, install, output, accel):
    if os.geteuid() == 0:
        raise ValueError("Use a non-root account and an isolated QEMU installation")
    report = read(install / "summary.json")
    verify_digest(iso, report["iso_sha256"])
    verify_receipt(install, iso, report["iso_sha256"], report["source_commit"], require_kernel=True)
    disk = install / "guest.qcow2"
    if not disk.is_file() or disk.is_symlink() or "," in str(disk):
        raise ValueError("Expected the disposable guest disk")
    meta = json.loads(subprocess.check_output(["qemu-img", "info", "--output=json", "-f", "qcow2", disk]))
    if (meta["virtual-size"] != 16 * 1024**3 or "backing-filename" in meta
            or "data-file" in meta["format-specific"]["data"]):
        raise ValueError("Use the self-contained 16GiB install test disk")
    output.mkdir(parents=True)
    identifier = str(uuid.uuid4())
    pool = report["catalog_pool_guid"]
    disk_hash = digest(disk)
    log = output / "guest.log"
    with tempfile.TemporaryDirectory(dir=output) as td:
        stage = Path(td)
        with (output / "extract.log").open("wb") as out:
            subprocess.run(["xorriso", "-osirrox", "on", "-indev", iso,
                            "-extract", "/boot/vmlinuz", stage / "kernel",
                            "-extract", "/boot/initramfs.img", stage / "initrd",
                            "-extract", "/live/rootfs.squashfs", stage / "squashfs",
                            "-extract", "/boot/grub/grub.cfg", stage / "grub.cfg"],
                           check=True, timeout=120, stdout=out, stderr=subprocess.STDOUT)
        lsm, = set(re.findall(r"\blsm=[a-z0-9_,]+", (stage / "grub.cfg").read_text()))
        if "bpf" not in lsm[4:].split(","):
            raise ValueError("Missing BPF LSM configuration")
        separate = policy(stage, output, accel)
        payload = layer(stage, identifier, pool, prior_review=bool(report.get("operator_controls")))
        initrd = stage / "initrd"
        initrd.chmod(0o600)
        with initrd.open("ab") as stream:
            stream.write(payload)
        args = ["qemu-system-x86_64", "-accel", accel, "-m", "3072", "-smp", "2", "-machine", "q35",
                "-nic", "none", "-monitor", "none", "-display", "none", "-no-reboot", "-serial", "stdio",
                "-uuid", identifier, "-drive", f"if=virtio,format=qcow2,snapshot=on,file={disk}",
                "-kernel", str(stage / "kernel"), "-initrd", str(initrd),
                "-append", "console=ttyS0,115200 quiet l400.installed=1 root=/dev/vda2 rw rdinit=/probe/init " + lsm]
        if accel == 'kvm':
            args += ['-cpu', 'host']
        with log.open("xb") as out:
            subprocess.run(args, check=True, stdin=subprocess.DEVNULL, stdout=out,
                           stderr=subprocess.STDOUT, timeout=1200)
    serial = log.read_text(errors="replace").replace("\r", "")
    if "L400-TEST-FAILED" in serial or serial.count("L400-TEST-PASS ") != 1:
        raise RuntimeError(f"Missing kernel exercise result. Inspect {log}")
    result = json.loads(serial.split("L400-TEST-PASS ")[1].splitlines()[0])
    if (result["environment"] != identifier or result["pool"] != pool or not result["checks"]
            or result["checks"] != [line[5:] for line in serial.splitlines() if line.startswith("PASS ")]
            or digest(disk) != disk_hash):
        raise RuntimeError("Inconsistent snapshot evidence")
    verify_digest(iso, report["iso_sha256"])
    result.update(status="passed", source_commit=report["source_commit"], iso_sha256=report["iso_sha256"],
                  policy=separate, policy_log_sha256=digest(output / "policy/console.log"),
                  disk_sha256=disk_hash, layer_sha256=hashlib.sha256(payload).hexdigest(),
                  log_sha256=digest(log), argv=args, scope="instrumented offline disk snapshot after two UEFI boots")
    (output / "RESULT.json").write_text(json.dumps(result, indent=2) + "\n")
    verify(output, report, disk)
    print(f"PASS {len(result['checks'])} checks in guest snapshot, {separate['checks']} in diskless guest")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--iso", required=True, type=Path)
    parser.add_argument("--install", required=True, type=Path)
    parser.add_argument("--evidence-dir", required=True, type=Path)
    parser.add_argument("--accel", choices=["tcg", "kvm"], default="tcg")
    parser.add_argument("--verify-only", action="store_true")
    args = parser.parse_args()
    if args.verify_only:
        receipt = read(args.install / "summary.json")
        verify_digest(args.iso, receipt["iso_sha256"])
        verify_receipt(args.install, args.iso.resolve(), receipt["iso_sha256"], receipt["source_commit"], True)
        verify(args.evidence_dir, receipt, args.install.resolve() / "guest.qcow2")
    else:
        run(args.iso.resolve(), args.install.resolve(), args.evidence_dir.resolve(), args.accel)
