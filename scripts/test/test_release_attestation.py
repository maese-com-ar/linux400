"""Synthetic distributions with disposable Ed25519 keys, never release evidence."""
from hashlib import sha256
import io
import json
from pathlib import Path
import subprocess
import sys
import tarfile
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import patch

from test_media_inventory import fixture, COMMIT, VERSION

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "build"))
import release_attestation as release


def manuals(root, commit, *, link=False, omit=None, base="wiki", extra=()):
    guides = [f"{base}/{name}" for name in release.GUIDES]
    index = "Architecture.md" if base == "wiki" else "README.md"
    with tarfile.open(root / release.HANDOVER, "x:", pax_headers={"comment": commit}) as archive:
        for name in (*release.CORE, *guides, f"{base}/architecture/{index}", *extra):
            if name == omit:
                continue
            entry = tarfile.TarInfo(name)
            entry.size = len(name)
            archive.addfile(entry, io.BytesIO(name.encode()))
        if link:
            entry = tarfile.TarInfo("examples/order_entry/link")
            entry.type, entry.linkname = tarfile.SYMTYPE, "/tmp"
            archive.addfile(entry)


def hashes(folder):
    output = folder / "SHA256SUMS"
    output.write_text("".join(f"{release.digest(path)}  {path.name}\n"
                              for path in sorted((folder / "artifacts").iterdir())))
    return release.digest(output)


