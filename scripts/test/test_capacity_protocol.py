"""Offline checks for the installed capacity evidence reader."""
import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest

from test_installed_capacity import BUDGET_MS, assess, percentile, replay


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


class TestCapacityProtocol(unittest.TestCase):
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


if __name__ == "__main__":
    unittest.main()
