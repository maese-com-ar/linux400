"""Single-file SAVSYS delivery. Only disposable certificates and loopback."""
import hashlib
import io
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import Mock, patch

if __name__ == "__main__":
    sys.path.insert(0, str(Path(__file__).resolve().parent))
from test_ptf_service import ServiceFixture, identities, build_ptf_server
import l400_savsys_transfer as service
import l400_system_image as image


class BackupTransfer(ServiceFixture, unittest.TestCase):
    age_bin = None

    @classmethod
    def setUpClass(cls):
        home = tempfile.TemporaryDirectory()
        cls.addClassCleanup(home.cleanup)
        cls.work = Path(home.name)
        cls.tool = cls.work / "l400-savsys-transfer"
        build_ptf_server.build(cls.tool, "savsys")
        identities(cls.work)

    def setUp(self):
        tmp = tempfile.TemporaryDirectory(dir=self.work)
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        self.volume = self.root / "from"
        self.output = self.root / "to"
        self.volume.mkdir()
        self.output.mkdir()
        self.source = self.volume / service.SLOT
        self.target = self.output / service.SLOT
        self.data = service.PREFIX + b"x" * (2 * service.CHUNK + 29)
        self.source.write_bytes(self.data)
        self.source.chmod(0o600)
        self.expected = hashlib.sha256(self.data).hexdigest()

    def command(self, action="copy", **overrides):
        args = dict(size=len(self.data), sha256=self.expected)
        if action != "fetch":
            args["volume"] = self.volume
        if action != "serve":
            args["output"] = self.output
        if action != "copy":
            self.add_tls(args, action)
        args.update(overrides)
        return [sys.executable, "-I", "-B", str(self.tool), action] + [
            part for k, value in args.items() for part in ("--" + k.replace("_", "-"), str(value))]

    def attempt(self, action="copy", success=False, **overrides):
        result = subprocess.run(self.command(action, **overrides), capture_output=True, timeout=30)
        self.assertEqual(result.returncode, 0 if success else 1, result.stderr)
        for secret in (b"PRIVATE KEY", b"AGE-SECRET", b"Traceback", str(self.root).encode()):
            self.assertNotIn(secret, result.stderr + result.stdout)
        if success:
            receipt = json.loads(result.stdout)
            self.assertEqual((receipt["size"], receipt["sha256"]), (len(self.data), self.expected))
            self.assertEqual(receipt["result"], "COPIED")
            self.assertEqual(receipt["recovery"], "UNVERIFIED")
            self.assertEqual(receipt["peer_sha256"] is None, action == "copy")
            self.assertEqual(self.target.read_bytes(), self.data)
            self.assertEqual(self.target.stat().st_mode & 0o777, 0o600)
        else:
            self.assertEqual(result.stdout, b"")

    def test_reproducible_private_copy_and_no_replace(self):
        tool = self.root / "again"
        build_ptf_server.build(tool, "savsys")
        self.assertEqual(tool.read_bytes(), self.tool.read_bytes())
        self.attempt(success=True)
        self.target.write_bytes(b"older")
        self.attempt()
        self.assertEqual(self.target.read_bytes(), b"older")
        self.target.unlink()
        self.target.symlink_to("nonexistent")
        self.attempt()
        self.assertTrue(self.target.is_symlink())
        self.assertFalse(self.target.exists())

    def test_rejects_size_hash_plaintext_even_if_pinned_and_ambiguous_options(self):
        for args in (dict(size=0), dict(size=len(self.data) - 1), dict(size=image.MAX_SIZE * 2),
                     dict(sha256="0" * 64), dict(sha256="X" * 64)):
            self.attempt(**args)
        value = b"AGE-SECRET-KEY-PQ-1" + b"A" * 100
        self.source.write_bytes(value)
        self.attempt(size=len(value), sha256=hashlib.sha256(value).hexdigest())
        proc = subprocess.run(self.command() + ["--size", "2"], capture_output=True, timeout=10)
        self.assertEqual(proc.returncode, 2)
        self.assertEqual(list(self.output.iterdir()), [])

    def test_not_a_general_file_server(self):
        self.source.chmod(0o644)
        self.attempt()
        self.source.chmod(0o600)
        another = self.root / "other"
        os.link(self.source, another)
        self.attempt()
        self.source.unlink()
        self.source.symlink_to(another)
        self.attempt()
        self.source.unlink()
        os.mkfifo(self.source)
        self.attempt()
        self.source.unlink()
        another.rename(self.source)
        link = self.root / "link"
        link.symlink_to(self.volume, target_is_directory=True)
        self.attempt(volume=link)
        self.output.chmod(0o777)
        self.attempt()
        self.assertEqual(list(self.output.iterdir()), [])

    def exchange(self):
        with self.offer() as server:
            self.attempt("fetch", success=True)
            self.assertEqual(server.wait(15), 0, server.stderr.read())
            self.assertEqual(json.loads(server.stdout.read())["result"], "SENT")

    def test_authenticated_multiblock_and_optional_rescue_round_trip(self):
        if not self.age_bin:
            self.exchange()
            return
        # Real age, fresh disposable identity, no key in argv, logs or files.
        self.source.unlink()
        keygen = self.age_bin / "age-keygen"
        key = subprocess.check_output([keygen, "-pq"], stderr=subprocess.PIPE, timeout=20)
        public = subprocess.check_output([keygen, "-y"], input=key, timeout=20).decode().strip()
        private = next(line for line in key.decode().splitlines() if line.startswith("AGE-SECRET-"))
        raw = image.ZERO + os.urandom(image.BLOCK) + image.ZERO + b"T" * 512
        inventory = dict(disk_guid="35b440ce-6da1-4112-8141-a47558695022", profile="full",
                         pool_guid="19", disk_bytes=len(raw), sector_bytes=512, postgres_id="1234")
        with patch.object(image, "AGE", (str(self.age_bin / "age"),)):
            self.expected = image.save(io.BytesIO(raw), inventory, self.source, public)
            self.data = self.source.read_bytes()
            self.assertGreater(len(self.data), service.CHUNK * 2)
            self.exchange()
            with image.verified(self.target, self.expected, private, (len(raw), 512)) as (meta, restore):
                self.assertEqual(inventory, meta)
                with tempfile.TemporaryFile() as disk:
                    disk.truncate(len(raw))
                    restore(disk)
                    disk.seek(0)
                    self.assertEqual(raw, disk.read())

    def test_wrong_peer_size_and_generation_never_publish(self):
        for args in [dict(peer_sha256="0" * 64), dict(size=len(self.data) + 1), dict(sha256="0" * 64),
                     dict(cert=self.work / "other.pem", key=self.work / "other.key")]:
            with self.offer() as server:
                self.attempt("fetch", **args)
                self.assertNotEqual(server.wait(15), 0)
            self.assertEqual(list(self.output.iterdir()), [])

    def test_protocol_is_separate_from_maintenance_packages(self):
        import l400_ptf_service as ptf
        with self.offer() as server:
            with patch.object(service, "PROTOCOL", ptf.PROTOCOL):
                from argparse import Namespace
                fields = {}
                self.add_tls(fields, "fetch")
                args = Namespace(action="fetch", size=len(self.data), sha256=self.expected, output=self.output, **fields)
                with self.assertRaises((ValueError, OSError)):
                    service.process(args)
            self.assertNotEqual(server.wait(15), 0)
        self.assertEqual(list(self.output.iterdir()), [])

    def test_source_change_and_late_destination_conflict(self):
        args = Mock(volume=self.volume, output=self.output, size=len(self.data), sha256=self.expected)
        with service.source(args) as read:
            self.source.write_bytes(self.data[:100])
            with self.assertRaises(ValueError):
                read(1)
        with self.assertRaises(FileExistsError), service.destination(args) as write:
            write(self.data)
            self.target.write_bytes(b"existing")
        self.assertEqual(self.target.read_bytes(), b"existing")
        self.assertEqual(list(self.output.iterdir()), [self.target])

    def test_short_long_and_altered_streams_preserve_the_destination(self):
        data = service.PREFIX + b"a"
        args = Mock(size=len(data), sha256=hashlib.sha256(data).hexdigest(), output=self.output)
        offer = service.OFFER.pack(len(data), bytes.fromhex(args.sha256))
        for blocks in ([offer, data[:10], b""], [offer, data, b"z"], [offer, data[:-1] + b"b", b""],
                       [offer, b"z" * len(data)], [b"z" * len(offer)]):
            stream = Mock()
            stream.recv.side_effect = blocks
            with self.assertRaises(ValueError), service.destination(args) as write:
                service.receive(args, stream, offer, write)
            self.assertEqual(list(self.output.iterdir()), [])

    def test_no_space_and_failed_durable_write(self):
        args = Mock(size=len(self.data), sha256=self.expected, output=self.output)
        with patch.object(os, "statvfs", return_value=Mock(f_bavail=0, f_frsize=4096)):
            with self.assertRaises(ValueError), service.destination(args):
                self.fail("No space")
        with patch.object(os, "fsync", side_effect=OSError("failed")):
            with self.assertRaises(OSError), service.destination(args) as write:
                write(self.data)
        self.assertEqual(list(self.output.iterdir()), [])


if __name__ == "__main__":
    os.umask(0o077)
    if sys.argv[1:2] == ["--age-bin"]:
        BackupTransfer.age_bin = Path(sys.argv[2]).resolve(strict=True)
        del sys.argv[1:3]
    unittest.main()
