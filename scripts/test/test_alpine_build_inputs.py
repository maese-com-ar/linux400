"""Offline release/repository coherence; no download or rootfs acceptance."""
import os
from pathlib import Path
import subprocess
import tempfile
import tarfile
import unittest

SCRIPT = Path(__file__).resolve().parents[1] / 'build/build_alpine_base.sh'


class AlpineInputsTests(unittest.TestCase):
    def inputs(self, **overrides):
        environment = dict(os.environ)
        for key in ('ALPINE_RELEASE', 'ALPINE_VERSION', 'ARCH'):
            environment.pop(key, None)
        environment.update(overrides)
        return subprocess.run(['bash', '-c', 'source "$1"; printf "%s\\n" "$ALPINE_RELEASE" "$ALPINE_VERSION" "$MINIROOT_URL"', 'inputs', str(SCRIPT)],
                              env=environment, capture_output=True, text=True, timeout=10)

    def test_verified_release_is_default_not_minor_zero(self):
        result = self.inputs()
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(result.stdout.splitlines(), ['3.24.2', '3.24',
            'https://dl-cdn.alpinelinux.org/alpine/v3.24/releases/x86_64/alpine-minirootfs-3.24.2-x86_64.tar.gz'])

    def test_explicit_release_drives_its_repository_branch(self):
        result = self.inputs(ALPINE_RELEASE='3.23.0', ARCH='aarch64')
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(result.stdout.splitlines(), ['3.23.0', '3.23',
            'https://dl-cdn.alpinelinux.org/alpine/v3.23/releases/aarch64/alpine-minirootfs-3.23.0-aarch64.tar.gz'])

    def test_invalid_or_mixed_releases_fail_before_network(self):
        for values in ({'ALPINE_RELEASE': 'latest'}, {'ALPINE_RELEASE': '3.24.2', 'ALPINE_VERSION': '3.23'}):
            with self.subTest(values=values):
                result = self.inputs(**values)
                self.assertEqual(result.returncode, 2)
                self.assertIn('ALPINE_VERSION must match', result.stderr)
                self.assertEqual(result.stdout, '')

    def download(self, root, mode):
        tools = root / 'tools'
        tools.mkdir(exist_ok=True)
        curl = tools / 'curl'
        curl.write_text('''#!/usr/bin/env python3
import os,sys,shutil
from pathlib import Path
Path(os.environ['REQUEST_LOG']).write_text(' '.join(sys.argv[1:]))
output=Path(sys.argv[sys.argv.index('-o')+1])
if os.environ['MODE']=='valid':
 shutil.copyfile(os.environ['ARCHIVE'],output)
else:
 output.write_text('<html>Forbidden</html>')
sys.exit(22 if os.environ['MODE']=='http-error' else 0)
''')
        curl.chmod(0o700)
        env = dict(os.environ, PATH=str(tools)+':'+os.environ['PATH'],
                   OUTPUT_DIR=str(root/'output'), REQUEST_LOG=str(root/'request'),
                   ARCHIVE=str(root/'fixture.tar.gz'), MODE=mode)
        for key in ('ALPINE_RELEASE', 'ALPINE_VERSION'):
            env.pop(key, None)
        return subprocess.run(['bash', '-c', 'source "$1"; download_minrootfs', 'download', str(SCRIPT)],
                              env=env, capture_output=True, text=True, timeout=10)

    def fixture(self, root):
        payload=root/'alpine-release'
        payload.write_text('3.24.2\n')
        with tarfile.open(root/'fixture.tar.gz','w:gz') as archive:
            archive.add(payload,arcname='etc/alpine-release')

    def test_valid_download_is_published_and_reused_without_network(self):
        with tempfile.TemporaryDirectory() as temporary:
            root=Path(temporary);self.fixture(root)
            first=self.download(root,'valid')
            self.assertEqual(first.returncode,0,first.stderr)
            request=(root/'request').read_text()
            self.assertIn('--fail',request)
            self.assertIn('--proto =https',request)
            self.assertEqual(list((root/'output').iterdir()),[root/'output/alpine-minirootfs-3.24.2-x86_64.tar.gz'])
            (root/'request').unlink()
            self.assertEqual(self.download(root,'http-error').returncode,0)
            self.assertFalse((root/'request').exists())

    def test_http_or_invalid_payload_never_poisons_download_cache(self):
        for mode in ('http-error','invalid'):
            with self.subTest(mode=mode), tempfile.TemporaryDirectory() as temporary:
                root=Path(temporary);self.fixture(root)
                result=self.download(root,mode)
                self.assertNotEqual(result.returncode,0)
                self.assertEqual(list((root/'output').iterdir()),[])
                self.assertTrue((root/'request').exists())

    def test_invalid_existing_cache_is_preserved_and_not_refetched(self):
        with tempfile.TemporaryDirectory() as temporary:
            root=Path(temporary);(root/'output').mkdir()
            cached=root/'output/alpine-minirootfs-3.24.2-x86_64.tar.gz'
            cached.write_bytes(b'previous interrupted download')
            result=self.download(root,'valid')
            self.assertNotEqual(result.returncode,0)
            self.assertIn('cached Alpine minirootfs is invalid',result.stderr)
            self.assertEqual(cached.read_bytes(),b'previous interrupted download')
            self.assertFalse((root/'request').exists())


if __name__ == '__main__':
    unittest.main()
