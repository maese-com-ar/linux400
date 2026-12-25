#!/usr/bin/env python3
"""Measure N03–N05 or verify the degraded application on a separate installed snapshot."""
import argparse
import hashlib
import json
import math
import os
from pathlib import Path
import re
import shutil
from statistics import median
import subprocess
import tempfile
import uuid

from installed_evidence import transcript
from test_ci_iso_install import verify_digest, verify_receipt
from test_installed_kernel import digest, layer
from workday_review import read, unique_keys

BUDGET_MS = {"echo80": 100, "echo132": 100, "navigation80": 100, "navigation132": 100,
             "indexed": 1000, "listing": 1000}
RESOURCES = ("runtime_kib", "runtime_processes", "data_free", "available_kib", "catalog_free")
BOOT = "console=ttyS0,115200 quiet l400.installed=1 root=/dev/vda2 rw rdinit=/probe/init "


def percentile(values):
    if not isinstance(values, list) or not values or any(type(n) is not int or n <= 0 for n in values):
        raise ValueError("Invalid elapsed nanoseconds")
    return sorted(values)[math.ceil(len(values) * .95) - 1] / 1_000_000


def assess(witness, plan, ticket, pool):
    """Compute the result from raw timings and observations, never a guest PASS flag."""
    if (set(plan) != {"records", "spool", "seconds"} or any(type(n) is not int for n in plan.values())
            or any(type(witness[k]) is not int for k in ("cpu", "memory_kib", "records", "spool", "elapsed_ns", "committed"))
            or (plan["records"], plan["spool"]) not in ((4000,20), (1_000_000,1000))
            or not 0 <= plan["seconds"] <= 86400
            or witness["id"] != ticket or witness["pool"] != pool or witness["plan"] != plan
            or witness["cpu"] != 4 or not 7 * 1024**2 <= witness["memory_kib"] <= 8 * 1024**2
            or not witness["postgres"].startswith("19.") or not witness["kernel"]
            or witness["spool"] != plan["spool"] or witness["records"] != plan["records"]
            or not re.fullmatch(r"[0-9a-f]{64}", witness["before"]) or witness["before"] != witness["after"]
            or witness["elapsed_ns"] < plan["seconds"] * 10**9 or not witness["rounds"]):
        raise ValueError("Missing capacity, platform or restart evidence")
    observed = set()
    operators = set()
    trace = []
    last = 0
    samples = {key: [] for key in BUDGET_MS}
    for wave in witness["rounds"]:
        if (len(set(wave["sessions"])) != 20 or len(wave["sessions"]) != 20
                or operators.intersection(wave["sessions"])
                or any(not re.fullmatch("[a-f0-9]{8}", token) for token in wave["sessions"])
                or len(wave["batch"]) != 10 or len(set(wave["batch"])) != 10
                or any(not n.isdecimal() or int(n) <= 0 for n in wave["batch"])
                or len(wave["pids"]) != 10 or len(set(wave["pids"])) != 10
                or any(type(n) is not int or n <= 1 for n in wave["pids"])
                or sorted(wave["batch"]) != sorted(wave["completed"])
                or wave["effects"] != [12] * 10 or observed.intersection(wave["batch"])
                or set(wave["samples"]) != set(BUDGET_MS)):
            raise ValueError("Missing concurrent sessions, jobs or unique batch effects")
        observed.update(wave["batch"])
        operators.update(wave["sessions"])
        if type(wave["last"]) is not int or wave["last"] < last or (wave["last"] > last and not wave["trace"]):
            raise ValueError("Missing workload observations")
        for point in wave["trace"]:
            if (any(type(point[k]) is not int or point[k] <= 0 for k in (*RESOURCES, "step", "uptime"))
                    or not last < point["step"] <= wave["last"]
                    or trace and (point["uptime"] <= trace[-1]["uptime"] or point["step"] <= trace[-1]["step"])):
                raise ValueError("Invalid resource observation")
            trace.append(point)
        last = wave["last"]
        for metric, values in wave["samples"].items():
            if len(values) != (18 if metric in ("indexed", "listing") else 20):
                raise ValueError("Insufficient latency samples")
            percentile(values)
            samples[metric].extend(values)
    p95 = {key: percentile(values) for key, values in samples.items()}
    if (witness["committed"] != last-last//4 or (plan["seconds"] >= 300 and last < plan["seconds"]//30)
            or len(trace) < plan["seconds"]//360
            or len(witness["rounds"]) < plan["seconds"]//3600
            or any(now["uptime"] - old["uptime"] > 420 for old, now in zip(trace, trace[1:]))):
        raise ValueError("Missing mixed workload transactions")
    scale = plan["records"] == 1_000_000 and plan["spool"] == 1000
    failures = [key for key in BUDGET_MS if p95[key] > BUDGET_MS[key]]
    resources = {}
    for metric in RESOURCES:
        if trace:
            values = [point[metric] for point in trace]
            resources[metric] = dict(first=values[0], last=values[-1], low=min(values), high=max(values))
    return {"reference_dataset": scale, "p95_ms": p95, "exceeded": failures,
            "sample_counts": {key: len(v) for key, v in samples.items()},
            "full_duration": plan["seconds"] == 86_400, "completed_jobs": len(observed),
            "resources": resources,
            "resource_samples": len(trace), "transactions": last, "committed": witness["committed"],
            "rolled_back": last//4}


def stability(result):
    """Review a verified serial receipt without changing its stored assessment."""
    witness = result["witness"]
    summary = assess(witness, witness["plan"], witness["id"], witness["pool"])
    trace = [point for wave in witness["rounds"] for point in wave["trace"]]
    problems = []
    if not summary["reference_dataset"]:
        problems.append("reduced-dataset")
    if not summary["full_duration"]:
        problems.append("partial-duration")
    if (result["storage"]["rotational"] is not False
            or result["base_storage"]["rotational"] is not False):
        problems.append("ssd-unconfirmed")
    if summary["exceeded"]:
        problems.append("latency")
    hours = {}
    span = 0
    if trace:
        first = trace[0]["uptime"]
        span = trace[-1]["uptime"] - first
        for point in trace:
            hours.setdefault((point["uptime"] - first) // 3600, []).append(point["runtime_kib"])
        if any(point["runtime_processes"] != 1 for point in trace):
            problems.append("service-process-count")
        if min(p["available_kib"] for p in trace) < 512 * 1024:
            problems.append("available-memory")
        for key in ("data_free", "catalog_free"):
            if min(p[key] for p in trace) < 512 * 1024**2:
                problems.append(key)
    if summary["full_duration"] and (span < 86400 - 420 or span > witness["elapsed_ns"] // 10**9 + 1
                                    or any(len(hours.get(h, [])) < 8 for h in range(24))):
        problems.append("coverage")
    # Median over comparable hours, keeping the raw witness for independent review.
    rss = [median(values) for values in hours.values() if len(values) >= 8]
    if len(rss) >= 6 and (rss[-1] - rss[0] > 64 * 1024 or any(
            window[-1] - window[0] > 16 * 1024 and all(b > a for a, b in zip(window, window[1:]))
            for i in range(len(rss)-5) for window in [rss[i:i+6]])):
        problems.append("rss-growth")
    return {"resource_span_seconds": span, "hourly_median_rss_kib": rss,
            "review": problems, "eligible_for_independent_review": not problems}


def orders_receipt(raw, ticket, pool):
    marker = "L400-DEGRADED-PASS "
    if pool != "-" or "L400-TEST-FAILED" in raw or "L400-CAPACITY " in raw:
        raise ValueError("Expected only a degraded application snapshot")
    line, checks = transcript(raw.splitlines(), marker, "degraded_snapshot", "application", "degraded_shutdown")
    witness = json.loads(line.removeprefix(marker), object_pairs_hook=unique_keys)
    if witness != {"id": ticket, "pool": pool, "checks": checks}:
        raise ValueError("Degraded snapshot does not match the guest checks")
    return {"assessment": {"profile": "degraded", "application_checks": len(checks)}, "witness": witness}


def replay(log, ticket, pool, plan):
    raw = log.read_text(errors="replace").replace("\r", "")
    if plan is None:
        return orders_receipt(raw, ticket, pool)
    if "L400-TEST-FAILED" in raw or "L400-DEGRADED-PASS " in raw or raw.count("L400-CAPACITY ") != 1:
        raise RuntimeError(f"Missing capacity result. Inspect {log}")
    witness = json.loads(raw.split("L400-CAPACITY ")[1].splitlines()[0], object_pairs_hook=unique_keys)
    return {"assessment": assess(witness, plan, ticket, pool), "witness": witness}


def installation(iso, install):
    report = read(install / "summary.json")
    verify_digest(iso, report["iso_sha256"])
    # The installer records a GUID only on ZFS. "-" is the probe protocol
    # marker for a missing pool, never a legal value in a full IPL receipt.
    pool = report.get("catalog_pool_guid", "-")
    if "catalog_pool_guid" in report and (not isinstance(pool, str)
            or not re.fullmatch("[1-9][0-9]{0,19}", pool) or int(pool) >= 2**64):
        raise ValueError("Invalid installed catalog GUID")
    verify_receipt(install, iso, report["iso_sha256"], report["source_commit"], require_kernel=pool != "-")
    disk = install / "guest.qcow2"
    if not disk.is_file() or disk.is_symlink() or "," in str(disk):
        raise ValueError("Expected a disposable installation")
    image = json.loads(subprocess.check_output(["qemu-img", "info", "--output=json", "-f", "qcow2", disk]))
    if (image["virtual-size"] != 16 * 1024**3 or "backing-filename" in image
            or "data-file" in image["format-specific"]["data"]):
        raise ValueError("Expected a self-contained 16 GiB test disk")
    return disk, report, pool


def storage_info(path):
    fields = subprocess.check_output(["findmnt", "-n", "-o", "SOURCE,FSTYPE", "-T", path], text=True).split()
    rotational = None
    if len(fields) == 2 and fields[0].startswith("/dev/"):
        flag = subprocess.run(["lsblk", "-ndo", "ROTA", fields[0]], capture_output=True, text=True)
        if flag.returncode == 0 and flag.stdout.strip() in ("0", "1"):
            rotational = flag.stdout.strip() == "1"
    return {"filesystem": fields[-1] if fields else None, "rotational": rotational}


def check_platform(result, disk, output, *, orders=False):
    """Require the original disk and snapshot locations and the selected probe."""
    probe = "installed_degraded_probe.py" if orders else "installed_capacity_probe.py"
    if (result["network"] != "none" or result["virtual_disk"] != "16 GiB qcow2, virtio, disposable snapshot"
            or result["probe_sha256"] != digest(Path(__file__).with_name(probe))
            or not re.fullmatch(r"[a-f0-9]{64}", result["layer_sha256"])
            or result["storage"] != storage_info(output) or result["base_storage"] != storage_info(disk)):
        raise ValueError("Changed guest probe or local storage")
    invocation = result["argv"]
    ticket = result["witness"]["id"]
    if not isinstance(ticket, str) or str(uuid.UUID(ticket, version=4)) != ticket:
        raise ValueError("Invalid capacity run identifier")
    prefix = guest_command(disk, ticket, orders=orders)
    if (not isinstance(invocation, list) or invocation[:len(prefix)] != prefix
            or len(invocation) != len(prefix) + 6 or invocation[len(prefix)::2] != ["-kernel", "-initrd", "-append"]
            or not all(isinstance(x, str) and x for x in invocation)):
        raise ValueError("Changed capacity machine or disk")
    kernel, initrd, flags = invocation[-5::2]
    stage = Path(kernel).parent
    if (stage.parent != output or Path(kernel) != stage / "kernel" or Path(initrd) != stage / "initrd"
            or not flags.startswith(BOOT) or not re.fullmatch(r"(?:lsm=[a-z0-9_,]+)?", flags[len(BOOT):])
            or (result["witness"]["pool"] != "-" and "bpf" not in flags[len(BOOT):].removeprefix("lsm=").split(","))):
        raise ValueError("Unexpected capacity boot parameters")


def guest_command(disk, ticket, *, orders=False):
    serial = "d03" if orders else "n03"
    return ["qemu-system-x86_64", "-accel", "kvm", "-cpu", "host", "-m", "8192", "-smp", "4",
            "-machine", "q35", "-nic", "none", "-monitor", "none", "-display", "none", "-no-reboot",
            "-serial", "stdio", "-uuid", ticket, "-drive", f"if=none,id=test,format=qcow2,snapshot=on,file={disk}",
            "-device", f"virtio-blk-pci,drive=test,serial={serial}{ticket[:10]}"]


def emulator(report):
    """The load snapshot uses a direct kernel boot under the installation's QEMU."""
    binary = shutil.which("qemu-system-x86_64")
    if binary is None:
        raise ValueError("QEMU is required")
    banner = subprocess.check_output([binary, "--version"], text=True, timeout=15).splitlines()[0]
    sha = digest(Path(binary))
    if ("platform_inputs" in report and
            (report["platform_inputs"]["emulator_sha256"] != sha or report["qemu_version"] != banner)):
        raise ValueError("QEMU differs from the installed guest")
    return {"hypervisor": banner, "emulator_sha256": sha}


def boot_inputs(iso, stage, ticket, pool, plan, *, log=subprocess.DEVNULL):
    """Replay the same source, kernel, early boot and probe overlay without executing the guest."""
    subprocess.run(["xorriso", "-osirrox", "on", "-indev", iso,
                    "-extract", "/boot/vmlinuz", stage / "kernel",
                    "-extract", "/boot/initramfs.img", stage / "initrd",
                    "-extract", "/boot/grub/grub.cfg", stage / "grub.cfg"],
                   check=True, timeout=120, stdout=log, stderr=subprocess.STDOUT)
    flags = set(re.findall(r"\blsm=[a-z0-9_,]+", (stage / "grub.cfg").read_text()))
    if len(flags) > 1 or (pool != "-" and (not flags or "bpf" not in next(iter(flags))[4:].split(","))):
        raise ValueError("Ambiguous or missing LSM configuration")
    if plan is None:
        probe = "installed_degraded_probe.py"
        payload = layer(stage, ticket, pool, prior_review=True, degraded_orders=True)
    else:
        probe = "installed_capacity_probe.py"
        payload = layer(stage, ticket, pool, capacity=plan)
    initrd = stage / "initrd"
    original = digest(initrd)
    initrd.chmod(0o600)
    with initrd.open("ab") as stream:
        stream.write(payload)
    return dict(kernel_sha256=digest(stage / "kernel"), original_initrd_sha256=original, initrd_sha256=digest(initrd),
                layer_sha256=hashlib.sha256(payload).hexdigest(), boot_flags=BOOT + next(iter(flags), ""),
                probe_sha256=digest(stage / "probe" / probe))


def check_inputs(result, report, inputs):
    if result["argv"][-1] != inputs["boot_flags"] or any(result.get(k) != v for k, v in inputs.items()):
        raise ValueError("Capacity kernel, initramfs or probe changed")
    if "platform_inputs" in report and (result["emulator_sha256"] != report["platform_inputs"]["emulator_sha256"]
                                        or result["hypervisor"] != report["qemu_version"]):
        raise ValueError("QEMU differs from the installation record")


def snapshot_source(iso, install, plan):
    disk, report, pool = installation(iso, install)
    if plan is None and (pool != "-" or not report.get("operator_controls") or not report.get("console")):
        raise ValueError("Degraded orders require previous terminal and console checks")
    return disk, report, pool


def verify(iso, install, output, plan):
    disk, report, pool = snapshot_source(iso, install, plan)
    result = read(output / "RESULT.json")
    check_platform(result, disk, output, orders=plan is None)
    log = output / "guest.log"
    if (result["iso_sha256"] != report["iso_sha256"] or result["source_commit"] != report["source_commit"]
            or digest(disk) != result["disk_sha256"] or digest(log) != result["log_sha256"]):
        raise ValueError("Changed artifacts or serial evidence")
    with tempfile.TemporaryDirectory() as tmp:
        inputs = boot_inputs(iso, Path(tmp), result["witness"]["id"], pool, plan)
    check_inputs(result, report, inputs)
    computed = replay(log, result["witness"]["id"], pool, plan)
    if any(result[key] != value for key, value in computed.items()):
        raise ValueError("Changed observations or assessment")
    return result


def run(iso, install, output, plan):
    if os.geteuid() == 0 or not os.access("/dev/kvm", os.R_OK | os.W_OK):
        raise ValueError("Use an unprivileged account with KVM access")
    disk, report, pool = snapshot_source(iso, install, plan)
    qemu = emulator(report)
    output.mkdir(parents=True)
    if shutil.disk_usage(output).free < 10 * 1024**3:
        raise ValueError("Insufficient snapshot space")
    log = output / "guest.log"
    storage = storage_info(output)
    base_storage = storage_info(disk)
    ticket = str(uuid.uuid4())
    original = digest(disk)
    with tempfile.TemporaryDirectory(dir=output) as td:
        stage = Path(td)
        with (output / "extract.log").open("xb") as out:
            inputs = boot_inputs(iso, stage, ticket, pool, plan, log=out)
        args = guest_command(disk, ticket, orders=plan is None) + [
            "-kernel", str(stage / "kernel"), "-initrd", str(stage / "initrd"),
            "-append", inputs["boot_flags"],
        ]
        with log.open("xb") as out:
            subprocess.run(args, stdin=subprocess.DEVNULL, stdout=out, stderr=subprocess.STDOUT,
                           timeout=1800 if plan is None else plan["seconds"] + 3600, check=True, env=dict(os.environ, TMPDIR=str(stage)))
    if emulator(report) != qemu:
        raise RuntimeError("QEMU changed during the observation")
    if digest(disk) != original:
        raise RuntimeError("Original installation changed")
    result = replay(log, ticket, pool, plan)
    result.update(source_commit=report["source_commit"], iso_sha256=report["iso_sha256"], disk_sha256=original,
                  log_sha256=digest(log), **inputs,
                  storage=storage, base_storage=base_storage, argv=args,
                  virtual_disk="16 GiB qcow2, virtio, disposable snapshot", network="none",
                  **qemu)
    check_inputs(result, report, inputs)
    check_platform(result, disk, output, orders=plan is None)
    (output / "RESULT.json").write_text(json.dumps(result, indent=2, sort_keys=True) + "\n")
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--iso", required=True, type=Path)
    parser.add_argument("--install", required=True, type=Path)
    parser.add_argument("--evidence-dir", required=True, type=Path)
    parser.add_argument("--degraded-orders", action="store_true",
                        help="Test the installed degraded application separately from load measurements")
    parser.add_argument("--quick", action="store_true", help="Exercise the same paths at reduced scale")
    parser.add_argument("--verify-only", action="store_true", help="Recompute results from saved serial output")
    parser.add_argument("--seconds", default=0, type=int, help="Minimum mixed load time after preparation, 86400 for N05")
    args = parser.parse_args()
    if not 0 <= args.seconds <= 86_400:
        parser.error("Expected 0..86400 seconds")
    os.umask(0o077)
    plan = {"records": 4000 if args.quick else 1_000_000, "spool": 20 if args.quick else 1000, "seconds": args.seconds}
    if args.degraded_orders:
        if args.quick or args.seconds:
            parser.error("Do not combine application checks with load measurements")
        plan = None
    operation = verify if args.verify_only else run
    result = operation(args.iso.resolve(strict=True), args.install.resolve(strict=True), args.evidence_dir.resolve(), plan)
    print(json.dumps(result["assessment"], sort_keys=True))
    if plan is None:
        return
    review = stability(result)
    print(json.dumps(review, sort_keys=True))
    if result["assessment"]["exceeded"]:
        raise SystemExit("Measured latency exceeded the N04 reference")
    if plan["seconds"] == 86_400 and review["review"]:
        raise SystemExit("N05 requires review of " + ", ".join(review["review"]))


if __name__ == "__main__":
    main()
