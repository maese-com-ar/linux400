#!/usr/bin/env python3
"""Boot an isolated, diskless VM to qualify the actual BPF artifact.

Requires a readable x86_64 kernel with BPF LSM/BTF, QEMU/KVM, static BusyBox,
and prebuilt loader/eBPF artifacts. Does not change host LSM configuration.
"""
import argparse
import gzip
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import stat
import subprocess
import tempfile
import time

ROOT = Path(__file__).resolve().parents[2]


def copy_binary(source, root, destination=None):
    source = Path(source).resolve()
    destination = root / (destination or str(source)).lstrip("/")
    destination.parent.mkdir(parents=True, exist_ok=True)
    shutil.copy2(source, destination)
    # Match the installed mode even for private development builds. The
    # loader and runtime must remain byte-identical to the recorded ELFs.
    destination.chmod(0o755)
    if destination.read_bytes() != source.read_bytes():
        raise ValueError("Test image differs from the selected binary")
    deps = subprocess.run(["ldd", str(source)], capture_output=True, text=True)
    for name in re.findall(r"(/[^\s()]+)", deps.stdout):
        dep = Path(name)
        target = root / name.lstrip("/")
        if not target.exists():
            target.parent.mkdir(parents=True, exist_ok=True)
            shutil.copy2(dep, target)


