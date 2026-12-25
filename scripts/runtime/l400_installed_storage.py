#!/usr/bin/python3 -I
"""One-disk full installations. Never scan or import unrelated ZFS pools."""
from concurrent.futures import ThreadPoolExecutor
from contextlib import contextmanager
import hashlib
import os
from pathlib import Path
import re
import secrets
import signal
import stat
import subprocess
import sys
import tempfile
import time


RUN = Path("/run/l400")
CGROUP = Path("/sys/fs/cgroup")
ROOT = Path("/")
PROFILE = Path("/opt/l400/profile")
PATH = "/usr/local/sbin:/usr/local/bin:/opt/l400/bin:/usr/sbin:/usr/bin:/sbin:/bin"
ENV = {"PATH": PATH, "LC_ALL": "C", "HOME": "/"}
POOL_RECORD = "etc/l400/catalog.zfs"
BPF = Path("/opt/l400/hooks/l400-ebpf")
LOADER = "/opt/l400/bin/l400-loader"


def console(text):
    with open("/dev/console", "w", encoding="ascii") as stream:
        print("Linux/400 " + text, file=stream)


def require(condition, reason):
    if not condition:
        raise RuntimeError(reason)


def run(*args, timeout=60):
    return subprocess.check_output(args, env=ENV, cwd="/", stdin=subprocess.DEVNULL,
                                   text=True, timeout=timeout).strip()


def platform(mode):
    require(os.geteuid() == 0 and PROFILE.read_text().strip() == "artifact_profile=full"
            and (RUN / "boot-mode").read_text().strip() == mode, "Full boot mode required")
    require(tuple(map(int, os.uname().release.split(".")[:2])) >= (6, 11), "Kernel 6.11 or later required")
    require("bpf" in Path("/sys/kernel/security/lsm").read_text().strip().split(",")
            and Path("/sys/kernel/btf/vmlinux").stat().st_size > 0
            and BPF.stat().st_size > 0, "BPF LSM or BTF unavailable")
    require(Path("/dev/zfs").is_char_device(), "ZFS module not loaded")
    require({"memory", "pids", "cpu"}.issubset((CGROUP / "cgroup.controllers").read_text().split()),
            "Required cgroup v2 controllers not available")


def target_disk(root):
    require(root.is_absolute() and root.resolve(strict=True) == root and root.is_mount(),
            "Expected mounted operating system root")
    device = root.stat().st_dev
    part = Path(f"/sys/dev/block/{os.major(device)}:{os.minor(device)}").resolve(strict=True)
    require((part / "partition").read_text().strip() == "2" and part.name.endswith("2"),
            "Unexpected installed root partition")
    sibling = part.with_name(part.name[:-1] + "3")
    require((sibling / "partition").read_text().strip() == "3"
            and "PARTNAME=LINUX400-CATALOG" in (sibling / "uevent").read_text().splitlines(),
            "Missing catalog on the installed disk")
    path = Path("/dev", sibling.name)
    require(path.is_block_device() and not path.is_symlink(), "Missing catalog block device")
    rdev = path.stat().st_rdev
    require((sibling / "dev").read_text().strip() == f"{os.major(rdev)}:{os.minor(rdev)}",
            "Unexpected catalog device number")
    uuid = run("sfdisk", "--part-uuid", "/dev/" + part.parent.name, "3").lower()
    require(re.fullmatch("[a-f0-9]{8}(-[a-f0-9]{4}){3}-[a-f0-9]{12}", uuid), "Invalid partition identity")
    return path, uuid


def read_record(path):
    fd = os.open(path, os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK)
    with os.fdopen(fd, "rb") as file:
        meta = os.fstat(file.fileno())
        require(stat.S_ISREG(meta.st_mode) and meta.st_uid == 0 and meta.st_nlink == 1
                and not meta.st_mode & 0o077 and meta.st_size < 256, "Invalid ZFS identity file")
        return parse_record(file.read(256).decode("ascii"))


def parse_record(text):
    found = re.fullmatch(r"l400-zfs-1 (l400_[a-f0-9]{16}) ([1-9][0-9]{0,19}) "
                         r"([a-f0-9]{8}(?:-[a-f0-9]{4}){3}-[a-f0-9]{12})\n", text)
    require(found and int(found[2]) < 2**64, "Invalid Linux/400 pool record")
    return found.groups()


def validate(pool, guid, device):
    require(run("zpool", "get", "-Hpo", "value", "guid", pool) == guid, "Wrong pool GUID")
    status = run("zpool", "status", "-P", pool)
    leaves = [line.split()[0] for line in status.splitlines() if line.lstrip().startswith("/")]
    require(leaves == [str(device)] and run("zpool", "get", "-Ho", "value", "health", pool) == "ONLINE",
            "Wrong catalog device or pool health")
    for prop, expected in (("mountpoint", "legacy"), ("xattr", "sa"), ("devices", "off"), ("setuid", "off")):
        observed = run("zfs", "get", "-Ho", "value", prop, pool)
        require(observed == expected, f"Catalog requires {prop}={expected}, found {observed}")


