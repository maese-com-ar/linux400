"""Offline negative contracts for F11/F12. Fixtures are never release evidence."""
from copy import deepcopy
from hashlib import sha256
import json
import os
from pathlib import Path
import re
from command_schema import command_schema
from tempfile import TemporaryDirectory
from types import SimpleNamespace
import unittest
import uuid
from unittest.mock import patch

import candidate_review as review
from installed_evidence import expected
from test_installed_kernel import TESTS, digest, verify as verify_kernel
from test_installed_orders import verify as verify_orders
from workday_review import PROFILES, TASKS, assess, bind, check_workday, evidence_index, read, template


def metadata():
    return {profile: dict(iso_sha256=str(i)*64, source_commit="a"*40, version="test")
            for i, profile in enumerate(PROFILES, 1)}


def sample(candidate):
    record = template(candidate)
    codes = {}
    for i, row in enumerate(record["participants"]):
        code = f"P{i:03}"
        row.update(code=code, experienced=True, independent=True)
        codes[row["roles"][0]] = code
    for row in record["observations"]:
        row.update(code=codes[TASKS[row["task"]]], completed=True, developer_help=False,
                   shell=False, recognized=True, evidence_sha256="a"*64,
                   steps=4, seconds=90, built_in_help=1, unexpected_steps=0, errors=0)
    return record


