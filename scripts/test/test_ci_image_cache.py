"""Offline policy/integrity tests; no image/network/persistent config changes."""
import datetime as dt
import hashlib
import importlib.util
import io
import json
from pathlib import Path
import subprocess
import tarfile
import tempfile
import unittest
from unittest.mock import patch

spec = importlib.util.spec_from_file_location("ci_image", Path(__file__).parents[1] / "build/prepare_ci_image.py")
ci = importlib.util.module_from_spec(spec)
spec.loader.exec_module(ci)
REFERENCE = "alpine:latest"
RAW = json.dumps({"os": "linux", "architecture": "amd64", "rootfs": {"diff_ids": []}}).encode()
IMAGE = "sha256:" + hashlib.sha256(RAW).hexdigest()
VALUE = {"Id": IMAGE, "Os": "linux", "Architecture": "amd64", "RepoDigests": ["alpine@sha256:" + "a" * 64]}
NOW = ci.utc("2026-10-09T21:00:00Z")
AFTER = ci.utc("2026-10-10T03:00:00Z")


def archive(path, raw=RAW, name="config.json"):
    with tarfile.open(path, "w") as tar:
        for member, content in [(name, raw), ("manifest.json", json.dumps([{"Config": name, "RepoTags": [REFERENCE], "Layers": []}]).encode())]:
            info = tarfile.TarInfo(member)
            info.size = len(content)
            tar.addfile(info, io.BytesIO(content))


class Backend:
    def __init__(self, local=False, denied=False, lookup_error=False):
        self.local, self.denied, self.lookup_error = local, denied, lookup_error
        self.calls = []

    def run(self, args, **kwargs):
        self.calls.append(args)
        action = args[2]
        if action == "inspect":
            if self.lookup_error:
                return subprocess.CompletedProcess(args, 1, "", "Cannot connect to Docker daemon")
            if not self.local:
                return subprocess.CompletedProcess(args, 1, "", "Error: No such image: " + args[3])
            return subprocess.CompletedProcess(args, 0, json.dumps([VALUE]), "")
        if action == "pull":
            if self.denied:
                return subprocess.CompletedProcess(args, 1, "", "toomanyrequests: unauthenticated pull rate limit")
            self.local = True
        elif action == "load":
            self.local = True
        elif action == "save":
            archive(Path(args[4]))
        return subprocess.CompletedProcess(args, 0, "", "")

    def count(self, action):
        return sum(args[2] == action for args in self.calls)


class CacheTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.root = Path(self.temp.name) / "cache"
        self.addCleanup(self.temp.cleanup)

    def prepare(self, backend, **kwargs):
        with patch.object(ci.subprocess, "run", side_effect=backend.run):
            return ci.prepare(self.root, REFERENCE, **kwargs)

    def populated(self):
        backend = Backend(local=True)
        result = self.prepare(backend, no_pull=True)
        self.assertEqual(result, (IMAGE, "local"))
        self.assertEqual(backend.count("pull"), 0)
        return json.loads((self.root / "provenance.json").read_text())

    def replace_record(self, record):
        (self.root / "provenance.json").write_text(json.dumps(record))

    def test_cached_exact_image_loads_without_network_or_tag_lookup(self):
        self.populated()
        backend = Backend()
        self.assertEqual(self.prepare(backend, now=NOW, pull_after=AFTER), (IMAGE, "cache"))
        self.assertEqual(backend.count("pull"), 0)
        self.assertEqual(backend.count("load"), 1)
        self.assertEqual(backend.calls[-1], ["docker", "image", "inspect", IMAGE])

    def test_acquisition_date_is_preserved_on_cache_restore(self):
        record = self.populated()
        self.assertEqual(record["version"], 2)
        self.assertEqual(ci.utc(record["acquired_at"]).utcoffset(), dt.timedelta(0))
        self.prepare(Backend(), no_pull=True)
        self.assertEqual(json.loads((self.root / "provenance.json").read_text()), record)

    def test_invalid_acquisition_date_rejects_before_load_or_pull(self):
        record = self.populated()
        for value in ["invalid", "2026-10-09T21:00:00", "2026-10-09T21:00:00+03:00"]:
            record["acquired_at"] = value
            self.replace_record(record)
            backend = Backend()
            with self.assertRaises(ValueError):
                self.prepare(backend, no_pull=True)
            self.assertEqual(backend.count("load"), 0)
            self.assertEqual(backend.count("pull"), 0)

    def test_ci_success_notice_records_digest_and_date_without_config_contents(self):
        from contextlib import redirect_stdout
        record = self.populated()
        output = io.StringIO()
        with patch.object(ci.sys, "argv", ["prepare", "--image", REFERENCE, "--cache-dir", str(self.root)]), patch.object(ci, "prepare", return_value=(IMAGE, "cache")), patch.dict(ci.os.environ, {"GITHUB_ACTIONS": "true", "GITHUB_OUTPUT": ""}), redirect_stdout(output):
            self.assertEqual(ci.main(), 0)
        self.assertIn("::notice title=Alpine provenance::" + record["repo_digest"], output.getvalue())
        self.assertIn("acquired_at=" + ci.utc(record["acquired_at"]).isoformat(), output.getvalue())

    def test_ci_failure_annotation_escapes_payload_and_preserves_failure(self):
        from contextlib import redirect_stdout, redirect_stderr
        output, error = io.StringIO(), io.StringIO()
        with patch.object(ci.sys, "argv", ["prepare", "--image", REFERENCE, "--cache-dir", str(self.root)]), patch.object(ci, "prepare", side_effect=RuntimeError("Cold pull blocked%\nsecond line")), patch.dict(ci.os.environ, {"GITHUB_ACTIONS": "true"}), redirect_stdout(output), redirect_stderr(error):
            self.assertEqual(ci.main(), 1)
        self.assertIn("::error title=Alpine image preparation failed::Cold pull blocked%25%0Asecond line", output.getvalue())
        self.assertIn("Image preparation failed:", error.getvalue())

    def test_non_ci_failure_remains_stderr_without_workflow_annotation(self):
        from contextlib import redirect_stdout, redirect_stderr
        output, error = io.StringIO(), io.StringIO()
        with patch.object(ci.sys, "argv", ["prepare", "--image", REFERENCE, "--cache-dir", str(self.root)]), patch.object(ci, "prepare", side_effect=RuntimeError("Cold pull blocked")), patch.dict(ci.os.environ, {"GITHUB_ACTIONS": "false"}), redirect_stdout(output), redirect_stderr(error):
            self.assertEqual(ci.main(), 1)
        self.assertEqual(output.getvalue(), "")
        self.assertIn("Cold pull blocked", error.getvalue())

    def test_cold_before_cooldown_never_pulls(self):
        backend = Backend()
        with self.assertRaisesRegex(RuntimeError, "Cold pull blocked"):
            self.prepare(backend, now=NOW, pull_after=AFTER)
        self.assertEqual(backend.count("pull"), 0)

    def test_cold_without_explicit_policy_or_with_no_pull_never_pulls(self):
        for policy in [{}, {"pull_after": AFTER, "no_pull": True}]:
            backend = Backend()
            with self.assertRaises(RuntimeError):
                self.prepare(backend, now=AFTER, **policy)
            self.assertEqual(backend.count("pull"), 0)

    def test_elapsed_cooldown_allows_one_pull_and_records_original_provenance(self):
        backend = Backend()
        self.assertEqual(self.prepare(backend, now=AFTER, pull_after=AFTER), (IMAGE, "single-approved-pull"))
        self.assertEqual(backend.count("pull"), 1)
        record = json.loads((self.root / "provenance.json").read_text())
        self.assertEqual(record["repo_digest"], VALUE["RepoDigests"][0])
        self.assertEqual(record["archive_sha256"], ci.digest(self.root / "image.tar"))

    def test_quota_denial_is_preserved_without_retry_save_or_alternate_source(self):
        backend = Backend(denied=True)
        with self.assertRaisesRegex(RuntimeError, "toomanyrequests"):
            self.prepare(backend, now=AFTER, pull_after=AFTER)
        self.assertEqual(backend.count("pull"), 1)
        self.assertEqual(backend.count("save"), 0)
        self.assertFalse((self.root / "provenance.json").exists())
        self.assertEqual(backend.calls[-1][-1], REFERENCE)

    def test_lookup_failure_does_not_turn_into_network_pull(self):
        backend = Backend(lookup_error=True)
        with self.assertRaisesRegex(RuntimeError, "no pull fallback"):
            self.prepare(backend, now=AFTER, pull_after=AFTER)
        self.assertEqual(backend.count("pull"), 0)

    def test_modified_archive_fails_before_load_and_never_pulls(self):
        self.populated()
        with (self.root / "image.tar").open("ab") as target:
            target.write(b"corruption")
        backend = Backend()
        with self.assertRaisesRegex(ValueError, "integrity mismatch"):
            self.prepare(backend, now=AFTER, pull_after=AFTER)
        self.assertEqual(backend.calls, [])

    def test_target_platform_fields_and_digest_mismatch_fail_closed(self):
        record = self.populated()
        for key, value in [("reference", "ubuntu:24.04"), ("platform", "linux/arm64"), ("repo_digest", "other@sha256:" + "a" * 64), ("version", True), ("image_id", "not-a-hash")]:
            bad = dict(record, **{key: value})
            self.replace_record(bad)
            backend = Backend()
            with self.assertRaises(ValueError):
                self.prepare(backend, now=AFTER, pull_after=AFTER)
            self.assertEqual(backend.calls, [])

    def test_config_hash_mismatch_is_not_hidden_by_archive_hash(self):
        record = self.populated()
        archive(self.root / "image.tar", raw=RAW + b" ")
        record["archive_sha256"] = ci.digest(self.root / "image.tar")
        self.replace_record(record)
        backend = Backend()
        with self.assertRaisesRegex(ValueError, "config identity mismatch"):
            self.prepare(backend)
        self.assertEqual(backend.calls, [])

    def test_archive_traversal_is_rejected_without_host_extraction(self):
        record = self.populated()
        archive(self.root / "image.tar", name="../outside")
        record["archive_sha256"] = ci.digest(self.root / "image.tar")
        self.replace_record(record)
        backend = Backend()
        with self.assertRaisesRegex(ValueError, "Unsafe config"):
            self.prepare(backend)
        self.assertFalse((self.root.parent / "outside").exists())
        self.assertEqual(backend.calls, [])

    def test_cache_alias_and_partial_cache_never_fall_back_to_pull(self):
        self.root.mkdir()
        (self.root / "image.tar").symlink_to(self.root / "absent")
        backend = Backend()
        with self.assertRaises(ValueError):
            self.prepare(backend, now=AFTER, pull_after=AFTER)
        self.assertEqual(backend.calls, [])
        (self.root / "image.tar").unlink()
        (self.root / "provenance.json").write_text("{}")
        with self.assertRaises(OSError):
            self.prepare(backend, now=AFTER, pull_after=AFTER)
        self.assertEqual(backend.calls, [])

    def test_explicit_utc_is_required_and_digest_references_are_exact(self):
        for value in ["2026-10-10T03:00:00", "2026-10-10T03:00:00+01:00"]:
            with self.assertRaises(ValueError):
                ci.utc(value)
        self.assertEqual(ci.utc("2026-10-10T03:00:00Z"), AFTER)
        with self.assertRaises(ValueError):
            ci.registry_digest(VALUE, "alpine@sha256:" + "b" * 64)


if __name__ == "__main__":
    unittest.main()
