"""Offline checks for the installed capacity evidence reader."""
from contextlib import redirect_stderr, redirect_stdout
from copy import deepcopy
from io import StringIO
import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch

import capacity_report
from test_installed_capacity import BUDGET_MS, assess, percentile, replay, stability


def fixture():
    return {
        "id": "unit", "pool": "1234", "cpu": 4, "memory_kib": 8 * 1024**2, "postgres": "19.0", "kernel": "test",
        "before": "b"*64, "after": "b"*64, "elapsed_ns": 62 * 10**9, "committed": 3,
        "records": 4000, "spool": 20, "plan": {"records": 4000, "spool": 20, "seconds": 60},
        "rounds": [{"sessions": [f"{n:08x}" for n in range(20)], "batch": [str(n) for n in range(1, 11)],
                    "completed": [str(n) for n in range(1, 11)], "pids": list(range(300, 310)), "effects": [12]*10,
                    "last": 4, "trace": [{"step": 1, "uptime": 21, "runtime_kib": 12000, "runtime_processes": 1,
                                          "available_kib": 15000, "data_free": 50000, "catalog_free": 50000}],
                    "samples": {name: [100_000_000]*(18 if name in ("indexed", "listing") else 20)
                                for name in BUDGET_MS}}],
    }


def full_witness():
    sample = fixture()
    sample.update(elapsed_ns=86400 * 10**9, records=1_000_000, spool=1000, committed=4320)
    sample["plan"].update(records=1_000_000, spool=1000, seconds=86400)
    template, = sample["rounds"]
    sample["rounds"] = []
    for h in range(24):
        batch = [str(h*10+i+1) for i in range(10)]
        trace = [dict(step=20*i+1, uptime=20+i*300, available_kib=600*1024, runtime_processes=1,
                      runtime_kib=14000, data_free=1024**3, catalog_free=2*1024**3)
                 for i in range(h*12, (h+1)*12)]
        sample["rounds"].append(dict(template, sessions=[f"{20*h+i:08x}" for i in range(20)], batch=batch,
                                     completed=batch, last=(h+1)*240, trace=trace))
    return {"witness": sample, "storage": {"rotational": False}, "base_storage": {"rotational": False}}


