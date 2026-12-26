"""Synthetic negative examples for offline review. Never a guest receipt."""

import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest

from candidate_live import review
from test_ci_iso_boot import DEMO, LOGIN, digest, guest_arguments, replay, visible_text


class TestCandidateLive(unittest.TestCase):
    def setUp(self):
        temporary = TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.base = Path(temporary.name).resolve()
        self.iso = self.base / "live.iso"
        self.iso.write_bytes(b"test")
        self.code = self.base / "OVMF_CODE_4M.fd"
        self.install = {"install_argv": guest_arguments(self.iso, self.code, self.base / "vars", accel="kvm")}
        tools = {"commands": {"qemu-system-x86_64": dict(sha256="1"*64, banner="qemu")},
                 "firmware_sha256": {"OVMF_CODE_4M.fd": "2"*64, "OVMF_VARS_4M.fd": "3"*64}}
        self.info = {"source_commit": "0"*40, "iso_sha256": digest(self.iso), "host_tools": tools}

    def check(self, profile="degraded"):
        return review(self.base, profile, self.iso, self.info, self.install)

    def sample(self, demo):
        work = self.base / ("live-postgres" if demo else "live")
        work.mkdir()
        report = dict(status="passed", accel="kvm", pinned=True, postgres_demo=demo,
                      source_commit=self.info["source_commit"], iso_sha256=self.info["iso_sha256"],
                      arguments=guest_arguments(self.iso, self.code, work / "OVMF_VARS.fd", accel="kvm"),
                      qemu_version="qemu", qemu_sha256="1"*64, firmware_sha256="2"*64,
                      vars_template_sha256="3"*64, offsets=[], checks=[])
        menu = "Waimanu Linux Main Menu Selection or command"
        screens = {"demo-menu": "Waimanu Linux Live PostgreSQL demo",
                   "sign-on": "Waimanu Linux Sign On Password Enter=Sign on",
                   "menu": menu, "menu-after-submit": menu, "menu-before-data": menu,
                   "submitted": "CMD: SBMJOB CMD(CALL PGM(QGPL/BATCHPG)) JOB(DBDEMO) CPF0000 Job 7 submitted durably",
                   "active-job": "Work with Active Jobs 7 DBDEMO QSECOFR ACTIVE QBATCH",
                   "completed-job": "WRKJOB Number 7 Tab: Detail Number : 7 Name : DBDEMO User : QSECOFR "
                                    "State : Completed Worker PID : 992",
                   "native-postgres-log": "WRKJOB Number 7 Tab: Log CPF0000 Program completed: QGPL/BATCHPG "
                                          "LIVE-DEMO-NATIVE uid=65534 pid=992 "
                                          "nnp=1 groups=0 LIVE-DEMO-POSTGRES-OK",
                   "list-after-log": "Work with Active Jobs",
                   "postgres-result": "DSPPFM File: QGPL/BATCHDB MBR(PF_MEMBER) Count(1) RRN ID VALUE\r\n│1 1 42│"}
        log = work / "live.log"
        data = ""
        for label in DEMO if demo else LOGIN:
            data += "\x1b[2J\x1b[1;1H" + screens[label]
            (work / (label + ".txt")).write_text(visible_text(data))
            report["offsets"].append(len(data.encode()))
            report["checks"].append("observed actual guest " + label)
        log.write_bytes(data.encode())
        report["log_sha256"] = digest(log)
        if demo:
            report.update(job_number=7, worker_pid=992, native_worker_pid=992, native_worker_uid=65534,
                          native_no_new_privs=True, native_supplementary_groups=0)
        replay(work, report)
        summary = work / "summary.json"
        summary.write_text(json.dumps(report))
        return summary, report

    def test_absence_is_reported_but_partial_or_extra_boot_is_rejected(self):
        self.assertIsNone(self.check())
        self.sample(False)
        self.assertEqual(self.check("full")["login"]["checks"], 2)
        with self.assertRaises(ValueError):
            self.check()
        self.sample(True)
        result = self.check()
        self.assertEqual(result["postgres"]["native_worker_uid"], 65534)
        self.assertEqual(result["postgres"]["checks"], len(DEMO))
        with self.assertRaises(ValueError):
            self.check("full")

    def test_changed_metadata_or_different_serial_observation_is_rejected(self):
        self.sample(False)
        path, report = self.sample(True)
        for field, wrong in dict(status="failed", pinned=1, postgres_demo=False, source_commit="e"*40,
                                 iso_sha256="f"*64, arguments=report["arguments"]+["-nic", "user"],
                                 qemu_version="other", qemu_sha256="q", firmware_sha256="code",
                                 vars_template_sha256="vars", accel="tcg", job_number=17, worker_pid=2,
                                 native_worker_uid=0, native_worker_pid=0, native_no_new_privs=1,
                                 native_supplementary_groups=False, log_sha256="g").items():
            with self.subTest(field=field), self.assertRaises(ValueError):
                path.write_text(json.dumps(report | {field: wrong}))
                self.check()
        path.write_text(json.dumps(report))
        row = path.parent / "postgres-result.txt"
        row.write_text(row.read_text().replace("42", "41"))
        with self.assertRaises(ValueError):
            self.check()

    def test_matching_log_and_report_cannot_substitute_a_different_process(self):
        self.sample(False)
        path, report = self.sample(True)
        # Keep byte offsets, log digest, rendered snapshot and declared child PID
        # internally consistent. Only the retained job's PID disagrees.
        log = path.parent / "live.log"
        for p in (log, path.parent / "native-postgres-log.txt"):
            self.assertIn(b"pid=992", p.read_bytes())
            p.write_bytes(p.read_bytes().replace(b"pid=992", b"pid=998"))
        report.update(native_worker_pid=998, log_sha256=digest(log))
        path.write_text(json.dumps(report))
        with self.assertRaises(ValueError):
            self.check()

    def test_no_aliases_or_duplicate_summary_keys(self):
        path, report = self.sample(False)
        path.write_text('{"pinned":true,' + json.dumps(report)[1:])
        with self.assertRaises(ValueError):
            self.check("full")
        path.write_text(json.dumps(report))
        saved = self.base / "elsewhere"
        path.rename(saved)
        path.symlink_to(saved)
        with self.assertRaises(ValueError):
            self.check("full")