def mount_catalog(root, pool, guid, device, new=False):
    path = root / "l400"
    require(not path.is_symlink() and not path.is_mount() and not any(path.iterdir()),
            "Refusing to hide another catalog")
    validate(pool, guid, device)
    run("mount", "-t", "zfs", pool, path)
    try:
        if new:
            path.chmod(0o700)
        info = path.stat()
        require(path.is_mount() and info.st_uid == 0 and stat.S_IMODE(info.st_mode) == 0o700
                and run("findmnt", "-n", "-o", "SOURCE", "-M", path) == pool, "Wrong catalog mount")
        with tempfile.TemporaryFile(dir=path) as probe:
            os.setxattr(probe.fileno(), "user.l400.bootprobe", b"sa", flags=os.XATTR_CREATE)
            require(os.getxattr(probe.fileno(), "user.l400.bootprobe") == b"sa", "Catalog xattr readback failed")
    except BaseException:
        run("umount", path)
        raise


def create(root):
    device, uuid = target_disk(root)
    record = root / POOL_RECORD
    if not os.path.lexists(record.parent):
        record.parent.mkdir()
        # PostgreSQL needs to traverse this directory to read pg_hba.conf.
        # The catalog identity and runtime configuration remain root-only.
        record.parent.chmod(0o755)
    parent = record.parent.lstat()
    require(not os.path.lexists(record) and record.parent.resolve() == record.parent
            and stat.S_ISDIR(parent.st_mode) and parent.st_uid == 0 and not parent.st_mode & 0o022,
            "Existing or untrusted catalog settings")
    pool = "l400_" + secrets.token_hex(8)
    run("zpool", "create", "-o", "cachefile=none", "-o", "ashift=12", "-O", "mountpoint=legacy",
        "-O", "xattr=sa", "-O", "compression=lz4", "-O", "devices=off", "-O", "setuid=off", pool, device)
    try:
        guid = run("zpool", "get", "-Hpo", "value", "guid", pool)
        text = f"l400-zfs-1 {pool} {guid} {uuid}\n"
        parse_record(text)
        with record.open("x", encoding="ascii") as stream:
            stream.write(text)
            stream.flush()
            os.fsync(stream.fileno())
        mount_catalog(root, pool, guid, device, new=True)
    except BaseException:
        run("zpool", "export", pool)
        raise


def export(root, *, expected_guid=None):
    device, uuid = target_disk(root)
    pool, guid, saved = read_record(root / POOL_RECORD)
    require(saved == uuid and (expected_guid is None or guid == expected_guid)
            and run("findmnt", "-n", "-o", "SOURCE", "-M", root / "l400") == pool,
            "Refusing to export an unrelated pool")
    validate(pool, guid, device)
    run("umount", root / "l400")
    run("zpool", "export", pool)


def enable_controllers():
    path = CGROUP / "l400"
    for directory in [CGROUP, path]:
        if directory == path:
            path.mkdir(mode=0o755, exist_ok=True)
        mode = directory.lstat()
        require(stat.S_ISDIR(mode.st_mode) and mode.st_uid == 0 and not mode.st_mode & 0o022,
                "Untrusted cgroup delegation")
        control = directory / "cgroup.subtree_control"
        control.write_text("+cpu +memory +pids\n")
        require({"memory", "pids", "cpu"}.issubset(control.read_text().split()), "Controller activation failed")


def instance(pid):
    boot = Path("/proc/sys/kernel/random/boot_id").read_text().strip()
    namespace = Path("/proc/self/ns/pid").stat().st_ino
    fields = Path(f"/proc/{pid}/stat").read_bytes().rsplit(b")", 1)[-1].split()
    require(len(fields) > 19 and fields[0] not in (b"Z", b"X", b"x"), "Installed process no longer live")
    return f"{boot}:{namespace}:{pid}:{int(fields[19])}"


def receipt(stamp, digest, identities, workers, report):
    loader, supervisor, runtime, database = identities
    require(len(set(identities)) == 4 and workers == f"L400-WORKERS-1 {loader} {runtime}\n",
            "Unexpected runtime or loader generation")
    require(all(report.get(key) == "yes" for key in ("loader_status_trusted", "loader_hooks_ok",
                "loader_policy_ok", "loader_catalog_ok", "loader_enforcement_ready", "phase3_enforcement_ready"))
            and report.get("job_cgroup_enforcement") == "active"
            and re.fullmatch("[a-f0-9]{64}", digest) and report.get("loader_bpf_sha256") == digest,
            "Unverified worker delegation, enforcement or kernel artifact")
    return f"L400PLAT1 {stamp} {digest} {loader} {supervisor} {runtime} {database}\n".encode("ascii")


