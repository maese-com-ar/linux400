"""Regular files only. The real encrypted transfer runs in the isolated QEMU test."""
from contextlib import contextmanager
import hashlib
import io
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch
import zlib

import importlib.util

MODULE = Path(__file__).resolve().parents[1] / 'runtime/l400_system_image.py'
spec = importlib.util.spec_from_file_location('system_image', MODULE)
image = importlib.util.module_from_spec(spec)
spec.loader.exec_module(image)


class ColdImageTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.raw = b'A' * image.BLOCK + image.ZERO + b'B' * image.BLOCK + b'E' * 512
        cls.inventory = dict(disk_guid='35b440ce-6da1-4112-8141-a47558695022', profile='full', pool_guid='13',
                             disk_bytes=len(cls.raw), sector_bytes=512, postgres_id='156')
        cls.geometry = len(cls.raw), 512
        stream = io.BytesIO()
        image.write_image(io.BytesIO(cls.raw), stream, cls.inventory)
        cls.archive = stream.getvalue()

    def test_sparse_blocks_and_short_final_block(self):
        self.assertLess(len(self.archive), 65536)
        blocks = []
        metadata, _ = image.inspect_image(io.BytesIO(self.archive), self.geometry,
                                          lambda offset, raw: blocks.append((offset, raw)))
        self.assertEqual(metadata, self.inventory)
        self.assertEqual([offset for offset, _ in blocks], [i * image.BLOCK for i in range(4)])
        self.assertEqual(b''.join(block for _, block in blocks), self.raw)

    def test_old_disks_are_readable_without_zstd_and_have_the_same_inventory_and_digest(self):
        legacy = io.BytesIO()
        image.write_image(io.BytesIO(self.raw), legacy, self.inventory, image.V1)
        self.assertTrue(legacy.getvalue().startswith(image.V1))
        current = image.inspect_image(io.BytesIO(self.archive))
        legacy.seek(0)
        with patch.object(image, 'zstd', None):
            self.assertEqual(image.inspect_image(legacy), current)
            with self.assertRaisesRegex(ValueError, 'Zstandard'):
                image.inspect_image(io.BytesIO(image.V2))

    @unittest.skipUnless(image.zstd, 'Python 3.14 with compression.zstd required')
    def test_one_bounded_zstd_frame_per_nonzero_block(self):
        self.assertTrue(self.archive.startswith(image.V2))
        raw = b'C' * 4096
        frame = image.zstd.compress(raw)
        self.assertEqual(image.decode(frame, image.V2, len(raw)), raw)
        for invalid in [frame[:-1], frame * 2, frame + b'\0', zlib.compress(raw),
                        image.zstd.compress(raw[:-1]), image.zstd.compress(bytes(image.BLOCK + 1))]:
            with self.subTest(payload=len(invalid)), self.assertRaises(ValueError):
                image.decode(invalid, image.V2, len(raw))

    @unittest.skipUnless(image.zstd, 'Python 3.14 with compression.zstd required')
    def test_worker_error_stops_the_image_without_a_final_digest(self):
        stream = io.BytesIO()
        with patch.object(image, 'encode', side_effect=OSError('short write')), self.assertRaises(OSError):
            image.write_image(io.BytesIO(self.raw), stream, self.inventory)
        self.assertLess(len(stream.getvalue()), 4096)
        with self.assertRaises(ValueError):
            image.inspect_image(io.BytesIO(stream.getvalue()))

    def test_conflicting_metadata_and_wrong_geometry_fail(self):
        for size in [(len(self.raw), 4096), (len(self.raw) + 512, 512)]:
            with self.subTest(size=size), self.assertRaises(ValueError):
                image.inspect_image(io.BytesIO(self.archive), size)
        for fields in [dict(profile='dev'), dict(pool_guid=None), dict(disk_bytes=123),
                       dict(postgres_id=''), dict(sector_bytes=1024), dict(version=1)]:
            with self.subTest(fields=fields), self.assertRaises((TypeError, ValueError)):
                image.validate(dict(self.inventory, **fields))

    def test_corruption_truncation_multiple_images_and_expansion_are_rejected(self):
        header = self.archive[:len(image.MAGIC) + 4 + len(image.canonical(self.inventory))]
        expanded = zlib.compress(bytes(image.BLOCK + 1))
        for data in [self.archive[:-1], self.archive[:21], b'X' + self.archive[1:], self.archive * 2,
                     self.archive[:-32] + bytes(32), header + image.SIZE.pack(2**32 - 1),
                     header + image.SIZE.pack(len(expanded)) + expanded]:
            with self.subTest(length=len(data)), self.assertRaises((ValueError, zlib.error)):
                image.inspect_image(io.BytesIO(data))

    @contextmanager
    def fixture(self):
        # Only replace the external codec. Keep file binding, checksums and
        # destination publication identical to the rescue environment.
        def inspect(stream, _, geometry, consume):
            stream.seek(0)
            return image.inspect_image(stream, geometry, consume)

        with tempfile.TemporaryDirectory() as folder, tempfile.TemporaryFile() as disk, \
                patch.object(image, 'decrypt', side_effect=inspect):
            source = Path(folder) / 'image'
            source.write_bytes(self.archive)
            source.chmod(0o600)
            disk.truncate(len(self.raw))
            yield source, disk, hashlib.sha256(self.archive).hexdigest()

    def test_target_never_replaces_even_one_nonzero_byte(self):
        with self.fixture() as (source, disk, pin), image.verified(source, pin, 'fixture', self.geometry) as (_, restore):
            disk.seek(-1, 2)
            disk.write(b'Q')
            with self.assertRaisesRegex(ValueError, 'contiene datos'):
                restore(disk)
            disk.seek(0)
            self.assertEqual(disk.read(), bytes(len(self.raw) - 1) + b'Q')

    def test_changed_source_and_untrusted_mode_prevent_publication(self):
        with self.fixture() as (source, disk, pin):
            with image.verified(source, pin, 'fixture', self.geometry) as (_, restore):
                source.write_bytes(self.archive[:-1])
                with self.assertRaises(ValueError):
                    restore(disk)
            disk.seek(0)
            self.assertEqual(disk.read(), bytes(len(self.raw)))
            source.chmod(0o644)
            with self.assertRaisesRegex(ValueError, 'privado'), image.verified(source, pin, 'fixture'):
                self.fail('accepted public image')

    def test_failed_readback_keeps_both_gpt_headers_absent(self):
        with self.fixture() as (source, disk, pin), image.verified(source, pin, 'fixture', self.geometry) as (_, restore):
            # The first sync is after the bulk pass and before disk readback.
            def alter(_):
                disk.seek(image.BLOCK + 1)
                disk.write(b'x')

            with patch.object(image.os, 'fsync', side_effect=alter), self.assertRaisesRegex(ValueError, 'control'):
                restore(disk)
            disk.seek(0)
            self.assertEqual(disk.read(image.BLOCK), image.ZERO)
            disk.seek(-512, 2)
            self.assertEqual(disk.read(), bytes(512))

    def test_verified_restore_reads_back_both_partition_tables(self):
        with self.fixture() as (source, disk, pin), image.verified(source, pin, 'fixture', self.geometry) as (_, restore):
            restore(disk)
            disk.seek(0)
            self.assertEqual(disk.read(), self.raw)


if __name__ == '__main__':
    unittest.main()