class TestCapacityProtocol(unittest.TestCase):
    def test_installation_accepts_degraded_receipt_without_zfs_but_never_downgrades_a_bad_guid(self):
        import test_installed_capacity as capacity
        info = {"virtual-size": 16 * 1024**3, "format-specific": {"data": {}}}
        with TemporaryDirectory() as tmp, patch.object(capacity, "verify_digest"), \
                patch.object(capacity, "verify_receipt") as verify, \
                patch.object(capacity.subprocess, "check_output", return_value=json.dumps(info)):
            base = Path(tmp)
            receipt = base / "summary.json"
            (base / "guest.qcow2").touch()
            record = dict(iso_sha256="a" * 64, source_commit="b" * 40)
            for fields, expected in (({}, "-"), ({"catalog_pool_guid": "123"}, "123")):
                for plan in ({"seconds": 0}, None):
                    current = dict(record, operator_controls=True, console=True, **fields)
                    receipt.write_text(json.dumps(current))
                    if plan is None and fields:
                        with self.assertRaises(ValueError):
                            capacity.snapshot_source("iso", base, plan)
                    else:
                        disk, report, pool = capacity.snapshot_source("iso", base, plan)
                        self.assertEqual((disk, report, pool), (base / "guest.qcow2", current, expected))
                    verify.assert_called_with(base, "iso", "a" * 64, "b" * 40, require_kernel=bool(fields))
            for wrong in (None, "", "-", True, 3, "0", "001", str(2**64)):
                receipt.write_text(json.dumps(dict(record, catalog_pool_guid=wrong)))
                with self.assertRaisesRegex(ValueError, "Invalid installed catalog GUID"):
                    capacity.installation("iso", base)

    def test_uid_probe_demands_the_designated_degraded_guest_before_enrollment(self):
        import installed_uid_probe as uid
        ticket = "1a2bc345-62aa-4aca-8293-13fedcb79245"
        files = {"/run/probe/environment": ticket + " -\n", "/proc/cmdline": "rdinit=/probe/init",
                 "/sys/class/dmi/id/product_uuid": ticket, "/sys/class/block/vda/serial": "d03" + ticket[:10],
                 "/opt/l400/profile": "artifact_profile=degraded", "/run/l400/boot-mode": "installed\n",
                 "/run/probe/console-review": "", "/run/probe/installed_degraded_probe.py": "script"}
        state = files.copy()
        with patch.object(Path, "read_text", lambda p: state[str(p)]), \
                patch.object(Path, "is_file", lambda p: str(p) in state), \
                patch.object(Path, "exists", lambda p: str(p) in state), \
                patch.object(uid.os, "geteuid", return_value=0), patch.object(uid.os, "getppid", return_value=1), \
                patch.object(uid.os.path, "lexists", side_effect=state.__contains__), \
                patch.object(uid.os, "listdir", return_value=["lo"]) as net:
            uid.disposable()
            for key, value in files.items():
                with self.subTest(key=key), self.assertRaises(RuntimeError):
                    if key.startswith("/run/probe/") and key != "/run/probe/environment":
                        del state[key]
                    elif key == "/run/probe/environment":
                        state[key] = "abc00000-0000-4000-8000-000000000000 -"
                    else:
                        state[key] = "wrong-" + value
                    uid.disposable()
                state[key] = value
            for other in ("/run/l400/loader-status", "/etc/l400/catalog.zfs", "/run/l400/runtime.sock"):
                state[other] = "unexpected"
                with self.assertRaises(RuntimeError):
                    uid.disposable()
                del state[other]
            net.return_value = ["lo", "eth0"]
            with self.assertRaises(RuntimeError):
                uid.disposable()

    def test_degraded_application_has_an_independent_serial_and_rebuilt_probe(self):
        import test_installed_capacity as capacity

        def overlay(**options):
            with TemporaryDirectory() as stage:
                return capacity.layer(Path(stage), "case", options.pop("pool", "-"), degraded_orders=True,
                                      prior_review=options.pop("review", True), **options)

        self.assertEqual(overlay(), overlay())
        for change in ({"pool": "42"}, {"capacity": {}}, {"review": False}, {"scenario": "prepare"}):
            with self.subTest(change=change), self.assertRaises(ValueError):
                overlay(**change)
        boot = capacity.guest_command("disk", "case", orders=True)
        self.assertIn("virtio-blk-pci,drive=test,serial=d03case", boot)
        self.assertNotEqual(boot, capacity.guest_command("disk", "case"))
        for pool, report in (("42", {"operator_controls": True, "console": True}),
                             ("-", {"console": True}), ("-", {"operator_controls": True})):
            with patch.object(capacity, "installation", return_value=("disk", report, pool)):
                with self.assertRaises(ValueError):
                    capacity.snapshot_source(None, None, None)

    def test_degraded_snapshot_requires_all_checks_and_cannot_count_as_load(self):
        from installed_evidence import expected
        from test_installed_capacity import orders_receipt
        labels = expected("degraded_snapshot", "application", "degraded_shutdown")
        marker = "L400-DEGRADED-PASS "
        raw = "".join("PASS " + name + "\n" for name in labels)
        raw += marker + json.dumps(dict(id="case", pool="-", checks=labels)) + "\n"
        result = orders_receipt(raw, "case", "-")
        self.assertEqual(result["assessment"], dict(profile="degraded", application_checks=len(labels)))
        for altered in (raw.replace(labels[1], "changed", 1), raw + raw, raw + "L400-TEST-FAILED",
                        raw + "L400-CAPACITY fake", raw.replace('"case"', '"another"')):
            with self.assertRaises(ValueError):
                orders_receipt(altered, "case", "-")
        with self.assertRaises(ValueError):
            orders_receipt(raw, "case", "42")
        with TemporaryDirectory() as tmp:
            log = Path(tmp) / "guest.log"
            log.write_text(raw)
            self.assertEqual(replay(log, "case", "-", None), result)
            with self.assertRaises(RuntimeError):
                replay(log, "case", "-", fixture()["plan"])

    def test_recreated_boot_layer_covers_the_entire_plan_and_catalog(self):
        import test_installed_capacity as capacity
        plan = {"seconds": 600, "spool": 1000, "records": 1_000_000}

        def build(pool, values):
            with TemporaryDirectory() as stage:
                return capacity.layer(Path(stage), "ticket", pool, capacity=values)

        first = build("42", plan)
        self.assertEqual(first, build("42", dict(reversed(list(plan.items())))))
        self.assertNotEqual(first, build("42", dict(plan, seconds=601)))
        self.assertNotEqual(first, build("-", plan))

    def test_inputs_cannot_change_after_the_install_or_before_replay(self):
        import test_installed_capacity as capacity
        report = dict(qemu_version="QEMU 11.2.0", platform_inputs=dict(emulator_sha256="a"*64))
        fields = dict(kernel_sha256="1"*64, original_initrd_sha256="2"*64, initrd_sha256="3"*64,
                      layer_sha256="4"*64, probe_sha256="5"*64, boot_flags="lsm=bpf")
        result = dict(**fields, hypervisor=report["qemu_version"], emulator_sha256="a"*64,
                      argv=["-append", "lsm=bpf"])
        capacity.check_inputs(result, report, fields)
        for name in list(fields) + ["hypervisor", "emulator_sha256", "argv"]:
            changed = dict(result, **{name: "f"*64})
            with self.subTest(name=name), self.assertRaises(ValueError):
                capacity.check_inputs(changed, report, fields)

    def test_capacity_replay_requires_both_local_disks_and_exact_virtual_machine(self):
        import uuid
        import test_installed_capacity as capacity

        disk = Path("/test/guest.qcow2")
        output = Path("/test/evidence")
        ticket = str(uuid.uuid4())
        storage = dict(filesystem="ext4", rotational=False)
        record = dict(network="none", witness=dict(id=ticket, pool='1234'),
                      virtual_disk="16 GiB qcow2, virtio, disposable snapshot",
                      layer_sha256="f"*64, storage=storage, base_storage=storage,
                      probe_sha256=capacity.digest(Path(__file__).with_name("installed_capacity_probe.py")),
                      argv=capacity.guest_command(disk, ticket) +
                      ["-kernel", "/test/evidence/tmp/kernel", "-initrd", "/test/evidence/tmp/initrd",
                       "-append", capacity.BOOT + "lsm=landlock,lockdown,bpf"])
        with patch.object(capacity, "storage_info", return_value=storage):
            capacity.check_platform(record, disk, output)
            for changed in (dict(network="on"), dict(probe_sha256="a"*64),
                            dict(base_storage=dict(storage, rotational=True)),
                            dict(argv=record["argv"] + ["-smp", "4"]),
                            dict(argv=record["argv"][:-1] + [capacity.BOOT + "lsm=landlock"]),
                            dict(argv=[word.replace("8192", "4096") for word in record["argv"]]),
                            dict(argv=[word.replace("snapshot=on", "snapshot=off") for word in record["argv"]])):
                with self.assertRaises(ValueError):
                    capacity.check_platform(dict(record, **changed), disk, output)
            with self.assertRaises(ValueError):
                capacity.check_platform(record, disk.with_name("other.qcow2"), output)
        invalid = full_witness()
        invalid["base_storage"]["rotational"] = True
        self.assertEqual(stability(invalid)["review"], ["ssd-unconfirmed"])

    def test_plan_and_times_must_be_exact_integers(self):
        for key in ("records", "spool", "elapsed_ns", "committed", "memory_kib", "cpu"):
            sample = fixture()
            sample[key] = float(sample[key])
            with self.assertRaises(ValueError):
                assess(sample, sample["plan"], "unit", "1234")
        with TemporaryDirectory() as name:
            sample = fixture()
            log = Path(name) / "guest.log"
            duplicate = json.dumps(sample).replace('"cpu": 4', '"cpu": 1, "cpu": 4')
            log.write_text("L400-CAPACITY " + duplicate + "\n")
            with self.assertRaises(ValueError):
                replay(log, "unit", "1234", sample["plan"])

    def test_stability_requires_full_trace_physical_storage_and_capacity(self):
        sample = full_witness()
        original = deepcopy(sample)
        self.assertTrue(stability(sample)["eligible_for_independent_review"])
        self.assertEqual(sample, original)
        for key, value, reason in [
                ("available_kib", 512*1024-1, "available-memory"), ("runtime_processes", 2, "service-process-count"),
                ("data_free", 512*1024**2-1, "data_free"), ("catalog_free", 512*1024**2-1, "catalog_free")]:
            changed = deepcopy(sample)
            changed["witness"]["rounds"][2]["trace"][4][key] = value
            self.assertEqual(stability(changed)["review"], [reason])
        sample["storage"]["rotational"] = None
        self.assertEqual(stability(sample)["review"], ["ssd-unconfirmed"])
        sample["witness"]["rounds"][-1]["trace"].pop()
        self.assertIn("coverage", stability(sample)["review"])

    def test_growth_and_isolated_peak_are_distinguished(self):
        sample = full_witness()
        sample["witness"]["rounds"][1]["trace"][4]["runtime_kib"] += 90*1024
        self.assertEqual(stability(sample)["review"], [])
        for i, wave in enumerate(sample["witness"]["rounds"][2:8]):
            for point in wave["trace"]:
                point["runtime_kib"] += i * 4096
        self.assertEqual(stability(sample)["review"], ["rss-growth"])
        partial = {"witness": fixture(), "storage": {"rotational": False}, "base_storage": {"rotational": False}}
        self.assertIn("partial-duration", stability(partial)["review"])
        self.assertIn("reduced-dataset", stability(partial)["review"])

    def test_nearest_rank_and_strict_positive_nanoseconds(self):
        self.assertEqual(percentile([i * 1_000_000 for i in range(20, 0, -1)]), 19)
        for values in [[], [None], [1, True], [1, 0], [-1], [1.0], "text"]:
            with self.assertRaises(ValueError):
                percentile(values)

    def test_reduced_and_partial_duration_are_explicit_and_budget_cannot_be_faked(self):
        sample = fixture()
        summary = assess(sample, sample["plan"], "unit", "1234")
        self.assertFalse(summary["reference_dataset"] or summary["full_duration"] or summary["exceeded"])
        self.assertEqual(summary["rolled_back"], 1)
        self.assertEqual(summary["resources"]["runtime_kib"]["high"], 12000)
        sample["rounds"][0]["samples"]["echo80"][:2] = [100_000_001]*2
        self.assertEqual(assess(sample, sample["plan"], "unit", "1234")["exceeded"], ["echo80"])

    def test_elapsed_time_alone_cannot_cover_a_day_or_a_gap_in_observations(self):
        sample = fixture()
        sample["elapsed_ns"] = 86400 * 10**9
        self.assertFalse(assess(sample, sample["plan"], "unit", "1234")["full_duration"])
        sample["plan"]["seconds"] = 86400
        with self.assertRaises(ValueError):
            assess(sample, sample["plan"], "unit", "1234")
        sample["plan"]["seconds"] = 600
        wave = sample["rounds"][0]
        wave["last"] = 40
        sample["committed"] = 30
        wave["trace"].append(dict(wave["trace"][0], uptime=480, step=31))
        with self.assertRaises(ValueError):
            assess(sample, sample["plan"], "unit", "1234")
        wave["trace"][1].update(uptime=321, step=21, runtime_kib=12500)
        summary = assess(sample, sample["plan"], "unit", "1234")
        self.assertEqual(summary["resources"]["runtime_kib"], dict(first=12000, last=12500, low=12000, high=12500))

    def test_changed_lifecycle_and_partial_results_are_rejected(self):
        for field, value in [("sessions", ["a"*8]*20), ("batch", ["1"]*10), ("effects", [11]*10),
                             ("completed", []), ("pids", [1]*10), ("samples", {}), ("last", 9), ("trace", [])]:
            sample = fixture()
            sample["rounds"][0][field] = value
            with self.assertRaises(ValueError, msg=field):
                assess(sample, sample["plan"], "unit", "1234")
        for field, value in [("before", "a"*64), ("spool", 19), ("committed", 4), ("elapsed_ns", 1),
                             ("cpu", 1), ("id", "other"), ("pool", "other"), ("memory_kib", 2048)]:
            sample = fixture()
            sample[field] = value
            with self.assertRaises(ValueError, msg=field):
                assess(sample, sample["plan"], "unit", "1234")

    def test_failed_or_repeated_serial_receipt_is_never_a_pass(self):
        with TemporaryDirectory() as root:
            log = Path(root, "guest.log")
            sample = fixture()
            line = "L400-CAPACITY " + json.dumps(sample) + "\r\n"
            log.write_text(line)
            self.assertEqual(replay(log, "unit", "1234", sample["plan"])["witness"], sample)
            for text in ["", line*2, line+"L400-TEST-FAILED\n"]:
                log.write_text(text)
                with self.assertRaises(RuntimeError):
                    replay(log, "unit", "1234", sample["plan"])