class TestCandidate(unittest.TestCase):
    def setUp(self):
        self.candidate = review.identify(metadata())

    def test_profiles_need_distinct_media_from_one_revision(self):
        for key, value in (("version", "old"), ("source_commit", "b"*40), ("iso_sha256", "1"*64)):
            changed = metadata()
            changed["full"][key] = value
            with self.assertRaises(ValueError):
                review.identify(changed)

    def test_operator_draft_contains_only_public_fields_and_unresolved_controls(self):
        from operator_notes import draft
        components = dict(counts=dict(builder=6, userspace=7, cargo=8, kernel_inputs=9),
                          licenses_to_review=["cargo/l400@0.2.0"])
        result = dict(candidate=self.candidate, pending=["degraded/N05", "N07"],
                      profiles={p: {"components": components} for p in PROFILES},
                      workday={"participants": ["PRIVATE-CODE"], "log": "/private-machine"})
        previous = dict(iso_sha256="d"*64, source_commit="e"*40)
        result["profiles"]["degraded"].update(upgrade=previous)
        partial = draft(result, "f"*64)
        self.assertIn("The second application test on the installed degraded disk is missing.", partial)
        self.assertIn("degraded/N05", partial)
        self.assertIn("N07", partial)
        self.assertIn("d"*64, partial)
        self.assertIn("e"*40, partial)
        self.assertEqual(partial.count("cargo/l400@0.2.0"), 1)
        self.assertNotIn("PRIVATE-CODE", partial)
        self.assertNotIn("/private-machine", partial)
        self.assertIn("pending acceptance", partial)
        self.assertNotIn("RPO", partial)
        self.assertNotIn("RTO", partial)
        stats = dict.fromkeys(("echo80", "echo132", "navigation80", "navigation132", "indexed", "listing"), 5.001)
        result["profiles"]["degraded"].update(application_snapshot={"disk_sha256": "x"*64}, requested_seconds=600,
                                              load=dict(p95_ms=stats, transactions=21),
                                              disaster=dict(rpo_us=1000001, rto_ns=60000000001))
        measured = draft(result, "f"*64)
        self.assertIn("5.001", measured)
        self.assertIn("RPO of 1.000001 s", measured)
        self.assertIn("RTO of 60.000000001 s", measured)
        self.assertIn("requested 600 s", measured)
        self.assertNotIn("The second application test on the installed degraded disk is missing.", measured)
        self.assertNotIn("x"*64, measured)
        components["licenses_to_review"] = ["cargo/l400@0.2.0\n| other |"]
        with self.assertRaises(ValueError):
            draft(result, "f"*64)

    def test_operator_draft_inserts_the_review_before_one_owner_table(self):
        from operator_notes import GUIDE, draft
        result = dict(candidate=self.candidate, pending=[],
                      profiles={p: {"components": None} for p in PROFILES})
        marker = "| Release detail | Owner's record |"
        guide = GUIDE.read_text(encoding="utf-8")
        self.assertEqual(guide.count(marker), 1)
        notes = draft(result, "f"*64)
        self.assertEqual(notes.count(marker), 1)
        self.assertLess(notes.index("## Verified candidate details"), notes.index(marker))
        self.assertTrue(notes.endswith(marker + guide.split(marker)[1]))
        self.assertIn("The report lists no outstanding checks.", notes)
        for altered in (guide.replace(marker, ""), guide + marker):
            with patch("operator_notes.GUIDE") as source:
                source.read_text.return_value = altered
                with self.assertRaisesRegex(ValueError, "Missing operator guide table"):
                    draft(result, "f"*64)

    def test_operator_draft_binds_the_emitted_report_and_never_overwrites(self):
        import io
        import sys
        result = dict(candidate=self.candidate, pending=["N07"],
                      profiles={p: {"components": None} for p in PROFILES})
        with TemporaryDirectory() as name:
            output = Path(name, "draft.md")
            args = ["candidate_review", "--full", "a", "--degraded", "b", "--operator-notes", str(output)]
            stream = io.BytesIO()
            previous = os.umask(0o077)
            self.addCleanup(os.umask, previous)
            with patch.object(sys, "argv", args), patch.object(review, "review", return_value=result), \
                    patch.object(sys, "stdout", SimpleNamespace(buffer=stream)):
                self.assertEqual(review.main(), 1)
                self.assertEqual(json.loads(stream.getvalue()), result)
                pins = [line for line in output.read_text().splitlines() if "L400-REVIEW-SHA256" in line]
                self.assertEqual(pins, [f"`L400-REVIEW-SHA256 {sha256(stream.getvalue()).hexdigest()}`"])
                original = output.read_bytes()
                with patch.object(sys, "stderr", io.StringIO()), self.assertRaises(SystemExit) as error:
                    review.main()
                self.assertEqual(error.exception.code, 2)
                self.assertEqual(output.read_bytes(), original)
                saved = Path(name, "review.json")
                duplicate = args[:-1] + [str(saved), "--report", str(saved)]
                with patch.object(sys, "argv", duplicate), patch.object(sys, "stderr", io.StringIO()), \
                        self.assertRaises(SystemExit):
                    review.main()
                self.assertFalse(saved.exists())
                duplicate[-3] = str(Path(name, "updated.md"))
                with patch.object(sys, "argv", duplicate):
                    self.assertEqual(review.main(), 1)
                self.assertEqual(saved.read_bytes(), stream.getvalue())
                self.assertEqual(Path(duplicate[-3]).read_bytes(), original)

    def test_dependency_audit_is_scoped_to_the_pair_and_leaves_upgrades_open(self):
        from operator_notes import draft

        def loaded(directory, profile):
            return dict(metadata()[profile], inventory={"profile": profile}), None, {}, None

        args = SimpleNamespace(full=None, degraded=None, capacity_full=None, capacity_degraded=None,
                               reference_full=None, reference_degraded=None, upgrade_full=None,
                               upgrade_degraded=None, workday=None, template=None,
                               dependency_audit=["private.json", "b"*64])
        status = dict(sha256="b"*64, checked_at="2026-01-01T00:00:00+00:00", rust="1.100.0",
                      direct=1, locks=1, registry=2, requires_adaptation=["child@1.0.0"])
        with patch.object(review, "receipt", side_effect=loaded), \
                patch("candidate_dependencies.review", return_value=status) as checked:
            result = review.review(args)
            checked.assert_called_once_with(*args.dependency_audit, self.candidate,
                                            {p: {"profile": p} for p in PROFILES})
            self.assertIn("N08-dependencies", result["pending"])
            notes = draft(result, "c"*64)
            self.assertIn("b"*64, notes)
            self.assertIn("Versions requiring adaptation — 1", notes)
            self.assertNotIn("private.json", notes)
            status["requires_adaptation"] = []
            self.assertNotIn("N08-dependencies", review.review(args)["pending"])

    def test_duplicate_json_field_not_accepted(self):
        with TemporaryDirectory() as name:
            path = Path(name, "invalid.json")
            path.write_text('{"shell":true,"shell":false}')
            with self.assertRaises(ValueError):
                read(path)

    def test_omitted_tests_never_imply_acceptance_and_template_is_create_only(self):
        with TemporaryDirectory() as name, patch.object(review, "receipt", side_effect=lambda root, p: (metadata()[p], None, {}, None)):
            path = Path(name, "workday.json")
            args = SimpleNamespace(full=None, degraded=None, capacity_full=None, capacity_degraded=None,
                                   reference_full=None, reference_degraded=None, upgrade_full=None,
                                   upgrade_degraded=None, workday=None, template=path)
            result = review.review(args)
            self.assertEqual(set(result["pending"]),
                             {"N07", "N08-dependencies", *(f"{p}/{gate}" for p in PROFILES
                                      for gate in ("A01-live", "N03-N05", "N06", "A10-upgrade", "N08-inventory"))})
            self.assertEqual(read(path), template(self.candidate))
            with self.assertRaises(ValueError):
                assess(read(path), self.candidate)
            with self.assertRaises(FileExistsError):
                review.review(args)

    def test_inventory_does_not_grant_distribution_rights(self):
        components = dict(licenses_to_review=["cargo/l400@0.2.0"], tools_to_review=["ovmf"])
        args = SimpleNamespace(full=None, degraded=None, capacity_full=None, capacity_degraded=None,
                               reference_full=None, reference_degraded=None, upgrade_full=None,
                               upgrade_degraded=None, workday=None, template=None)
        with patch.object(review, "receipt", side_effect=lambda root, p: (metadata()[p], None, {}, components)):
            result = review.review(args)
        for profile in PROFILES:
            self.assertIn(f"{profile}/F13-licenses", result["pending"])
            self.assertIn(f"{profile}/N08-tools", result["pending"])
            self.assertNotIn(f"{profile}/N08-inventory", result["pending"])

    def test_separate_ssh_echo_and_navigation_on_both_boots_and_geometries(self):
        def session(echo, navigation):
            return dict(echo=[echo * 1_000_000]*20, navigation=[navigation * 1_000_000]*20)
        report = dict(terminal_sessions={stage: dict(latency_ns=dict(
            operone=session(i, i+1), opertwo=session(i+2, i+3))) for stage, i in [("create", 101), ("retrieve", 205)]})
        self.assertEqual(review.ssh_timings(report), {
            "create": {"80x24": dict(echo=101, navigation=102), "132x27": dict(echo=103, navigation=104)},
            "retrieve": {"80x24": dict(echo=205, navigation=206), "132x27": dict(echo=207, navigation=208)}})
        report["terminal_sessions"]["create"]["latency_ns"]["operone"]["echo"].pop()
        with self.assertRaises(ValueError):
            review.ssh_timings(report)
        del report["terminal_sessions"]["create"]["latency_ns"]
        with self.assertRaises(ValueError):
            review.ssh_timings(report)

    def test_full_dataset_baseline_can_never_satisfy_the_day(self):
        from test_capacity_protocol import full_witness
        from test_installed_capacity import assess
        folder = Path("/test")
        guest = full_witness()
        witness = guest["witness"]
        witness["plan"]["seconds"] = 86399
        guest["assessment"] = assess(witness, witness["plan"], witness["id"], witness["pool"])
        with patch.object(review, "verify_capacity", return_value=guest) as verify:
            result, pending = review.load_evidence(folder, "iso", None, ["trial", "86399"])
            verify.assert_called_once_with("iso", folder / "install-qemu", Path("trial"),
                                           {"records": 1_000_000, "spool": 1000, "seconds": 86399})
            self.assertEqual(result["requested_seconds"], 86399)
            self.assertEqual(pending, ["N05"])
            guest["base_storage"]["rotational"] = None
            self.assertEqual(review.load_evidence(folder, "iso", None, ["trial", "86399"])[1],
                             ["N03", "N04", "N05"])
            guest["base_storage"]["rotational"] = False
            witness["plan"]["seconds"] = 86400
            guest["assessment"] = assess(witness, witness["plan"], witness["id"], witness["pool"])
            self.assertEqual(review.load_evidence(folder, "iso", folder, None)[1], [])
        for seconds in ("86400", "86401", "-1", "00", "3.5"):
            with self.assertRaises(ValueError):
                review.load_evidence(folder, "iso", None, ["trial", seconds])
        with self.assertRaises(ValueError):
            review.load_evidence(folder, "iso", folder, ["trial", "300"])

    def test_upgrade_requires_external_pins_and_binds_both_systems_to_this_candidate(self):
        current = metadata()["full"]
        with TemporaryDirectory() as directory:
            work = Path(directory).resolve()
            old = work / "previous.iso"
            old.write_bytes(b"previous")
            pin = sha256(old.read_bytes()).hexdigest()
            revision = "f" * 40
            previous = [work, old, pin, revision]
            before = dict(commands=103, database=7, upgrade=None)
            after = dict(commands=int(command_schema()), database=8, upgrade="CONFIRMED")
            data = dict(prepare=dict(levels=before, digest="c" * 64), compare=dict(levels=before),
                        recheck=dict(levels=after))
            summary = work / "summary.json"
            summary.write_text(json.dumps(dict(catalog_pool_guid="17", recovery=data)))
            with patch.object(review, "verify_receipt") as check:
                qemu = dict(banner="QEMU 11.2.0", sha256="a"*64)
                current["host_tools"] = dict(commands={"qemu-system-x86_64": qemu}, firmware_sha256={"code": "b"*64})
                report = read(summary)
                report.update(qemu_version=qemu["banner"], platform_inputs=dict(
                    emulator_sha256=qemu["sha256"], firmware_sha256={"code": "c"*64}))
                summary.write_text(json.dumps(report))
                with self.assertRaisesRegex(ValueError, "firmware"):
                    review.transition(previous, "full", current)
                report["platform_inputs"]["firmware_sha256"] = {"code": "b"*64}
                summary.write_text(json.dumps(report))
                result = review.transition(previous, "full", current)
                self.assertEqual(result["after"], after)
                self.assertEqual(result["rollback"], before)
                check.assert_called_once_with(work, old, pin, revision, require_kernel=True,
                                              require_recovery=True,
                                              upgrade=(current["source_commit"], current["iso_sha256"]))
                with self.assertRaises(ValueError):
                    review.transition(previous, "degraded", current)
                for bad in [[work, old, pin, current["source_commit"]], [work, old, pin, revision[:12]],
                            [work, old, current["iso_sha256"], revision]]:
                    with self.assertRaises(ValueError):
                        review.transition(bad, "full", current)
                old.write_bytes(b"modified")
                with self.assertRaises(ValueError):
                    review.transition(previous, "full", current)
                check.assert_called_once()

    def test_workday_denominators_are_separate_and_integrated_help_is_permitted(self):
        record = sample(self.candidate)
        record["observations"][0]["developer_help"] = True
        report = assess(record, self.candidate)
        self.assertTrue(report["eligible_for_independent_review"])
        self.assertEqual(report["metrics"]["degraded"]["autonomous"], 15)
        self.assertEqual(report["metrics"]["full"]["built_in_help"], 16)
        record["observations"][1]["developer_help"] = True
        self.assertEqual(assess(record, self.candidate)["review"], ["degraded/autonomy"])
        record["observations"][-1].update(shell=True, recognized=False, completed=False)
        self.assertEqual(len(assess(record, self.candidate)["review"]), 4)

    def test_workday_files_are_required_for_an_independent_review(self):
        args = SimpleNamespace(full=None, degraded=None, capacity_full=None, capacity_degraded=None,
                               reference_full=None, reference_degraded=None, upgrade_full=None,
                               upgrade_degraded=None, workday=None, template=None)
        with TemporaryDirectory() as name, patch.object(
                review, "receipt", side_effect=lambda root, p: (metadata()[p], None, {}, None)):
            directory = args.workday_files = Path(name)
            with self.assertRaisesRegex(ValueError, "requires --workday"):
                review.review(args)
            form, bound = directory / "unbound.json", directory / "bound.json"
            record = sample(self.candidate)
            for row in record["observations"]:
                row["evidence_sha256"] = None
                task = row["profile"] + "-" + row["task"]
                (directory / task).write_text(task + " private record")
            raw = json.dumps(record)
            form.write_text(raw)
            bind(form, directory, bound)
            self.assertEqual(form.read_text(), raw)
            with self.assertRaises(FileExistsError):
                bind(form, directory, bound)
            args.workday = bound
            response = review.review(args)
            self.assertNotIn("N07", response["pending"])
            result = response["workday"]
            self.assertEqual(result["evidence"], dict(checked=32, distinct=32))
            self.assertEqual(result["record_sha256"], sha256(bound.read_bytes()).hexdigest())
            self.assertNotIn("private record", json.dumps(result))
            self.assertNotIn("P000", json.dumps(result))
            self.assertNotIn(name, json.dumps(result))
            args.workday_files = None
            partial = review.review(args)
            self.assertIn("N07", partial["pending"])
            self.assertFalse(partial["workday"]["eligible_for_independent_review"])
            args.workday_files = directory
            evidence = directory / "full-A10-interruption"
            evidence.write_text("different")
            with self.assertRaisesRegex(ValueError, "full/A10-interruption"):
                review.review(args)
            with self.assertRaisesRegex(ValueError, "disagrees"):
                bind(bound, directory, directory / "retry")
            self.assertFalse((directory / "retry").exists())

    def test_files_do_not_supply_human_answers_or_erase_an_incident(self):
        with TemporaryDirectory() as name:
            directory = Path(name)
            form, bound = directory / "unbound", directory / "bound"
            empty = template(self.candidate)
            for row in empty["observations"]:
                (directory / (row["profile"] + "-" + row["task"])).write_text("combined session log")
            form.write_text(json.dumps(empty))
            with self.assertRaises(ValueError):
                bind(form, directory, bound)
            self.assertFalse(bound.exists())
            record = sample(self.candidate)
            for row in record["observations"]:
                row["evidence_sha256"] = None
            record["observations"][1].update(shell=True, errors=2)
            form.write_text(json.dumps(record))
            bind(form, directory, bound)
            result = check_workday(bound, self.candidate, directory)
            self.assertFalse(result["eligible_for_independent_review"])
            self.assertIn("degraded/A02/shell", result["review"])
            self.assertEqual(result["metrics"]["degraded"]["errors"], 2)
            self.assertEqual(result["evidence"], dict(checked=32, distinct=1))

    def test_missing_empty_and_special_files_do_not_count_as_observations(self):
        with TemporaryDirectory() as name:
            directory = Path(name)
            file = directory / "degraded-A01"
            with self.assertRaises(FileNotFoundError):
                evidence_index(directory)
            file.touch()
            with self.assertRaises(ValueError):
                evidence_index(directory)
            file.unlink()
            os.mkfifo(file)
            with self.assertRaises(ValueError):
                evidence_index(directory)
            file.unlink()
            file.symlink_to(directory)
            with self.assertRaises(ValueError):
                evidence_index(directory)
            with self.assertRaises(ValueError):
                evidence_index(file)

    def test_roles_incident_evidence_and_identity_cannot_be_skipped(self):
        base = sample(self.candidate)
        for mutate in (
            lambda r: r["participants"][1].update(independent=False),
            lambda r: r["participants"][2].update(experienced=False),
            lambda r: r["participants"][0].update(code="P001"),
            lambda r: r["participants"][0].update(roles=["security"]),
            lambda r: r["observations"].pop(),
            lambda r: r["observations"].append(r["observations"][0]),
            lambda r: r["observations"][2].update(evidence_sha256=""),
            lambda r: r["observations"][3].update(steps=True),
            lambda r: r["observations"][4].update(shell=0),
            lambda r: r["candidate"].update(source_commit="b"*40),
        ):
            record = deepcopy(base)
            mutate(record)
            with self.assertRaises(ValueError):
                assess(record, self.candidate)
        base["participants"][0]["roles"].append("security")
        for row in base["observations"]:
            if row["code"] == "P002":
                row["code"] = "P000"
        with self.assertRaises(ValueError):
            assess(base, self.candidate)

    def test_archive_boot_inputs_are_bound_to_original_bytes(self):
        with TemporaryDirectory() as name:
            root = Path(name)
            files = root / "artifacts"
            files.mkdir()
            entries = {n: sha256(n.encode()).hexdigest()
                       for n in ("vmlinuz", "BOOTX64.EFI", "initramfs-a.img", "full.iso")}
            for leaf in entries:
                (files / leaf).write_text(leaf)
            manifest = root / "SHA256SUMS"
            manifest.write_text("".join(f"{digest}  {leaf}\n" for leaf, digest in entries.items()))
            review.archive(root, "full.iso", entries["full.iso"])
            (files / "vmlinuz").write_text("changed")
            with self.assertRaises(ValueError):
                review.archive(root, "full.iso", entries["full.iso"])
            (files / "vmlinuz").write_text("vmlinuz")
            manifest.write_text(manifest.read_text()*2)
            with self.assertRaises(ValueError):
                review.archive(root, "full.iso", entries["full.iso"])

    def test_orders_replay_is_not_just_a_status_flag(self):
        with TemporaryDirectory() as name:
            root = Path(name)
            log, receipt = root / "orders.log", root / "RESULT.json"

            def record(checks, edit=lambda s: s):
                row = dict(checks=checks, result="PASS", scope="isolated installed userland with real local accounts")
                raw = edit("".join("PASS " + label + "\n" for label in checks) + json.dumps(row) + "\n")
                log.write_text(raw)
                entry = dict(row, logs_sha256=sha256(raw.encode()).hexdigest(),
                             image="sha256:"+"c"*64, iso_sha256="b"*64)
                receipt.write_text(json.dumps(entry))

            checks = expected("application")
            record(checks)
            verify_orders(root, "b"*64)
            with self.assertRaises(ValueError):
                verify_orders(root, "a"*64)
            for changed in (checks[:1], checks[1:], checks[::-1], checks + checks[-1:], checks[:17] + checks[18:]):
                record(changed)
                with self.assertRaises(ValueError):
                    verify_orders(root, "b"*64)
            for edit in (lambda s: s*2, lambda s: s.replace("PASS ", "PASS renamed ", 1),
                         lambda s: s + "Traceback (most recent call last):\n",
                         lambda s: s.replace('"result": ', '"result": "FAIL", "result": ')):
                record(checks, edit)
                with self.assertRaises(ValueError):
                    verify_orders(root, "b"*64)

    def test_diskless_probe_and_review_cover_all_non_program_types(self):
        # Compare the three source contracts before boot, independently of guest logs.
        shared = (TESTS.parents[1] / "l400-ebpf-common/src/lib.rs").read_text()
        table = re.search(r"pub const VALID_OBJ_TYPES:.*?=\s*&\[(.*?)\];", shared, re.S)
        self.assertIsNotNone(table)
        names = re.findall(r'\bname:\s*"([^"]+)"', table[1])
        self.assertEqual(len(names), len(set(names)))
        self.assertIn("*PGM", names)
        self.assertIn("*MENU", names)
        probe = (TESTS / "fixtures/kernel_policy_probe.c").read_text()
        array = re.search(r"\bobjects\[\]\s*=\s*\{([^}]+)\};", probe)
        self.assertIsNotNone(array)
        objects = re.findall(r'"([^"]+)"', array[1])
        self.assertCountEqual(objects, [name for name in names if name != "*PGM"])
        checks = expected("diskless")
        start = checks.index("type suffix rejected") + 1
        stop = checks.index("file cannot execute")
        required = [name + action for name in objects for action in (
            " permits authorized open", " rejects native execution even for owner")]
        self.assertEqual(checks[start:stop], required)

    def test_kernel_replay_binds_both_guests_and_original_disk(self):
        with TemporaryDirectory() as name:
            root = Path(name)
            policy = root / "policy"
            policy.mkdir()
            disk = root / "guest.qcow2"
            disk.write_bytes(b"fixture")
            log = root / "guest.log"
            console = policy / "console.log"
            checks = expected("snapshot", "application", "shutdown")
            other = expected("diskless")
            identifier = str(uuid.uuid4())
            report = dict(iso_sha256="d"*64, source_commit="a"*40, catalog_pool_guid="123")
            witness = dict(pool="123", checks=checks, environment=identifier)
            separate = dict(passed=True, scope="real-kernel-authorities-exec-metadata-namespace-and-loader-lifecycle",
                            checks=len(other), harness_sha256=digest(TESTS / "test_kernel_policy_vm.py"),
                            probe_sha256=digest(TESTS / "fixtures/kernel_policy_probe.c"))

            def record(snapshot=checks, observed=other, machine=identifier):
                def lines(entries):
                    return "".join("PASS " + label + "\n" for label in entries)
                log.write_text(lines(snapshot) + "L400-TEST-PASS " + json.dumps(
                    dict(witness, environment=machine, checks=snapshot)) + "\n")
                console.write_text(lines(observed) + "L400_KERNEL_VM_PASS\n")
                receipt = dict(separate, checks=len(observed))
                (policy / "result.json").write_text(json.dumps(receipt))
                result = dict(witness, checks=snapshot, status="passed", source_commit=report["source_commit"],
                              iso_sha256=report["iso_sha256"], policy=receipt, policy_log_sha256=digest(console),
                              disk_sha256=digest(disk), log_sha256=digest(log), argv=["-uuid", identifier, "-nic", "none", "-drive",
                                  f"if=virtio,format=qcow2,snapshot=on,file={disk}"],
                              scope="instrumented offline disk snapshot after two UEFI boots")
                (root / "RESULT.json").write_text(json.dumps(result))

            record()
            verify_kernel(root, report, disk)
            for changed in (dict(snapshot=checks[1:]), dict(machine=str(uuid.uuid4())),
                            dict(observed=[label for label in other if not label.startswith("*MENU ")]),
                            dict(observed=other[:1]), dict(observed=other[::-1])):
                record(**changed)
                with self.assertRaises(ValueError):
                    verify_kernel(root, report, disk)
            record()
            entry = read(root / "RESULT.json")
            entry["argv"][-1] = entry["argv"][-1].replace("snapshot=on", "snapshot=off")
            (root / "RESULT.json").write_text(json.dumps(entry))
            with self.assertRaises(ValueError):
                verify_kernel(root, report, disk)
            record()
            disk.write_bytes(b"other disk")
            with self.assertRaises(ValueError):
                verify_kernel(root, report, disk)
