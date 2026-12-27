"""Regression tests for the evidence-free, offline F12 questionnaire."""
import base64
import hashlib
import json
import os
from pathlib import Path
import re
import sys
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch

import candidate_review
from workday_review import COUNTS, FLAGS, TASKS, template
import workday_sheet as sheet


class Worksheet(unittest.TestCase):
    def setUp(self):
        self.candidate = dict(version="0.2.0-sample", source_commit="a" * 40,
                              media_sha256={"degraded": "b" * 64, "full": "c" * 64})

    def test_exact_empty_form_with_both_media_and_all_exercises(self):
        content = sheet.worksheet(self.candidate)
        self.assertEqual(content, sheet.worksheet(self.candidate))
        values = json.loads(re.search(r"^const setup = (.+);$", content, re.M).group(1))
        self.assertEqual(values["blank"], template(self.candidate))
        self.assertEqual(values["roles"], TASKS)
        self.assertEqual(values["flags"], list(FLAGS))
        self.assertEqual(values["counts"], list(COUNTS))
        self.assertEqual(len(values["blank"]["observations"]), 32)
        self.assertEqual(values["directions"], sheet.instructions(sheet.GUIDE.read_text()))
        self.assertEqual(set(values["directions"]), set(TASKS))
        self.assertNotIn("/*FORM*/", content)

    def test_review_and_preview_produce_identical_bytes_for_reordered_candidate_keys(self):
        preview = dict(version=self.candidate["version"], source_commit=self.candidate["source_commit"],
                       media_sha256={p: self.candidate["media_sha256"][p] for p in ("full", "degraded")})
        saved = json.loads(json.dumps(preview, sort_keys=True))
        original = json.dumps(saved)
        self.assertEqual(sheet.worksheet(preview), sheet.worksheet(self.candidate))
        self.assertEqual(sheet.worksheet(preview), sheet.worksheet(saved))
        self.assertEqual(json.dumps(saved), original)

    def test_english_worksheet_uses_the_exercise_guide_and_preserves_record_ids(self):
        self.assertEqual(sheet.GUIDE.name, "exercises.md")
        content = sheet.worksheet(self.candidate)
        self.assertIn('<html lang="en">', content)
        self.assertIn('<title>Waimanu Linux® distribution · Acceptance worksheet</title>', content)
        self.assertIn('<div class="brand">Waimanu Linux® distribution', content)
        caption = "Linux® is the registered trademark of Linus Torvalds in the U.S. and other countries."
        self.assertIn(f'<p>{caption}</p>\n  </footer>', content)
        for action in ("Open draft", "Save draft", "Export record"):
            self.assertIn(f">{action}</button>", content)
        directions = sheet.instructions(sheet.GUIDE.read_text(encoding="utf-8"))
        self.assertEqual(list(directions), list(TASKS))
        self.assertIn("blank disk", directions["A01"])
        self.assertIn("interrupted maintenance", directions["A10-interruption"])
        self.assertEqual(set(TASKS.values()), {"operations", "programming", "security"})

    def test_only_fixed_inline_content_is_permitted(self):
        content = sheet.worksheet(self.candidate)
        self.assertIn("default-src 'none'; base-uri 'none'; form-action 'none'", content)
        for tag in ("style", "script"):
            (value,) = re.findall(fr"<{tag}>(.*?)</{tag}>", content, re.S)
            sha = base64.b64encode(hashlib.sha256(value.encode()).digest()).decode()
            self.assertIn(f"{tag}-src 'sha256-{sha}'", content)
        for forbidden in ("<link", " src=", "innerHTML", "localStorage", "sessionStorage",
                          "eval(", "fetch(", "XMLHttpRequest", "WebSocket"):
            self.assertNotIn(forbidden, content)

    def test_rejects_inconsistent_or_ambiguous_guide(self):
        original = sheet.GUIDE.read_text()
        for guide in (original.replace("| A11 |", "| A99 |"), original + "\n| A01 | Duplicate |\n",
                      original.replace("| A10-interruption |", "| A10-interruption | extra |")):
            with self.assertRaises(ValueError):
                sheet.instructions(guide)

    def test_rejects_untrusted_or_mismatched_identity_fields(self):
        for change in ({"version": "</script>"}, {"version": ""}, {"source_commit": None},
                       {"source_commit": "c" * 41}, {"extra": "/tmp/qa"},
                       {"media_sha256": {"full": "d" * 64, "degraded": "d" * 64}}):
            with self.assertRaises((ValueError, TypeError)):
                sheet.worksheet(dict(self.candidate, **change))

    def test_cli_outputs_distinct_unanswered_files_without_clearing_pending_review(self):
        previous = os.umask(0o077)
        self.addCleanup(os.umask, previous)
        with TemporaryDirectory() as directory:
            root = Path(directory)
            form, report, html = (root / name for name in ("form.json", "review.json", "form.html"))
            args = ["review", "--full", "a", "--degraded", "b", "--worksheet", str(html)]
            def receipt(_root, profile):
                meta = dict(self.candidate)
                meta["iso_sha256"] = meta.pop("media_sha256")[profile]
                return meta, None, {"probe": "only-in-the-report"}, None

            with patch.object(candidate_review, "receipt", side_effect=receipt), \
                    patch.object(sys, "argv", [*args, "--template", str(form), "--report", str(report)]):
                self.assertEqual(candidate_review.main(), 1)
            self.assertEqual(json.loads(form.read_bytes()), template(self.candidate))
            self.assertIn("N07", json.loads(report.read_bytes())["pending"])
            self.assertIn("only-in-the-report", report.read_text())
            self.assertNotIn("only-in-the-report", html.read_text())
            self.assertEqual(html.read_text(), sheet.worksheet(self.candidate))
            self.assertEqual(html.stat().st_mode & 0o077, 0)
            old = html.read_bytes()
            for invalid in (args, [*args[:-1], str(root / "new"), "--template", str(root / "new")],
                            [*args[:-1], str(root / "new"), "--workday", str(form)]):
                with patch.object(sys, "argv", invalid), patch("sys.stderr"), \
                        patch.object(candidate_review, "review") as review, self.assertRaises(SystemExit):
                    candidate_review.main()
                review.assert_not_called()
            self.assertEqual(html.read_bytes(), old)
            self.assertFalse((root / "new").exists())