class TestCapacityReport(unittest.TestCase):
    def test_round_peaks_stay_visible_without_replacing_the_global_percentile(self):
        sample = full_witness()
        witness = sample["witness"]
        wave = witness["rounds"][4]
        wave["samples"] = deepcopy(wave["samples"])
        wave["samples"]["indexed"][:2] = [1_000_000_000, 1_000_000_001]
        wave["samples"]["echo80"][0] = 400_000_000
        before = deepcopy(witness)
        rows = capacity_report.breakdown(witness)
        self.assertEqual(witness, before)
        self.assertEqual(len(rows), 24)
        self.assertEqual(rows[4]["round"], 5)
        self.assertEqual(rows[4]["latency"]["indexed"], dict(
            samples=18, max_ms=1000.000001, p95_ms=1000.000001, over_limit=1, p95_exceeded=True))
        self.assertEqual(rows[4]["latency"]["echo80"], dict(
            samples=20, max_ms=400, p95_ms=100, over_limit=1, p95_exceeded=False))
        self.assertFalse(rows[3]["latency"]["indexed"]["p95_exceeded"])
        self.assertFalse(stability(sample)["review"])
        self.assertEqual(sum(row["jobs"] for row in rows), 240)
        self.assertEqual(sum(row["committed"] for row in rows), witness["committed"])

    def test_rollback_sequence_continues_across_rounds_and_empty_traces_stay_empty(self):
        witness = fixture()
        wave, = witness["rounds"]
        wave["last"] = 3
        second = dict(wave, last=8, trace=[dict(wave["trace"][0], step=4, uptime=90, runtime_kib=14000)])
        witness["rounds"].extend([second, dict(second, trace=[])])
        rows = capacity_report.breakdown(witness)
        self.assertEqual([(r["transactions"], r["committed"], r["rolled_back"]) for r in rows],
                         [(3, 3, 0), (5, 3, 2), (0, 0, 0)])
        self.assertEqual(rows[1]["resources"]["runtime_median_kib"], 14000)
        self.assertEqual(rows[2]["resource_samples"], 0)
        self.assertNotIn("resources", rows[2])

    def test_report_preserves_reference_partial_latency_and_stability_decisions(self):
        with TemporaryDirectory() as root:
            base = Path(root).resolve()
            args = ["--iso", root, "--install", root, "--evidence-dir", root, "--seconds"]
            for issue, code in [("reduced", 0), ("latency", 1), ("memory", 1), ("none", 0)]:
                with self.subTest(issue=issue):
                    result = full_witness()
                    if issue == "reduced":
                        result["witness"] = fixture()
                    witness = result["witness"]
                    if issue == "latency":
                        for wave in witness["rounds"]:
                            wave["samples"]["echo132"][:2] = [100_000_001] * 2
                    if issue == "memory":
                        witness["rounds"][3]["trace"][1]["available_kib"] = 500 * 1024
                    plan = witness["plan"]
                    summary = assess(witness, plan, witness["id"], witness["pool"])
                    result.update(assessment=summary, source_commit="a"*40, iso_sha256="b"*64, log_sha256="c"*64)
                    extra = ["--quick"] if issue == "reduced" else []
                    with patch.object(capacity_report, "verify", return_value=result) as verify, \
                            redirect_stdout(StringIO()) as output:
                        self.assertEqual(capacity_report.main(args + [str(plan["seconds"])] + extra), code)
                    verify.assert_called_once_with(base, base, base, plan)
                    report = json.loads(output.getvalue())
                    self.assertEqual(report["assessment"], summary)
                    self.assertEqual(report["stability"], stability(result))
                    self.assertEqual(report["iso_sha256"], result["iso_sha256"])
                    if issue == "reduced":
                        self.assertIn("partial-duration", report["stability"]["review"])

    def test_no_report_for_changed_inputs_or_an_invalid_duration(self):
        with TemporaryDirectory() as root:
            args = ["--iso", root, "--install", root, "--evidence-dir", root, "--seconds"]
            for seconds in ("-1", "86401", "600"):
                with patch.object(capacity_report, "verify", side_effect=ValueError("changed")) as verify, \
                        redirect_stdout(StringIO()) as output, redirect_stderr(StringIO()), \
                        self.assertRaises(SystemExit) as error:
                    capacity_report.main(args + [seconds])
                self.assertEqual(error.exception.code, 2)
                self.assertEqual(verify.call_count, int(seconds == "600"))
                self.assertEqual(output.getvalue(), "")


if __name__ == "__main__":
    unittest.main()
