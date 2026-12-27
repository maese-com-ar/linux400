"""Synthetic observations for scoring logic. Never use them as user evidence."""
import hashlib
import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

import operational_score
from test_candidate_review import metadata, review, sample
from workday_review import template


class OperatorMeasure(unittest.TestCase):
    def setUp(self):
        work = tempfile.TemporaryDirectory()
        self.addCleanup(work.cleanup)
        self.folder = Path(work.name)
        self.form = self.folder / "record.json"
        self.candidate = review.identify(metadata())
        self.record = sample(self.candidate)
        self.rows = {}
        for row in self.record["observations"]:
            path = self.folder / (row["profile"] + "-" + row["task"])
            path.write_text("test only " + path.name)
            row["evidence_sha256"] = hashlib.sha256(path.read_bytes()).hexdigest()
            self.rows[row["profile"], row["task"]] = row

    def score(self):
        self.form.write_text(json.dumps(self.record))
        return operational_score.score(self.form, self.candidate, self.folder)

    def test_profile_scores_are_independent_and_areas_have_equal_weight(self):
        self.rows["full", "A05"]["developer_help"] = True
        self.rows["degraded", "A10-interruption"]["completed"] = False
        result = self.score()
        full, degraded = result["profiles"]["full"], result["profiles"]["degraded"]
        self.assertEqual((full["fraction"], full["percent"], full["successful"]), ("17/18", 94.44, 15))
        self.assertEqual((degraded["fraction"], degraded["successful"]), ("35/36", 15))
        self.assertEqual(result["workday_review"], ["degraded/A10-interruption/completed"])
        self.assertNotIn("P001", json.dumps(result))

    def test_built_in_help_is_allowed_and_failure_is_counted_once(self):
        self.rows["full", "A02"].update(recognized=False, shell=True, developer_help=True)
        results = self.score()["profiles"]
        self.assertEqual(results["full"]["fraction"], "8/9")
        self.assertEqual(results["degraded"]["percent"], 100)

    def test_no_score_for_missing_participants_or_empty_forms(self):
        self.record["participants"][0]["independent"] = False
        with self.assertRaises(ValueError):
            self.score()
        self.record = template(self.candidate)
        with self.assertRaises(ValueError):
            self.score()

    def test_wrong_media_unverified_or_duplicate_observations_refused(self):
        self.record["candidate"] = dict(self.candidate, version="other")
        with self.assertRaises(ValueError):
            self.score()
        self.record["candidate"] = self.candidate
        (self.folder / "full-A02").write_bytes((self.folder / "full-A01").read_bytes())
        with self.assertRaisesRegex(ValueError, "mismatch"):
            self.score()
        self.rows["full", "A02"]["evidence_sha256"] = self.rows["full", "A01"]["evidence_sha256"]
        with self.assertRaisesRegex(ValueError, "duplicate"):
            self.score()

    def test_frozen_partition_rejects_denominator_drift(self):
        with patch.dict(operational_score.AREAS, {"programming": ("A07",)}), self.assertRaises(ValueError):
            self.score()