def sample(pool, guid):
    # These observations are independent and must all succeed in the same
    # window. In particular, do not serialize cold binary reads behind ZFS
    # I/O or extend the validity of a receipt under load.
    commands = [
        ("findmnt", "-n", "-o", "SOURCE", "-M", "/l400"),
        ("zpool", "get", "-Hpo", "property,value", "guid,health", pool),
        ("zfs", "get", "-Ho", "value", "xattr", pool),
        (LOADER, "--status-report", "--catalog-root", "/l400"),
    ]
    with ThreadPoolExecutor(max_workers=len(commands)) as executor:
        requests = [executor.submit(run, *command, timeout=8) for command in commands]
        mount, properties, xattr, output = [request.result() for request in requests]
    require(mount == pool and sorted(properties.splitlines()) == [f"guid\t{guid}", "health\tONLINE"]
            and xattr == "sa", "Lost catalog or pool health")
    return dict(line.split("=", 1) for line in output.splitlines())


def confirm_live(loader, runtime, postgres, workers):
    # The supervisor samples all services before opening access, then renews
    # the public, non-secret record only while the original instances are live.
    from l400_maintenance import atomic
    now = time.clock_gettime(time.CLOCK_BOOTTIME)
    platform("installed")
    pool, guid, _ = read_record(ROOT / POOL_RECORD)
    report = sample(pool, guid)
    ids = tuple(instance(pid) for pid in (loader.pid, os.getpid(), runtime.pid, postgres.pid))
    data = receipt(int(now), hashlib.sha256(BPF.read_bytes()).hexdigest(), ids, workers, report)
    require(time.clock_gettime(time.CLOCK_BOOTTIME) - now < 10, "Platform verification timed out")
    atomic(RUN / "platform-live", data, mode=0o644)
    return time.monotonic() + 5


@contextmanager
def installed():
    platform("installed")
    device, uuid = target_disk(ROOT)
    pool, guid, saved = read_record(ROOT / POOL_RECORD)
    require(saved == uuid, "Unexpected catalog partition identity")
    (RUN / "platform-live").unlink(missing_ok=True)
    enable_controllers()
    run("zpool", "import", "-N", "-d", device, "-o", "cachefile=none", guid)
    try:
        mount_catalog(ROOT, pool, guid, device)
    except BaseException:
        if run("zpool", "get", "-Hpo", "value", "guid", pool) == guid:
            run("zpool", "export", pool)
        raise
    try:
        require(all((Path("/l400") / name).is_dir() for name in ["QSYS", "QGPL", "QUSRSYS"]),
                "Missing installed catalog")
        loader = subprocess.Popen([LOADER, "--mode", "full", "--service-uid", "0",
                                  "--catalog-root", "/l400"], stdin=subprocess.DEVNULL, cwd="/",
                                  env=dict(ENV, L400_RUN_DIR=str(RUN), L400_BPF_PATH="/opt/l400/hooks/l400-ebpf"))
        try:
            end = time.monotonic() + 30
            while loader.poll() is None and time.monotonic() < end:
                try:
                    status = dict(line.split("=", 1) for line in (RUN / "loader-status").read_text().splitlines())
                except FileNotFoundError:
                    status = {}
                if (status.get("phase") == "active" and status.get("protection_active") == "1"
                        and status.get("loader_instance", "").rsplit(":", 2)[-2:-1] == [str(loader.pid)]):
                    break
                time.sleep(.1)
            else:
                raise RuntimeError("Kernel loader failed to establish active protection")
            meta = Path("/l400").stat()
            require(status.get("catalog_device") == str(meta.st_dev)
                    and status.get("catalog_inode") == str(meta.st_ino)
                    and status.get("service_uid") == "0"
                    and status.get("loader_instance") == instance(loader.pid)
                    and status.get("policy_version") == "v2.8"
                    and status.get("known_gaps") == "installed-service-lease-required"
                    and status.get("bpf_sha256") == hashlib.sha256(BPF.read_bytes()).hexdigest()
                    and all(status.get(k) == "1" for k in ["btf_available", "cgroups_v2", "xattrs_supported"])
                    and len(set(status.get("attached_hooks", "").split(","))) == 25,
                    "Incomplete loader identity or platform")
            console(f"ZFS {guid} xattr=sa /l400 | BPF LSM 25 | BTF | cgroup2 cpu memory pids")
            yield loader
        finally:
            if loader.poll() is None:
                loader.send_signal(signal.SIGTERM)
                loader.wait(timeout=20)
    finally:
        export(ROOT, expected_guid=guid)
    console(f"ZFS {guid} exported /l400")


if __name__ == "__main__":
    os.umask(0o077)
    platform("install")
    if sys.argv[1:] == ["preflight"]:
        with tempfile.TemporaryDirectory(dir=RUN) as catalog:
            subprocess.run(["/opt/l400/bin/l400-loader", "--mode", "full", "--once", "--service-uid", "0",
                            "--catalog-root", catalog], check=True, timeout=45, stdin=subprocess.DEVNULL,
                           env=dict(ENV, L400_BPF_PATH="/opt/l400/hooks/l400-ebpf", L400_RUN_DIR=catalog))
    elif len(sys.argv) == 3 and sys.argv[1] in ("create", "export") and Path(sys.argv[2]).resolve() != ROOT:
        (create if sys.argv[1] == "create" else export)(Path(sys.argv[2]))
    else:
        raise SystemExit("Expected installer action")