def archive(root, destination):
    # newc with deterministic root ownership; no host root privileges required.
    with gzip.open(destination, "wb", compresslevel=1) as output:
        paths = sorted(root.rglob("*"))
        for ino, path in enumerate(paths + [None], 1):
            if path is None:
                name, data, mode = b"TRAILER!!!\0", b"", 0
            else:
                name = (str(path.relative_to(root)) + "\0").encode()
                info = path.lstat()
                mode = info.st_mode
                # Reproduce guest modes in the archive even under a private host
                # umask. Test users must reach /run and the ELF interpreter.
                if stat.S_ISDIR(mode):
                    mode = stat.S_IFDIR | 0o755
                elif path in (root / "etc/passwd", root / "etc/group"):
                    mode = stat.S_IFREG | 0o644
                data = (os.readlink(path).encode() if stat.S_ISLNK(mode)
                        else path.read_bytes() if stat.S_ISREG(mode) else b"")
            fields = [ino, mode, 0, 0, 1, 0, len(data), 0, 0, 0, 0, len(name), 0]
            header = b"070701" + b"".join(f"{field:08x}".encode() for field in fields)
            output.write(header + name)
            output.write(b"\0" * ((-len(header) - len(name)) % 4))
            output.write(data)
            output.write(b"\0" * (-len(data) % 4))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--kernel", type=Path, required=True)
    parser.add_argument("--loader", type=Path, default=ROOT / "target/debug/l400-loader")
    parser.add_argument("--runtime", type=Path, default=ROOT / "target/debug/l400-runtime")
    parser.add_argument("--bpf", type=Path, default=ROOT / "target/bpfel-unknown-none/release/l400-ebpf")
    parser.add_argument("--accel", choices=["kvm", "tcg"], default="kvm")
    parser.add_argument("--output", type=Path, default=ROOT / "output/validation/kernel-vm")
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=True)
    evidence = args.output / "result.json"
    evidence.unlink(missing_ok=True)
    with tempfile.TemporaryDirectory(prefix="linux400-kernel-vm-") as directory:
        work = Path(directory)
        root = work / "root"
        root.mkdir()
        for name in ["bin", "dev", "proc", "sys", "run", "tmp", "l400"]:
            (root / name).mkdir(mode=0o755)
        copy_binary(shutil.which("busybox"), root, "/bin/busybox")
        (root / "bin/sh").symlink_to("busybox")
        copy_binary(args.loader, root, "/l400-loader")
        copy_binary(args.runtime, root, "/l400-runtime")
        (root / "etc").mkdir()
        (root / "etc/passwd").write_text("root:x:0:0:root:/root:/bin/sh\n")
        (root / "etc/group").write_text("root:x:0:\n")
        shutil.copy2(args.bpf, root / "l400-ebpf")
        subprocess.run(["cc", "-static", "-O2", "-Wall", "-Wextra", "-Werror",
                        str(ROOT / "scripts/test/fixtures/kernel_policy_probe.c"),
                        "-o", str(root / "probe")], check=True)
        init = root / "init"
        init.write_text('''#!/bin/sh
/bin/busybox --install -s /bin
mount -t proc proc /proc
mount -t sysfs sysfs /sys
mount -t devtmpfs devtmpfs /dev
mkdir -p /sys/kernel/security /sys/fs/bpf
mount -t securityfs securityfs /sys/kernel/security
mount -t bpf bpf /sys/fs/bpf
mount -t tmpfs -o mode=0755 tmpfs /l400
cat /sys/kernel/security/lsm
echo
fail() {
    tail -c 12000 /loader.log 2>/dev/null
    head -c 2500 /run/loader-status 2>/dev/null
    echo L400_KERNEL_VM_FAIL
    poweroff -f
    exit 1
}
status() { L400_RUN_DIR=/run /l400-loader --status; }
start() {
    RUST_LOG=info L400_RUN_DIR=/run L400_BPF_PATH=/l400-ebpf /l400-loader --mode full "$@" >/loader.log 2>&1 &
    loader=$!
    for attempt in $(seq 1 100); do
        if status >/current-status 2>/dev/null && grep -q 'protection_active=1' /current-status; then return 0; fi
        if ! kill -0 "$loader" 2>/dev/null; then fail; fi
        sleep 0.1
    done
    fail
}
stop() {
    kill -TERM "$loader" || fail
    wait "$loader" || fail
    status >/current-status || fail
    grep -q 'phase=stopped' /current-status || fail
    grep -q 'protection_active=0' /current-status || fail
}
/probe prepare || fail
/probe hold-root &
holder=$!
for attempt in $(seq 1 100); do
    [ -f /run/catalog-held ] && break
    kill -0 "$holder" 2>/dev/null || fail
    sleep 0.05
done
[ -f /run/catalog-held ] || fail
if L400_RUN_DIR=/run L400_BPF_PATH=/l400-ebpf /l400-loader --mode full --once >/loader.log 2>&1; then fail; fi
grep -q 'runtime is active' /loader.log || fail
status >/current-status || fail
grep -q 'protection_active=0' /current-status || fail
kill -TERM "$holder" || fail
wait "$holder"
echo 'PASS kernel loading rejects catalog held by another process'
start
/probe try-root || fail
/probe locked || fail
stop
start --service-uid 0
status >/current-status || fail
grep -q 'effective_mode=degraded' /current-status || fail
echo 'PASS attachment does not certify full'
digest=$(sha256sum /l400-ebpf | cut -d' ' -f1)
[ "${#digest}" -eq 64 ] || fail
grep -qx "bpf_sha256=$digest" /run/loader-status || fail
L400_RUN_DIR=/run /l400-loader --status-report --catalog-root /l400 >/current-report || fail
grep -qx "loader_bpf_sha256=$digest" /current-report || fail
grep -qx 'loader_full_permitted=no' /current-report || fail
echo 'PASS hash describes the original loaded artifact without granting installed status'
if L400_RUN_DIR=/run L400_BPF_PATH=/l400-ebpf /l400-loader --mode full --once >/second.log 2>&1; then fail; fi
status >/current-status || fail
grep -q 'protection_active=1' /current-status || fail
echo 'PASS duplicate loader preserves active status'
/probe active || fail
stop
/probe detached || fail
L400_RUN_DIR=/run L400_BPF_PATH=/l400-ebpf /l400-loader --mode full --once >/loader.log 2>&1 || fail
status >/current-status || fail
grep -q 'phase=stopped' /current-status || fail
grep -q 'protection_active=0' /current-status || fail
echo 'PASS once detaches before exit'
start --service-uid 1001
/probe service || fail
kill -KILL "$loader" || fail
wait "$loader"
grep -q 'protection_active=1' /run/loader-status || fail
status >/current-status || fail
grep -q 'phase=lost' /current-status || fail
grep -q 'protection_active=0' /current-status || fail
grep -q 'effective_mode=degraded' /current-status || fail
echo 'PASS killed loader invalidates stale status'
/probe detached || fail
start --service-uid 1001
stop
echo 'PASS restart after SIGKILL releases instance lock'
/probe prepare-owned || fail
L400_RUN_DIR=/run L400_BPF_PATH=/l400-ebpf /l400-loader --mode full --once --catalog-root /owned-catalog --service-uid 1001 >/loader.log 2>&1 || fail
/probe owned-lock || fail
mkdir -m 700 /guard-root /other-root || fail
start --service-uid 1001 --catalog-root /guard-root
if /l400-runtime --root /guard-root --socket /run/guard.sock --kernel-status /run/loader-status >/runtime.log 2>&1; then fail; fi
[ ! -d /guard-root/.jobs ] || fail
grep -q "bound to another" /runtime.log || fail
echo 'PASS runtime rejects mismatched service uid before recovery'
stop
start --service-uid 0 --catalog-root /guard-root
if /l400-runtime --root /other-root --socket /run/guard.sock --kernel-status /run/loader-status >/runtime.log 2>&1; then fail; fi
[ ! -d /other-root/.jobs ] || fail
grep -q "bound to another" /runtime.log || fail
echo 'PASS runtime rejects another catalog before recovery'
cp /run/loader-status /run/unsafe-status
chmod 666 /run/unsafe-status
if /l400-runtime --root /guard-root --socket /run/guard.sock --kernel-status /run/unsafe-status >/runtime.log 2>&1; then fail; fi
grep -q 'untrusted loader status' /runtime.log || fail
echo 'PASS runtime rejects writable protection report'
ln -s /run/loader-status /run/link-status
if /l400-runtime --root /guard-root --socket /run/guard.sock --kernel-status /run/link-status >/runtime.log 2>&1; then fail; fi
echo 'PASS runtime rejects symbolic protection report'
ln /run/loader-status /run/hard-status
if /l400-runtime --root /guard-root --socket /run/guard.sock --kernel-status /run/hard-status >/runtime.log 2>&1; then fail; fi
grep -q 'untrusted loader status' /runtime.log || fail
rm /run/hard-status
echo 'PASS runtime rejects multiply linked protection report'
mkfifo /run/fifo-status
if /l400-runtime --root /guard-root --socket /run/guard.sock --kernel-status /run/fifo-status >/runtime.log 2>&1; then fail; fi
grep -q 'untrusted loader status' /runtime.log || fail
echo 'PASS runtime rejects non-regular protection report' 
/l400-runtime --root /guard-root --socket /run/guard.sock --kernel-status /run/loader-status >/runtime.log 2>&1 &
runtime=$!
for attempt in $(seq 1 100); do
    grep -q 'runtime ready' /runtime.log && break
    kill -0 "$runtime" 2>/dev/null || { cat /runtime.log; fail; }
    sleep 0.05
done
grep -q 'runtime ready' /runtime.log || fail
/probe guard-client &
client=$!
for attempt in $(seq 1 100); do
    [ -f /run/guard-client-ready ] && break
    kill -0 "$client" 2>/dev/null || fail
    sleep 0.05
done
[ -f /run/guard-client-ready ] || fail
kill -KILL "$loader" || fail
wait "$loader"
for attempt in $(seq 1 100); do
    kill -0 "$runtime" 2>/dev/null || break
    sleep 0.05
done
if kill -0 "$runtime" 2>/dev/null; then fail; fi
if wait "$runtime"; then fail; fi
wait "$client" || fail
[ ! -S /run/guard.sock ] || fail
echo 'PASS runtime terminates with failure after protection loss'
if /l400-runtime --root /guard-root --socket /run/guard.sock --kernel-status /run/loader-status >/runtime.log 2>&1; then fail; fi
echo 'PASS runtime cannot restart with stale protection report'
mkdir /run/service || fail
chown 1001:1001 /run/service || fail
chmod 755 /run/service || fail
rm /run/guard-client-ready
start --service-uid 1001 --catalog-root /owned-catalog
/probe runtime-service >/runtime-service.log 2>&1 &
runtime=$!
for attempt in $(seq 1 100); do
    grep -q 'runtime ready' /runtime-service.log && break
    kill -0 "$runtime" 2>/dev/null || { cat /runtime-service.log; fail; }
    sleep 0.05
done
grep -q 'runtime ready' /runtime-service.log || fail
/probe guard-client-service &
client=$!
for attempt in $(seq 1 100); do
    [ -f /run/guard-client-ready ] && break
    kill -0 "$client" 2>/dev/null || fail
    sleep 0.05
done
[ -f /run/guard-client-ready ] || fail
echo 'PASS protected runtime serves commands under dedicated uid'
kill -KILL "$loader" || fail
wait "$loader"
for attempt in $(seq 1 100); do
    kill -0 "$runtime" 2>/dev/null || break
    sleep 0.05
done
if kill -0 "$runtime" 2>/dev/null; then fail; fi
if wait "$runtime"; then fail; fi
wait "$client" || fail
[ ! -S /run/service/guard.sock ] || fail
echo 'PASS dedicated runtime detects root loader loss'
echo L400_KERNEL_VM_PASS
poweroff -f
''')
        init.chmod(0o755)
        initramfs = work / "initramfs.gz"
        archive(root, initramfs)
        command = ["qemu-system-x86_64", "-accel", args.accel, "-cpu", "host" if args.accel == "kvm" else "max",
                   "-m", "4096", "-smp", "2",
                   "-kernel", str(args.kernel.resolve()), "-initrd", str(initramfs),
                   "-append", "console=ttyS0 rdinit=/init lsm=capability,bpf panic=1 loglevel=4",
                   "-nographic", "-no-reboot", "-nic", "none", "-monitor", "none"]
        start = time.monotonic()
        with (args.output / "console.log").open("w") as log:
            process = subprocess.Popen(command, stdout=log, stderr=subprocess.STDOUT)
            try:
                process.wait(timeout=90 if args.accel == "kvm" else 600)
            except subprocess.TimeoutExpired:
                process.kill()
                process.wait()
                raise RuntimeError("kernel VM timeout; inspect console.log")
        console = (args.output / "console.log").read_text()
        passed = process.returncode == 0 and "L400_KERNEL_VM_PASS" in console and "L400_KERNEL_VM_FAIL" not in console
        result = {"passed": passed, "scope": "real-kernel-authorities-exec-metadata-namespace-and-loader-lifecycle", "checks": len(re.findall(r"^PASS ", console, re.M)), "seconds": time.monotonic()-start,
                  "kernel_sha256": hashlib.sha256(args.kernel.read_bytes()).hexdigest(),
                  "bpf_sha256": hashlib.sha256(args.bpf.read_bytes()).hexdigest(),
                  "loader_sha256": hashlib.sha256(args.loader.read_bytes()).hexdigest(),
                  "runtime_sha256": hashlib.sha256(args.runtime.read_bytes()).hexdigest(),
                  "harness_sha256": hashlib.sha256(Path(__file__).read_bytes()).hexdigest(),
                  "probe_sha256": hashlib.sha256((ROOT / "scripts/test/fixtures/kernel_policy_probe.c").read_bytes()).hexdigest()}
        evidence.write_text(json.dumps(result, indent=2) + "\n")
        print(json.dumps(result))
        if not passed:
            print(console[-16000:])
            raise SystemExit(1)


if __name__ == "__main__":
    main()
