#!/usr/bin/env python3
"""Synthetic restore/corruption/budget checks; no host or runtime setup."""
import hashlib
import contextlib
import importlib.util
import io
import json
import os
from pathlib import Path
import tarfile
import tempfile
import unittest
from unittest.mock import patch
import zipfile

SPEC = importlib.util.spec_from_file_location("checkpoint", Path(__file__).parents[1] / "dev/artifact_checkpoint.py")
cp = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(cp)


class CheckpointTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory(prefix="linux400-checkpoint-test-")
        self.addCleanup(self.tmp.cleanup)
        self.root = Path(self.tmp.name)
        self.source = self.root / "source"
        self.source.mkdir(mode=0o700)
        self.base = self.root / "base.tar.gz"
        self.delta = self.root / "increment.zip"
        self.output = self.root / "restored"
        self.base_files = {"same": b"unchanged\0data", "nested/changed": b"old", "deleted": b"old"}
        self.make_base(self.base_files)
        self.write_source("same", self.base_files["same"])
        self.write_source("nested/changed", b"new\xffdata")
        self.write_source("new-empty", b"")

    def sha(self, path):
        return hashlib.sha256(path.read_bytes()).hexdigest()

    def make_base(self, files, transform=lambda x: x, extra=None):
        rows = [{"path": n, "bytes": len(d), "mode": 0o600, "sha256": hashlib.sha256(d).hexdigest()}
                for n, d in files.items()]
        manifest = json.dumps({"entries": transform(rows)}).encode()
        with tarfile.open(self.base, "w:gz") as tar:
            for n, d in [("MANIFEST.json", manifest)] + [("artifacts/" + n, d) for n, d in files.items()] + (extra or []):
                info = tarfile.TarInfo(n)
                info.size, info.mode = len(d), 0o600
                tar.addfile(info, io.BytesIO(d))
        self.base_sha = self.sha(self.base)

    def write_source(self, name, data, mode=0o600):
        path = self.source / name
        path.parent.mkdir(parents=True, exist_ok=True, mode=0o700)
        fd = os.open(path, os.O_WRONLY | os.O_CREAT | os.O_TRUNC, mode)
        with os.fdopen(fd, "wb") as stream:
            stream.write(data)

    def create(self, **kwargs):
        return cp.create(self.source, self.base, self.base_sha, self.delta, **({"reserve": 0, "maximum": cp.BLOCK} | kwargs))

    def restore(self, **kwargs):
        return cp.restore(self.base, self.base_sha, self.delta, self.sha(self.delta), self.output, **({"reserve": 0} | kwargs))

    def rewrite(self, transform=lambda x: x, extra=None):
        with zipfile.ZipFile(self.delta) as archive:
            data = {n: archive.read(n) for n in archive.namelist()}
        data["MANIFEST.json"] = json.dumps(transform(json.loads(data["MANIFEST.json"]))).encode()
        data.update(extra or {})
        with zipfile.ZipFile(self.delta, "w", compression=zipfile.ZIP_DEFLATED) as archive:
            for name, content in data.items():
                archive.writestr(name, content)

    def test_roundtrip_add_change_remove_empty_and_binary(self):
        before = self.base.read_bytes()
        result = self.create()
        self.assertEqual((result["files"], result["reused"]), (3, 1))
        with zipfile.ZipFile(self.delta) as z:
            self.assertEqual(set(z.namelist()), {"MANIFEST.json", "artifacts/nested/changed", "artifacts/new-empty"})
        expected_bytes = sum((self.source / n).stat().st_size for n in ("same", "nested/changed", "new-empty"))
        self.assertEqual(self.restore(), {"files": 3, "bytes": expected_bytes, "verified": True})
        self.assertFalse((self.output / "deleted").exists())
        for name in ["same", "nested/changed", "new-empty"]:
            self.assertEqual((self.source / name).read_bytes(), (self.output / name).read_bytes())
            self.assertEqual((self.output / name).stat().st_mode & 0o777, 0o600)
        self.assertEqual(before, self.base.read_bytes())

    def test_all_unchanged_reference_no_payload(self):
        self.make_base({"same": self.base_files["same"], "nested/changed": b"new\xffdata", "new-empty": b""})
        self.assertEqual(self.create()["reused"], 3)
        with zipfile.ZipFile(self.delta) as z:
            self.assertEqual(z.namelist(), ["MANIFEST.json"])
        self.assertTrue(self.restore()["verified"])

    def test_selected_files_avoid_copy_and_exclude_unselected_content(self):
        (self.source / "unselected-link").symlink_to(self.base)
        result = self.create(names=["same", "new-empty"])
        self.assertEqual((result["files"], result["reused"]), (2, 1))
        self.restore()
        self.assertEqual({p.relative_to(self.output).as_posix() for p in self.output.rglob('*') if p.is_file()}, {"same", "new-empty"})

    def test_invalid_selected_lists_never_publish(self):
        for names in [[], {}, ["../escape"], ["same", "same"], ["same"] * (cp.MAX_FILES + 1)]:
            with self.subTest(names=str(names)[:80]):
                with self.assertRaises(ValueError):
                    self.create(names=names)
                self.assertFalse(self.delta.exists())

    def test_selected_directory_symlink_cannot_escape(self):
        (self.source / "linkdir").symlink_to(self.root, target_is_directory=True)
        with self.assertRaises(OSError):
            self.create(names=["linkdir/base.tar.gz"])
        self.assertFalse(self.delta.exists())

    def test_missing_selected_file_never_publishes(self):
        with self.assertRaises(FileNotFoundError):
            self.create(names=["missing"])
        self.assertFalse(self.delta.exists())

    def test_mode_only_reuses_bytes(self):
        self.write_source("executable", self.base_files["same"], 0o700)
        self.make_base({"executable": self.base_files["same"]})
        self.assertEqual(self.create()["reused"], 1)
        self.restore()
        self.assertEqual((self.output / "executable").stat().st_mode & 0o777, 0o700)

    def test_wrong_base_digest(self):
        self.base_sha = "0" * 64
        with self.assertRaisesRegex(ValueError, "SHA256 mismatch"):
            self.create()
        self.assertFalse(self.delta.exists())

    def test_wrong_delta_digest_before_destination(self):
        self.create()
        with self.assertRaisesRegex(ValueError, "SHA256 mismatch"):
            cp.restore(self.base, self.base_sha, self.delta, "0" * 64, self.output, 0)
        self.assertFalse(self.output.exists())

    def test_bad_base_payload_hash(self):
        self.make_base(self.base_files, lambda rows: [dict(r, sha256="0" * 64) for r in rows])
        with self.assertRaisesRegex(ValueError, "artifact SHA256"):
            self.create()

    def test_duplicate_base_paths(self):
        self.make_base(self.base_files, lambda rows: rows + [rows[0]])
        with self.assertRaisesRegex(ValueError, "duplicate artifact"):
            self.create()

    def test_unexpected_base_member(self):
        self.make_base(self.base_files, extra=[("unexpected", b"x")])
        with self.assertRaisesRegex(ValueError, "unexpected base"):
            self.create()

    def test_create_does_not_overwrite(self):
        self.delta.write_bytes(b"precious")
        with self.assertRaisesRegex(ValueError, "already exists"):
            self.create()
        self.assertEqual(self.delta.read_bytes(), b"precious")

    def test_restore_does_not_overwrite(self):
        self.create()
        self.output.mkdir()
        (self.output / "precious").write_bytes(b"keep")
        with self.assertRaisesRegex(ValueError, "already exists"):
            self.restore()
        self.assertEqual((self.output / "precious").read_bytes(), b"keep")

    def test_output_symlink_not_overwritten(self):
        self.delta.symlink_to(self.base)
        with self.assertRaisesRegex(ValueError, "already exists"):
            self.create()
        self.assertEqual(self.sha(self.base), self.base_sha)

    def test_source_file_symlink_rejected(self):
        (self.source / "link").symlink_to(self.base)
        with self.assertRaises(OSError):
            self.create()
        self.assertFalse(self.delta.exists())

    def test_source_directory_symlink_rejected(self):
        (self.source / "link").symlink_to(self.root, target_is_directory=True)
        with self.assertRaisesRegex(ValueError, "symlink directory"):
            self.create()

    def test_fifo_source_rejected_without_blocking(self):
        os.mkfifo(self.source / "pipe", 0o600)
        with self.assertRaisesRegex(ValueError, "unsupported source"):
            self.create()

    def test_base_symlink_rejected(self):
        link = self.root / "link"
        link.symlink_to(self.base)
        with self.assertRaises(OSError):
            cp.create(self.source, link, self.base_sha, self.delta, 0, cp.BLOCK)

    def test_delta_symlink_rejected(self):
        self.create()
        link = self.root / "link"
        link.symlink_to(self.delta)
        with self.assertRaises(OSError):
            cp.restore(self.base, self.base_sha, link, self.sha(self.delta), self.output, 0)

    def test_output_budget_refuses_without_publication(self):
        with self.assertRaisesRegex(ValueError, "output budget"):
            self.create(maximum=16)
        self.assertFalse(self.delta.exists())

    def test_create_preserves_reserve(self):
        with patch.object(cp, "free_bytes", return_value=0):
            with self.assertRaisesRegex(ValueError, "reserve"):
                self.create()
        self.assertFalse(self.delta.exists())

    def test_restore_budget_before_destination(self):
        self.create()
        with patch.object(cp, "free_bytes", return_value=0):
            with self.assertRaisesRegex(ValueError, "restoration budget"):
                self.restore()
        self.assertFalse(self.output.exists())

    def test_metadata_rejections_before_destination(self):
        changes = {
            "traversal": lambda m: dict(m, entries=[dict(m["entries"][0], path="../escape")]),
            "absolute": lambda m: dict(m, entries=[dict(m["entries"][0], path="/escape")]),
            "noncanonical": lambda m: dict(m, entries=[dict(m["entries"][0], path="a//b")]),
            "prefix-conflict": lambda m: dict(m, entries=[dict(m["entries"][0], path="same"), dict(m["entries"][1], path="same/child")]),
            "duplicates": lambda m: dict(m, entries=m["entries"] + [m["entries"][0]]),
            "wrong-base": lambda m: dict(m, base_archive_sha256="0" * 64),
            "version": lambda m: dict(m, version=2),
            "negative-size": lambda m: dict(m, entries=[dict(m["entries"][0], bytes=-1)]),
            "huge-size": lambda m: dict(m, entries=[dict(m["entries"][0], bytes=cp.MAX_TOTAL + 1)]),
            "unsafe-mode": lambda m: dict(m, entries=[dict(m["entries"][0], mode=0o4755)]),
            "bad-source": lambda m: dict(m, entries=[dict(m["entries"][0], source="remote")]),
            "bad-reference": lambda m: dict(m, entries=[dict(m["entries"][0], source="base", sha256="0" * 64)]),
        }
        for name, transform in changes.items():
            with self.subTest(name=name):
                self.delta.unlink(missing_ok=True)
                self.create()
                self.rewrite(transform)
                with self.assertRaises((ValueError, KeyError)):
                    self.restore()
                self.assertFalse(self.output.exists())
        self.assertFalse((self.root / "escape").exists())

    def test_extra_delta_member_rejected(self):
        self.create()
        self.rewrite(extra={"unexpected": b"data"})
        with self.assertRaisesRegex(ValueError, "unexpected delta"):
            self.restore()
        self.assertFalse(self.output.exists())

    def test_corrupt_payload_never_reports_success(self):
        self.create()
        self.rewrite(extra={"artifacts/nested/changed": b"BAD\xffdata"})
        with self.assertRaisesRegex(ValueError, "restored artifact SHA256"):
            self.restore()

    def test_duplicate_manifest_json_key(self):
        self.create()
        self.rewrite(extra={"MANIFEST.json": b'{"version":1,"version":1}'})
        with self.assertRaisesRegex(ValueError, "duplicate JSON"):
            self.restore()
        self.assertFalse(self.output.exists())

    def test_manifest_limit(self):
        self.create()
        self.rewrite(extra={"MANIFEST.json": b" " * (cp.MAX_MANIFEST + 1)})
        with self.assertRaisesRegex(ValueError, "manifest too large"):
            self.restore()

    def test_duplicate_zip_member(self):
        self.create()
        import warnings
        with warnings.catch_warnings():
            warnings.simplefilter("ignore", UserWarning)
            with zipfile.ZipFile(self.delta, "a") as z:
                z.writestr("MANIFEST.json", b"{}")
        with self.assertRaisesRegex(ValueError, "duplicate/missing delta"):
            self.restore()
        self.assertFalse(self.output.exists())

    def test_source_changed_between_inventory_and_copy(self):
        original = cp.source_file
        calls = {}
        def changed(root_fd, name):
            calls[name] = calls.get(name, 0) + 1
            if name == "nested/changed" and calls[name] == 2:
                self.write_source(name, b"different bytes")
            return original(root_fd, name)
        with patch.object(cp, "source_file", side_effect=changed):
            with self.assertRaisesRegex(ValueError, "source changed since inventory"):
                self.create()
        self.assertFalse(self.delta.exists())

    def test_base_changed_before_publication(self):
        original = cp.base_archive
        @contextlib.contextmanager
        def changed(*args):
            with original(*args) as result:
                yield result
                with self.base.open("ab") as stream:
                    stream.write(b"changed")
        with patch.object(cp, "base_archive", side_effect=changed):
            with self.assertRaisesRegex(ValueError, "archive changed during use"):
                self.create()
        self.assertFalse(self.delta.exists())

    def test_symlink_typed_zip_member_rejected(self):
        self.create()
        with zipfile.ZipFile(self.delta) as archive:
            data = {n: archive.read(n) for n in archive.namelist()}
        with zipfile.ZipFile(self.delta, "w") as archive:
            for name, content in data.items():
                info = zipfile.ZipInfo(name)
                info.create_system = 3
                info.external_attr = (0o120777 if name == "artifacts/nested/changed" else 0o100600) << 16
                archive.writestr(info, content)
        with self.assertRaisesRegex(ValueError, "unsupported delta member type"):
            self.restore()
        self.assertFalse(self.output.exists())

    def test_incompatible_umask_reports_incomplete_not_success(self):
        previous = os.umask(0o022)
        try:
            self.write_source("public", b"public", 0o644)
        finally:
            os.umask(previous)
        self.assertEqual((self.source / "public").stat().st_mode & 0o777, 0o644)
        self.create()
        previous = os.umask(0o077)
        try:
            with self.assertRaisesRegex(ValueError, "umask"):
                self.restore()
        finally:
            os.umask(previous)

    def test_sparse_or_link_base_member(self):
        with tarfile.open(self.base, "w:gz") as tar:
            rows = [{"path": "link", "mode": 0o600, "bytes": 0, "sha256": hashlib.sha256(b"").hexdigest()}]
            data = json.dumps({"entries": rows}).encode()
            info = tarfile.TarInfo("MANIFEST.json")
            info.size, info.mode = len(data), 0o600
            tar.addfile(info, io.BytesIO(data))
            link = tarfile.TarInfo("artifacts/link")
            link.type, link.linkname, link.mode = tarfile.SYMTYPE, "../../escape", 0o600
            tar.addfile(link)
        self.base_sha = self.sha(self.base)
        with self.assertRaisesRegex(ValueError, "base metadata"):
            self.create()
        self.assertFalse((self.root / "escape").exists())

    def test_truncated_zip(self):
        self.create()
        self.delta.write_bytes(self.delta.read_bytes()[:64])
        with self.assertRaises(zipfile.BadZipFile):
            self.restore()
        self.assertFalse(self.output.exists())


if __name__ == "__main__":
    unittest.main()