class Handover(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        root = self.root = Path(temporary.name)
        self.args = SimpleNamespace(directory=root / "bundle", notes=root / "notes", review=root / "report")
        self.args.notes.write_text("# Example\n")
        candidate = dict(source_commit=COMMIT, version=VERSION, media_sha256={})
        self.report = dict(candidate=candidate, profiles={}, pending=["N07"])
        for profile in release.PROFILES:
            stage = root / profile
            data = fixture(stage, profile)
            setattr(self.args, profile, stage)
            files = stage / "artifacts"
            files.mkdir()
            iso = files / f"{profile}.iso"
            iso.write_bytes(profile.encode())
            candidate["media_sha256"][profile] = data["iso_sha256"] = release.digest(iso)
            for item in ("vmlinuz", "BOOTX64.EFI", f"initramfs-{data['alpine']['kernel']}-l400.img"):
                (files / item).write_text(item)
            (files / "components.json").write_text(json.dumps(data))
            self.report["pending"].append(profile + "/F13-licenses")
            self.report["profiles"][profile] = dict(components=dict(archive_manifest_sha256=hashes(stage)))
            (stage / "private.log").write_text("not for release")
        self.args.review.write_text(json.dumps(self.report))
        context = patch.object(release, "manuals", manuals)
        context.start()
        self.addCleanup(context.stop)

    def sign_test_fixture(self):
        output = release.prepare(self.args)
        self.assertEqual(output["signature"], "UNSIGNED")
        self.assertIn("N07", output["pending"])
        self.assertFalse(list(self.args.directory.rglob("*.log")))
        self.args.statement_sha256 = output["statement_sha256"]
        self.args.public_key = self.root / "test.pub"
        self.args.trust_policy = self.root / "trust"
        self.args.signature = self.root / "signature"
        private = self.root / "test.key"
        def openssl(*options):
            subprocess.run([release.signing.OPENSSL, *options], capture_output=True, check=True)
        openssl("genpkey", "-algorithm", "ED25519", "-out", private)
        openssl("pkey", "-in", private, "-pubout", "-out", self.args.public_key)
        openssl("pkeyutl", "-sign", "-rawin", "-inkey", private, "-in", self.args.directory / release.STATEMENT,
                "-out", self.args.signature)
        private.unlink()
        _, self.fingerprint = release.signing.load_key(self.args.public_key, False)
        self.args.trust_policy.write_text(f"{release.TRUST}\nallow {self.fingerprint}\n")
        self.args.trust_policy.chmod(0o600)

    def test_exact_bytes_only_no_original_repository_or_review_at_receiver(self):
        self.sign_test_fixture()
        self.args.review.unlink()
        response = release.verify(self.args)
        self.assertEqual(response["signature"], "VERIFIED")
        self.assertEqual(response["public_key_sha256"], self.fingerprint)
        self.assertCountEqual(response["pending"], self.report["pending"])
        self.assertEqual(response["candidate"], self.report["candidate"])
        for name in [release.NOTES, release.STATEMENT, release.HANDOVER, "degraded/SHA256SUMS",
                     "full/artifacts/full.iso", "degraded/artifacts/components.json", "full/artifacts/BOOTX64.EFI"]:
            item = self.args.directory / name
            saved = item.read_bytes()
            item.write_bytes(saved + b"*")
            with self.subTest(name=name), self.assertRaises(ValueError):
                release.verify(self.args)
            item.write_bytes(saved)
        link = self.args.directory / "full/artifacts/vmlinuz"
        link.unlink()
        link.symlink_to(self.args.full / "artifacts/vmlinuz")
        with self.assertRaises(ValueError):
            release.verify(self.args)

    def test_independent_zip_verifier_is_reproducible_and_has_no_prepare_action(self):
        self.sign_test_fixture()
        program = self.root / "verify.pyz"
        self.assertEqual(release.verifier(program), release.verifier(self.root / "again.pyz"))
        with self.assertRaises(FileExistsError):
            release.verifier(program)
        args = self.args
        command = [sys.executable, "-I", "-B", program]
        result = subprocess.run([*command, "verify", args.directory, "--public-key", args.public_key,
                                 "--signature", args.signature, "--trust-policy", args.trust_policy,
                                 "--statement-sha256", args.statement_sha256],
                                cwd=self.root, capture_output=True, timeout=30)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(json.loads(result.stdout)["publication"], "NOT_AUTHORIZED")
        result = subprocess.run([*command, "prepare"], cwd=self.root, capture_output=True, timeout=30)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn(b"invalid choice", result.stderr)

    def test_signed_legacy_handover_verifies_without_a_checkout(self):
        with patch.object(release, "manuals", lambda root, commit: manuals(root, commit, base="docs")):
            self.sign_test_fixture()
        with patch.object(release.inventory, "ROOT", self.root / "missing"):
            self.assertEqual(release.verify(self.args)["signature"], "VERIFIED")

    def test_manual_roots_cannot_be_mixed_or_missing_required_files(self):
        path = self.root / release.HANDOVER
        for base, other in (("docs", "wiki"), ("wiki", "docs")):
            guide = f"{base}/plan/requirements.md"
            for options in (dict(omit=guide),
                            dict(omit=guide, extra=(f"{other}/plan/requirements.md",)),
                            dict(extra=(f"{other}/architecture/extra.md",)),
                            dict(extra=(f"{base}/plan/internal.md",))):
                with self.subTest(base=base, options=options):
                    manuals(self.root, COMMIT, base=base, **options)
                    with self.assertRaises(ValueError):
                        release.inspect_manuals(path, COMMIT)
                    path.unlink()

    def test_external_trust_policy_has_a_separate_domain_and_key_revocation(self):
        self.sign_test_fixture()
        for first, entry in [("L400-PTF-TRUST-V1", "allow"), (release.TRUST, "revoke"),
                             (release.TRUST, f"allow {self.fingerprint}\nrevoke")]:
            self.args.trust_policy.write_text(f"{first}\n{entry} {self.fingerprint}\n")
            with self.assertRaises(ValueError):
                release.verify(self.args)
        self.args.trust_policy.write_text(f"{release.TRUST}\nallow {self.fingerprint}\n")
        self.args.trust_policy.chmod(0o622)
        with self.assertRaises(ValueError):
            release.verify(self.args)

    def test_wrong_pin_wrong_key_and_invalid_detached_signature_fail(self):
        self.sign_test_fixture()
        with patch.object(self.args, "statement_sha256", "a"*64), self.assertRaises(ValueError):
            release.verify(self.args)
        with patch.object(self.args, "public_key", self.args.notes), self.assertRaises(ValueError):
            release.verify(self.args)
        for invalid in (b"x"*64, b"y"*63, b"z"*65):
            self.args.signature.write_bytes(invalid)
            with self.assertRaises(ValueError):
                release.verify(self.args)

    def test_generated_notes_and_review_cannot_be_swapped_or_duplicated(self):
        from operator_notes import draft
        result = json.loads(self.args.review.read_bytes())
        for item in result["profiles"].values():
            item["components"] = None
        digest = sha256(self.args.review.read_bytes()).hexdigest()
        notes = draft(result, digest)
        for invalid in [notes + notes, notes.replace(digest, "0"*64), notes.replace(digest, "missing")]:
            self.args.notes.write_text(invalid)
            with self.assertRaisesRegex(ValueError, "Operator notes"):
                release.prepare(self.args)
            self.assertFalse(self.args.directory.exists())
        self.args.notes.write_text(notes)
        self.assertEqual(release.prepare(self.args)["signature"], "UNSIGNED")
        self.assertEqual((self.args.directory / release.NOTES).read_text(), notes)

    def test_creation_is_exclusive_and_never_uses_missing_or_extra_files(self):
        release.prepare(self.args)
        with self.assertRaises(FileExistsError):
            release.prepare(self.args)
        (self.args.degraded / "artifacts/extra").write_bytes(b"unknown")
        with patch.object(self.args, "directory", self.root / "retry"), self.assertRaises(ValueError):
            release.prepare(self.args)
        self.assertFalse((self.root / "retry" / release.STATEMENT).exists())

    def test_missing_observations_cannot_be_removed_from_pending_by_an_older_report(self):
        self.report["pending"].remove("N07")
        self.report["workday"] = dict(eligible_for_independent_review=True, review=[],
                                      record_sha256="a"*64, evidence=dict(checked=31, distinct=31))
        self.args.review.write_text(json.dumps(self.report))
        with self.assertRaisesRegex(ValueError, "workday evidence"):
            release.prepare(self.args)
        self.assertFalse(self.args.directory.exists())

    def test_rehashing_a_different_archive_does_not_update_the_review(self):
        (self.args.full / "artifacts/vmlinuz").write_bytes(b"replacement")
        hashes(self.args.full)
        with self.assertRaisesRegex(ValueError, "differs from reviewed"):
            release.prepare(self.args)

    def test_mixed_revisions_or_sdks_or_hidden_license_pending_fail(self):
        path = self.args.full / "artifacts/components.json"
        data = json.loads(path.read_text())
        for field in ("source_commit", "sdk_manifest_sha256", "runtime_version", "license"):
            if field == "license":
                self.report["pending"].remove("full/F13-licenses")
                changed = data
            else:
                changed = dict(data, **{field: {"source_commit": "b"*40, "sdk_manifest_sha256": "f"*64,
                                                "runtime_version": "0.3.0"}[field]})
            path.write_text(json.dumps(changed))
            self.report["profiles"]["full"]["components"]["archive_manifest_sha256"] = hashes(self.args.full)
            self.args.review.write_text(json.dumps(self.report))
            with self.subTest(field=field), patch.object(self.args, "directory", self.root / field), \
                    self.assertRaises(ValueError):
                release.prepare(self.args)

    def test_both_transfer_commands_build_from_just_the_listed_station_inputs(self):
        import shutil
        station = self.root / "offline"
        for member in release.STATION:
            target = station / member
            target.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(release.inventory.ROOT / member, target)
        for kind in ("savsys", "ptf"):
            tool = station / kind
            subprocess.run([sys.executable, "-I", "-B", "scripts/build/build_ptf_server.py",
                            "--tool", kind, tool], cwd=station, check=True, timeout=10)
            result = subprocess.run([sys.executable, "-I", "-B", tool, "--help"], cwd=station,
                                    capture_output=True, check=True, timeout=10)
            self.assertIn(b"copy,serve,fetch", result.stdout)

    def test_handover_requires_the_source_revision_and_ordinary_files(self):
        for commit, options in (("f"*40, {}), (COMMIT, {"link": True}), (COMMIT, {"omit": release.CORE[-1]}),
                                (COMMIT, {"omit": "l400-ptf-server/l400_savsys_transfer.py"})):
            path = self.root / release.HANDOVER
            manuals(self.root, commit, **options)
            with self.assertRaises(ValueError):
                release.inspect_manuals(path, COMMIT)
            path.unlink()
