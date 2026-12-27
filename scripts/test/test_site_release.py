"""Exercise the offline release CLI with synthetic complete library layouts."""
from hashlib import sha256
import json
from pathlib import Path
import subprocess
import sys
import tarfile
import tempfile
import unittest
from unittest.mock import patch

HERE = Path(__file__).resolve().parents[1] / 'ci'
sys.path.insert(0, str(HERE))
import site_release
from oracle import publish

build = site_release.versions.build
GA = 'v1.0.0-ga'
BETA = 'v1.1.0-beta.1'
ALFA = 'v1.2.0-alfa.1'


def fixture(path, tag):
    members = publish.FIXED | {'commands/wrkactjob/index.html'} | {
        f'commands/c{n}/index.html' for n in range(198)}
    files, search = {}, []
    with patch.object(build, 'RELEASE', site_release.parse_tag(tag).version):
        for name in sorted(members):
            if not name.endswith('.html'):
                files[name] = b'asset'
                continue
            url = '/' + name.removesuffix('index.html')
            files[name] = build.page(url, 'WL-0001', 'Guide', 'Guide', '<p>Guide</p>').encode()
            if url not in ('/', build.BROWSE, build.SEARCH, build.ERROR):
                search.append({'url': url})
    files['search.json'] = json.dumps(search).encode()
    files['library.js'] = b'fetch("/search.json");'
    build.bundle(files, path)


class SiteRelease(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        self.store = self.root / 'store'
        self.output = self.store / 'combined.tar'

    def cli(self, *args, error=None):
        result = subprocess.run([sys.executable, '-IB', HERE / 'site_release.py', '--store', self.store,
                                 *args], text=True, capture_output=True)
        if error:
            self.assertNotEqual(result.returncode, 0)
            self.assertIn(error, result.stderr)
        else:
            self.assertEqual(result.returncode, 0, result.stderr)
        return result.stdout.strip()

    def prepare(self, tag, error=None):
        single = self.root / f'{tag}.tar'
        if not single.exists():
            fixture(single, tag)
        digest = self.cli('--tag', tag, '--sha256', sha256(single.read_bytes()).hexdigest(),
                          '--single', single, '--output', self.output, error=error)
        if not error:
            self.assertEqual(digest, sha256(self.output.read_bytes()).hexdigest())
        return digest

    def commit(self, tag, digest, error=None):
        value = self.cli('--commit', tag, '--sha256', digest, error=error)
        if not error:
            self.assertEqual(value, digest)

    def state(self):
        return json.loads((self.store / 'state.json').read_bytes())

    def test_pending_commit_and_idempotent_retry(self):
        digest = self.prepare(ALFA)
        state = self.state()
        self.assertIsNone(state['committed'])
        self.assertEqual(state['pending']['tag'], ALFA)
        self.prepare(BETA, 'Different release pending')
        self.commit(ALFA, '0' * 64, 'does not match')
        self.commit(BETA, digest, 'does not match')
        self.assertEqual(self.state(), state)
        self.output.unlink()
        self.assertEqual(self.prepare(ALFA), digest)
        self.commit(ALFA, digest)
        self.commit(ALFA, digest)
        self.assertEqual(self.prepare(ALFA), digest)
        self.assertEqual(self.state(), dict(committed=state['pending'], pending=None))
        self.prepare('v1.0.0-alfa.1', 'newer preview')

    def test_channel_replacement_and_prior_ga(self):
        for tag in ('v1.0.0', BETA, ALFA, 'v1.1.0-ga'):
            self.commit(tag, self.prepare(tag))
        old = self.state()['committed']
        next_alfa = 'v1.2.0-alfa.2'
        digest = self.prepare(next_alfa)
        self.assertEqual(self.state()['committed'], old)
        with tarfile.open(self.output, 'r:') as tar:
            catalog = json.load(tar.extractfile('versions.json'))
            self.assertEqual(list(publish.validate_versions(catalog)), ['v1.1.0-ga', GA, BETA, next_alfa])
            self.assertFalse(any(ALFA in name for name in tar.getnames()))
        self.commit(next_alfa, digest)
        self.assertEqual(self.state()['committed']['manifest'], catalog)

    def test_missing_or_changed_archive_and_lost_state(self):
        digest = self.prepare(GA)
        single = self.store / 'sites' / f'{GA}.tar'
        saved = single.read_bytes()
        single.write_bytes(b'changed')
        self.commit(GA, digest, 'Stored edition changed')
        single.write_bytes(saved)
        self.commit(GA, digest)
        single.unlink()
        self.prepare(BETA, 'Missing regular file')
        single.write_bytes(saved)
        (self.store / 'state.json').unlink()
        self.prepare(BETA, 'Release state missing')

    def test_reject_untrusted_input_and_protect_existing_files(self):
        source = self.root / 'unverified.tar'
        source.write_bytes(b'changed')
        self.cli('--tag', GA, '--single', source, '--output', self.output,
                 '--sha256', '0' * 64, error='Single-site SHA-256 mismatch')
        self.output.write_bytes(b'preserve')
        self.prepare(GA, 'Unrecognized output file')
        self.assertEqual(self.output.read_bytes(), b'preserve')
        self.assertFalse((self.store / 'state.json').exists())


if __name__ == '__main__':
    unittest.main()
