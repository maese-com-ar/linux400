"""Media-only encryption, including an optional previous-ISO restore check."""
import hashlib
import io
import os
from pathlib import Path
import subprocess
import sys
import tarfile
import tempfile
import unittest
from unittest.mock import patch

SCRIPTS = Path(__file__).resolve().parents[1]
sys.path[:0] = [str(SCRIPTS / d) for d in ('build', 'runtime')]
import container_policy
import recovery_tools
import terminal_rootfs
import l400_system_image as image


class Tools(unittest.TestCase):
    def test_tree_and_numeric_archive_omit_rescue_binaries(self):
        with tempfile.TemporaryDirectory() as tmp:
            directory = Path(tmp)
            root = directory / 'stage'
            tools = root / 'usr/bin'
            tools.mkdir(parents=True)
            for name in ('age', 'age-keygen', 'age-inspect', 'age-plugin-batchpass', 'ssh'):
                (tools / name).write_bytes(b'fixture')
            archive = directory / 'stage.tar'
            with tarfile.open(archive, 'w') as stream:
                stream.add(root, arcname='.')
            container_policy.filter_archive(archive, directory / 'filtered.tar')
            terminal_rootfs.package(root, directory / 'terminal.tar')
            for name in ('filtered.tar', 'terminal.tar'):
                with tarfile.open(directory / name) as stream:
                    container_policy.inspect_layer(stream)
                    self.assertEqual([m.name for m in stream if m.isfile()], ['./usr/bin/ssh'])
            self.assertEqual(len(list(tools.iterdir())), 5)
            with tarfile.open(archive) as stream, self.assertRaises(ValueError):
                container_policy.inspect_layer(stream)

    def test_old_apk_and_bad_binary_fail_closed(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            for name in ('age', 'age-keygen'):
                (root / name).write_bytes(b'wrong')
                (root / name).chmod(0o755)
            with self.assertRaises(ValueError):
                recovery_tools.check(root)
            for path, data in [('etc/apk/world', b'bash\nage\n'), ('lib/apk/db/installed', b'P:age\nV:1')]:
                with tarfile.open(root / 'old.tar', 'w') as tar:
                    member = tarfile.TarInfo(path)
                    member.size = len(data)
                    tar.addfile(member, io.BytesIO(data))
                with self.assertRaisesRegex(ValueError, 'APK'):
                    container_policy.filter_archive(root / 'old.tar', root / Path(path).name)

    @unittest.skipUnless(os.getenv('L400_PREVIOUS_ROOT') and os.getenv('L400_RECOVERY_TOOLS'),
                         'Requires trusted prior media and new binaries')
    def test_previous_savsys_round_trip_and_corruption(self):
        previous = Path(os.environ['L400_PREVIOUS_ROOT'])
        new = Path(os.environ['L400_RECOVERY_TOOLS'])
        recovery_tools.check(new)
        loader = previous / 'lib/ld-musl-x86_64.so.1'
        old = previous / 'usr/bin'
        key = subprocess.check_output([loader, old / 'age-keygen', '-pq'], stderr=subprocess.PIPE)
        recipient = subprocess.check_output([loader, old / 'age-keygen', '-y'], input=key).decode().strip()
        identity = next(line for line in key.decode().splitlines() if line.startswith('AGE-SECRET-'))
        raw = 3 * image.ZERO + b'D' * 512
        geometry = len(raw), 512
        with tempfile.TemporaryDirectory() as tmp:
            for profile in ('full', 'degraded'):
                metadata = dict(profile=profile, disk_bytes=len(raw), sector_bytes=512, postgres_id='1234',
                                disk_guid='35b440ce-6da1-4112-8141-a47558695022',
                                pool_guid='19' if profile == 'full' else None)
                archive = Path(tmp) / profile
                with patch.object(image, 'AGE', (loader, old / 'age')):
                    pin = image.save(io.BytesIO(raw), metadata, archive, recipient)
                with patch.object(image, 'AGE', (new / 'age',)):
                    with image.verified(archive, pin, identity, geometry) as (info, restore):
                        self.assertEqual(info, metadata)
                        with tempfile.TemporaryFile() as disk:
                            disk.truncate(len(raw))
                            restore(disk)
                            disk.seek(0)
                            self.assertEqual(disk.read(), raw)
                    corrupt = bytearray(archive.read_bytes())
                    corrupt[-1] ^= 1
                    archive.write_bytes(corrupt)
                    for digest in (pin, hashlib.sha256(corrupt).hexdigest()):
                        with self.assertRaises(ValueError), image.verified(archive, digest, identity, geometry):
                            self.fail('Corrupt image reached the write phase')


if __name__ == '__main__':
    unittest.main()
