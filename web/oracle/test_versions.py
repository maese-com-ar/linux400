"""Offline installation and rollback tests with synthetic static files and no credentials."""
from hashlib import sha256
import io
import json
import os
from pathlib import Path
import stat
import sys
import tarfile
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from oracle import publish

SHA = 'a' * 40
OLD = 'releases/' + 'b' * 40 + '-1-1'
GA = 'v1.0.0-ga'
BETA = 'v1.1.0-beta.1'
ALFA = 'v1.2.0-alfa.1'


def manifest(tags):
    return {'default': tags[0], 'versions': [
        {'tag': tag, 'path': f'/versions/{tag}/', 'sha256': sha256(tag.encode()).hexdigest()}
        for tag in tags]}


def bundle(tags, skip='', extra=None):
    files = publish.FIXED | {'commands/wrkactjob/index.html'} | {
        f'commands/c{n}/index.html' for n in range(198)}
    stream = io.BytesIO()
    with tarfile.open(fileobj=stream, mode='w', format=tarfile.USTAR_FORMAT) as tar:
        def add(name, payload, kind=tarfile.REGTYPE):
            item = tarfile.TarInfo(name)
            item.type = kind
            item.size = len(payload)
            tar.addfile(item, io.BytesIO(payload))

        if extra:
            add(extra[0], b'x', extra[1])
        add('versions.json', json.dumps(manifest(tags)).encode())
        for prefix in [''] + [f'versions/{tag}/' for tag in tags]:
            for member in sorted(files):
                name = prefix + member
                if name == skip:
                    continue
                body = b'<!doctype html><link rel="canonical">Linus Torvalds'
                add(name, body + (b'<!-- verification -->' if name == 'index.html' else b''))
    return stream.getvalue()


class ReviewedInstallation(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name)
        (self.root / OLD).mkdir(parents=True)
        (self.root / OLD / 'index.html').write_text('legacy')
        (self.root / 'current').symlink_to(OLD)
        (self.root / '.last').write_text('[42, 1]')
        config = self.root / 'test.json'
        config.write_text(json.dumps({'msvalidate.01': 'test_id_01'}))
        replacement = patch.multiple(publish, ROOT=self.root, CONFIG=config)
        replacement.start()
        self.addCleanup(replacement.stop)

    def install(self, archive, expected=OLD, check=lambda path: None):
        digest = sha256(archive).hexdigest()
        publish.install_reviewed(io.BytesIO(archive), SHA, digest, expected, check)
        self.assertEqual((self.root / '.last').read_text(), '[42, 1]')
        self.assertEqual(os.readlink(self.root / 'previous'), expected)
        self.assertEqual(os.readlink(self.root / 'current'), f'releases/reviewed-{SHA}-{digest}')

    def test_install_verify_rollback_and_retain(self):
        tar = bundle([GA, BETA, ALFA])
        self.install(tar)
        current = os.readlink(self.root / 'current')
        self.assertIn('msvalidate.01', (self.root / current / 'index.html').read_text())
        self.assertNotIn('msvalidate.01', (self.root / current / f'versions/{GA}/index.html').read_text())
        with self.assertRaisesRegex(ValueError, 'Current release changed'):
            self.install(tar)
        with self.assertRaisesRegex(ValueError, 'already installed'):
            self.install(tar, current)
        publish.activate(OLD, lambda path: self.assertEqual(path, self.root / OLD))
        self.assertEqual(os.readlink(self.root / 'previous'), current)
        with self.assertRaisesRegex(ValueError, 'Missing or superseded'):
            self.install(bundle([BETA, ALFA]))
        self.install(bundle(['v1.0.1-ga', GA, BETA, 'v1.2.0-alfa.2']))

    def test_failed_check_restores_current_and_preserves_previous(self):
        self.install(bundle([GA]))
        current = os.readlink(self.root / 'current')

        def failed(path):
            self.assertEqual(self.root / os.readlink(self.root / 'current'), path)
            raise RuntimeError('simulated failed check')

        with self.assertRaisesRegex(RuntimeError, 'simulated'):
            self.install(bundle([GA, ALFA]), current, failed)
        self.assertEqual(os.readlink(self.root / 'current'), current)
        self.assertEqual(os.readlink(self.root / 'previous'), OLD)
        self.assertEqual(len(list((self.root / 'releases').iterdir())), 2)

    def test_digest_size_and_paths(self):
        with self.assertRaisesRegex(ValueError, 'digest mismatch'):
            publish.install_reviewed(io.BytesIO(b'changed'), SHA, '0' * 64, OLD)
        with patch.object(publish, 'COMBINED_LIMIT', 10), self.assertRaisesRegex(ValueError, 'Archive size'):
            self.install(b'x' * 11)
        for extra in [('versions/../index.html', tarfile.REGTYPE), ('private.py', tarfile.REGTYPE),
                      (f'versions/{GA}/index.html', tarfile.SYMTYPE)]:
            with self.subTest(member=extra), self.assertRaisesRegex(ValueError, 'Invalid edition|Unexpected archive'):
                self.install(bundle([GA], extra=extra))
        with self.assertRaisesRegex(ValueError, 'Incomplete website'):
            self.install(bundle([GA], skip=f'versions/{GA}/commands/c0/index.html'))
        self.assertEqual(os.readlink(self.root / 'current'), OLD)

    def test_channel_policy(self):
        for tags in ([ALFA, GA], [BETA, BETA], [GA, GA], ['v1.2.0'], ['v1.2.0-alpha.1'],
                     ['v01.2.0-ga'], ['v1.2.0-alfa.0'], ['v1.9.0-ga', 'v1.10.0-ga']):
            with self.subTest(tags=tags), self.assertRaises(ValueError):
                publish.validate_versions(manifest(tags))
        for key, value in [('path', '/other/'), ('sha256', 'invalid')]:
            data = manifest([GA])
            data['versions'][0][key] = value
            with self.assertRaises(ValueError):
                publish.validate_versions(data)
        retained = publish.validate_versions(manifest([GA, ALFA]))
        with self.assertRaises(ValueError):
            publish.validate_retention({**retained, GA: '0' * 64}, retained)
        with self.assertRaises(ValueError):
            publish.validate_retention(retained, {'v1.2.0-alfa.2': '0' * 64})

    def test_operator_mode_rejects_sockets_and_other_accounts(self):
        args = ['publish.py', '--install-reviewed', SHA, '0' * 64, OLD]
        for mode, account in [(stat.S_IFSOCK, 'waimanu-web'), (stat.S_IFREG, 'ci-maese')]:
            with patch.object(sys, 'argv', args), patch.object(os, 'fstat', return_value=SimpleNamespace(st_mode=mode)), \
                    patch.object(publish.pwd, 'getpwuid', return_value=SimpleNamespace(pw_name=account)), \
                    self.assertRaisesRegex(ValueError, 'Local operator required'):
                publish.main()


if __name__ == '__main__':
    unittest.main()
