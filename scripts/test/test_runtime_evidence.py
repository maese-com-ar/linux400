"""Report preservation and adversarial checks for real UID integration."""
import argparse
from contextlib import redirect_stderr
import io
import json
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch

from runtime_evidence import check_order_outputs, new_report, write_report
from test_runtime_identity import fresh_namespace, private_nodes
from test_runtime_toolchain import check_count, prepare_outputs


class NativeReports(unittest.TestCase):
    def setUp(self):
        work = tempfile.TemporaryDirectory()
        self.addCleanup(work.cleanup)
        self.root = Path(work.name)
        self.cases = [("compile", "", []), ("database", "", [])]

    def test_all_outputs_preflight_before_any_command(self):
        for name in ("database.json", "database.log", "runtime-toolchain.json"):
            with self.subTest(name):
                directory = self.root / name
                directory.mkdir()
                path = directory / name
                path.write_text("previous attempt")
                with self.assertRaises(argparse.ArgumentTypeError):
                    prepare_outputs(directory, self.cases)
                self.assertEqual(list(directory.iterdir()), [path])
                self.assertEqual(path.read_text(), "previous attempt")

    def test_late_phase_collisions_abort_before_starting_workers(self):
        for file, flags in [
                ("entry-candidate.json", dict(entry=True, faults=True)),
                ("entry-candidate.json", dict(entry=True, races=True)),
                ("entry-races-initial.log", dict(entry=True, races=True)),
                ("entry-races-database-crash-reopen.json", dict(entry=True, races=True)),
                ("entry-database-crash-reopen.log", dict(entry=True)),
                ("entry-faults-orderly-reopen.log", dict(entry=True, faults=True)),
                ("close-runtime-crash-reopen.json", dict(close=True))]:
            with self.subTest(file):
                path = self.root / ("trial-order-" + file)
                path.write_text("retained")
                with self.assertRaises(argparse.ArgumentTypeError):
                    check_order_outputs(self.root / "trial.json", **flags)
                self.assertEqual(path.read_text(), "retained")
                path.unlink()

    def test_competing_order_contracts_are_rejected(self):
        with self.assertRaises(ValueError):
            check_order_outputs(self.root / "trial.json", entry=True, faults=True, races=True)

    def test_order_exercise_requires_an_unambiguous_scope_before_startup(self):
        from test_order_entry_faults import main as workers
        from test_runtime_database import main as database
        trial = ["--call", "--order-entry", "--evidence", str(self.root / "trial.json")]
        candidate = ["--order-entry-candidate", "a" * 40]
        direct = ["--runtime-socket", "unused", "--candidate", "a" * 40, "--candidate-manifest",
                  "unused", "--jobq", "TESTQ", "--evidence", str(self.root / "worker.json")]
        for main, args in [
                (database, trial + ["--order-entry-races"]),
                (database, trial + ["--order-entry-faults"]),
                (database, trial + candidate),
                (database, trial + candidate + ["--order-entry-races", "--order-entry-faults"]),
                (workers, direct),
                (workers, direct + ["--races-only", "--include-cuts"])]:
            with self.subTest(args=args), patch("sys.argv", ["probe", *args]), redirect_stderr(io.StringIO()):
                with patch("subprocess.Popen", side_effect=AssertionError("Unexpected startup")):
                    with self.assertRaises(SystemExit) as error:
                        main()
                self.assertEqual(error.exception.code, 2)
                self.assertFalse(list(self.root.iterdir()))

    def test_report_created_after_preflight_survives(self):
        path = prepare_outputs(self.root, self.cases)
        write_report(path, {"result": "failed"})
        with self.assertRaises(argparse.ArgumentTypeError):
            write_report(path, {"result": "passed"})
        self.assertEqual(json.loads(path.read_bytes()), {"result": "failed"})

    def test_links_are_not_followed_even_if_target_is_missing(self):
        target = self.root / "file"
        alias = self.root / "directory"
        alias.symlink_to(self.root, target_is_directory=True)
        link = self.root / "link"
        link.symlink_to(target)
        for path in (link, alias / "file"):
            with self.assertRaises(argparse.ArgumentTypeError):
                write_report(path, {})
        self.assertFalse(target.exists())
        self.assertTrue(link.is_symlink())

    def test_completed_report_must_have_real_checks_and_no_blockers(self):
        good = {"result": "passed", "checks": ["one", "two"]}
        report = new_report(self.root / "evidence" / "ok.json")
        write_report(report, good)
        self.assertEqual(check_count(report), 2)
        for i, mutation in enumerate([{"result": "failed"}, {"result": "partial"},
                                      {"checks": []}, {"checks": "pass"}, {"checks": [""]},
                                      {"checks": [False]}, {"blocked_checks": ["unmapped"]}]):
            with self.subTest(mutation):
                path = self.root / f"bad-{i}.json"
                write_report(path, {**good, **mutation})
                with self.assertRaises(ValueError):
                    check_count(path)


class PrivateStorage(unittest.TestCase):
    @staticmethod
    def observer(rows, status=1):
        return subprocess.CompletedProcess([], status, "\n".join(map(json.dumps, rows)))

    def test_rejects_wrong_namespace_user_or_failure(self):
        job = {"uid": 65534, "profile": "NOBODY", "job_id": "fresh"}
        rows = [{"session": job, "code": code, "message": ""} for code in
                ["CPF0000", "CPF9801", "CPF0000", "CPF0000", "CPF0000"]]
        rows[-1]["message"] = "local65534"

        def check(result):
            return fresh_namespace(result, 65534, "NOBODY", {"old"})

        self.assertEqual(check(self.observer(rows)), "fresh")
        for change in [{"session": {**job, "job_id": "old"}}, {"session": {**job, "uid": 0}},
                       {"code": "CPF9898"}, {"code": "CPF0000"}, {"message": "authenticated"}]:
            with self.subTest(change), self.assertRaises(ValueError):
                check(self.observer([rows[0], {**rows[1], **change}, *rows[2:]]))
        for result in [self.observer(rows, 0), self.observer(rows[:-1]),
                       self.observer([{**r, "session": {**job, "job_id": "old"}} for r in rows]),
                       self.observer([{**r, "message": "local0"} for r in rows])]:
            with self.assertRaises(ValueError):
                check(result)

    @patch("test_runtime_identity.run")
    def test_retained_nodes_must_be_distinct_and_private(self, run):
        nodes = ["1:10:41c0:0", "1:11:41c0:0", "1:12:41c0:0"]
        run.return_value.stdout = "\n".join(nodes)
        self.assertEqual(private_nodes("fixture", "/job"), nodes)
        for changed in (nodes[0], "1:20:41ed:0", "1:20:41c0:65534", "1:20:a1ff:0"):
            run.return_value.stdout = "\n".join(nodes[:2] + [changed])
            with self.assertRaises(ValueError):
                private_nodes("fixture", "/job")


if __name__ == "__main__":
    unittest.main()
