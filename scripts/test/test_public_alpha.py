"""Local staging tests. Never contact GitHub or Docker Hub."""
import argparse
import json
from pathlib import Path
import sys
import tempfile
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / 'build'))
import public_alpha as alpha
from test_distribution_notices import pair


COMMIT = '1' * 40
IMAGE = 'sha256:' + '2' * 64
REGISTRY = 'sha256:' + '3' * 64
VERSION = alpha.preview.versions(alpha.ROOT)[1]


class PublicAlpha(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name)
        self.args = argparse.Namespace(preview=self.root / 'preview', tools=self.root / 'tools',
                                       notices=self.root / 'notices', output=self.root / 'release',
                                       source_commit=COMMIT, docker_digest=REGISTRY, release_tag=None)
        for p in (self.args.preview, self.args.tools, self.args.notices):
            p.mkdir()
        self.assets = self.args.output / 'assets'
        self.repository = self.args.output / 'repository'
        self.candidate = dict(version=VERSION, source_commit=COMMIT, media_sha256={})
        self.report = dict(scope='Private preview', maintenance_level='0.3.0', platform='linux/amd64', tests={})
        self.components = {}
        for profile in alpha.PROFILES:
            name = alpha.iso(VERSION, profile)
            medium = self.args.preview / name
            medium.write_bytes(name.encode('ascii'))
            sha = self.candidate['media_sha256'][profile] = alpha.digest(medium)
            self.report['tests'][profile] = dict(console=True, live=dict(login=sha, postgres=sha), patch_cycle=True,
                                                 kernel_required=profile == 'full', offline_recovery=True)
            info = dict(profile=profile, runtime_version='0.3.0', version=VERSION, source_commit=COMMIT,
                        iso_sha256=sha, private_note='QA-only',
                        recovery={k: alpha.recovery_tools.PINS[k] for k in ('compiler', 'modules', 'binaries')})
            inventory = self.args.preview / f'components-{profile}.json'
            inventory.write_text(json.dumps(info))
            self.components[profile] = alpha.digest(inventory)
        self.archive = self.args.preview / f'linux400-{VERSION}-ssh-amd64.docker.tar.gz'
        self.archive.write_bytes(b'Docker archive')
        self.report['tests']['docker'] = dict(version=VERSION, source_commit=COMMIT, platform='linux/amd64',
                                               scout=dict(image_id=IMAGE, scanner='docker-scout',
                                                          age_cves=0, report_sha256='6'*64),
                                               image_id=IMAGE, archive_sha256=alpha.digest(self.archive),
                                               checks=['ssh-80x24', 'ssh-132x27', 'signoff-isolation'],
                                               tags=[f'acastiglia/linux400:{VERSION}', 'acastiglia/linux400:preview'])
        (self.args.preview / 'compose.yaml').write_bytes((alpha.ROOT / 'compose.yaml').read_bytes())
        for name in ('operator-review.html', 'README.md', 'index.html', 'verify_terminal_archive.py'):
            (self.args.preview / name).write_text('QA-only')
        (self.args.preview / 'waimanu-linux.svg').write_bytes((alpha.ROOT / 'branding/waimanu-linux.svg').read_bytes())
        self.refresh()
        alpha.build_ptf_server.build(self.args.tools / 'l400-ptf-server')
        (self.args.tools / 'l400-ptf-create').write_bytes(b'validator')
        self.notices = pair(self.args.notices, self.candidate, self.components)
        self.enterContext(patch.object(alpha.subprocess, 'run', side_effect=self.extract))

    def refresh(self):
        directory = self.args.preview
        for filename, obj in [('candidate.json', self.candidate), ('verification.json', self.report)]:
            (directory / filename).write_text(json.dumps(obj))
        (directory / 'SHA256SUMS').write_text(''.join(f'{alpha.digest(p)}  {p.name}\n'
                                                   for p in sorted(directory.iterdir()) if p.name != 'SHA256SUMS'))

    def extract(self, cmd, **options):
        self.assertIs(options['check'], True)
        if cmd[0] == 'xorriso':
            self.assertEqual(cmd[4].name, alpha.iso(VERSION, 'degraded'))
            self.assertEqual(cmd[-2], '/live/rootfs.squashfs')
            cmd[-1].write_bytes(b'squashfs')
        else:
            self.assertEqual(cmd[:2], ['unsquashfs', '-cat'])
            self.assertEqual(cmd[-1], 'opt/l400/bin/l400-ptf-create')
            self.assertEqual(cmd[-2].read_bytes(), b'squashfs')
            options['stdout'].write(b'validator')

    def reject(self):
        with self.assertRaises((ValueError, OSError)):
            alpha.prepare(self.args)
        self.assertFalse(self.args.output.exists())
        self.assertFalse(list(self.root.glob('.linux400-alpha-*')))

    def test_public_files_are_explicitly_selected_and_reproducible(self):
        for folder in (self.args.preview, self.args.tools):
            (folder / 'extra.key').write_bytes(b'QA-only')
        checksum = alpha.prepare(self.args)
        self.assertEqual({p.name for p in self.args.output.iterdir()}, {'assets', 'repository'})
        files = {p.relative_to(self.repository).as_posix() for p in self.repository.rglob('*') if p.is_file()}
        self.assertEqual(files, {'README.md', 'GUIDE.md', 'manifest.json', 'SPONSORSHIP.md', '.github/FUNDING.yml', 'LICENSE', 'NOTICE', 'waimanu-linux.svg'})
        for name in ('SPONSORSHIP.md', '.github/FUNDING.yml', 'LICENSE', 'NOTICE'):
            self.assertEqual((self.repository / name).read_bytes(), (alpha.ROOT / name).read_bytes())
        self.assertEqual(alpha.digest(self.repository / 'LICENSE'),
                         'cfc7749b96f63bd31c3c42b5c471bf756814053e847c10f3eb003417bc523d30')
        funding = (self.repository / '.github/FUNDING.yml').read_text().splitlines()
        self.assertIn('github: [andrescastiglia]', funding)
        self.assertIn('custom: ["https://patreon.maese.com.ar"]', funding)
        hashes = {p.name: alpha.digest(p) for p in self.assets.iterdir()}
        self.assertEqual(set(hashes), {'l400-ptf-create', 'l400-ptf-server', 'compose.yaml', 'GUIDE.md',
                                       'SHA256SUMS', *self.notices, *(alpha.iso(VERSION, p) for p in alpha.PROFILES)})
        self.assertEqual(hashes['SHA256SUMS'], checksum)
        self.assertTrue(self.notices.items() <= hashes.items())
        self.assertEqual((self.assets / 'SHA256SUMS').read_text(), ''.join(
            f'{hashes[n]}  {n}\n' for n in sorted(hashes) if n != 'SHA256SUMS'))
        data = json.loads((self.repository / 'manifest.json').read_text())
        self.assertEqual(data['assets_sha256'], hashes)
        self.assertEqual(data['source_commit'], COMMIT)
        self.assertEqual(data['release_tag'], 'v' + VERSION)
        self.assertEqual(data['docker']['digest'], REGISTRY)
        self.assertEqual(data['docker']['image_id'], IMAGE)
        channel = alpha.parse_tag(data['release_tag']).channel
        self.assertEqual(data['docker']['tags'], [f'{alpha.DOCKER}:{label}' for label in
                                                  (VERSION, *alpha.ALIASES[channel])])
        self.assertEqual(data['docker']['scout']['age_cves'], 0)
        self.assertEqual(data['iso_recovery']['binaries'], alpha.recovery_tools.PINS['binaries'])
        readme = (self.repository / 'README.md').read_text()
        sponsorship = (self.repository / 'SPONSORSHIP.md').read_text()
        for material in (readme, sponsorship, (alpha.ROOT / 'README.md').read_text(),
                         (alpha.ROOT / 'CONTRIBUTING.md').read_text(), (alpha.ROOT / 'wiki/Home.md').read_text()):
            self.assertEqual(material.count('[GitHub Sponsors](https://github.com/sponsors/andrescastiglia)'), 1)
            self.assertEqual(material.count('[Patreon](https://patreon.maese.com.ar)'), 1)
        self.assertIn('](SPONSORSHIP.md)', readme)
        self.assertIn('src="waimanu-linux.svg"', readme)
        self.assertEqual((self.repository / 'waimanu-linux.svg').read_bytes(),
                         (alpha.ROOT / 'branding/waimanu-linux.svg').read_bytes())
        for profile in alpha.PROFILES:
            self.assertIn('https://github.com/maese-com-ar/linux400/releases/download/'
                          f'v{VERSION}/{alpha.iso(VERSION, profile)}', readme)
        guide = (self.assets / 'GUIDE.md').read_text()
        release = 'https://github.com/maese-com-ar/linux400/releases/download/v' + VERSION
        self.assertIn(f']({release}/GUIDE.md)', readme)
        self.assertIn(f']({release}/manifest.json)', readme)
        self.assertIn(f']({release}/manifest.json)', guide)
        self.assertIn('`maese-com-ar/linux400` using `ptf-ID-origin-target-profile-arch`', guide)
        self.assertEqual((self.repository / 'GUIDE.md').read_bytes(), (self.assets / 'GUIDE.md').read_bytes())
        for material in (readme, guide, sponsorship):
            self.assertIn('Waimanu Linux® distribution', material.splitlines()[0])
            self.assertNotRegex(material, r'Waimanu Linux(?!® distribution)')
            self.assertEqual(material.rstrip().splitlines()[-1],
                             'Linux® is the registered trademark of Linus Torvalds in the U.S. and other countries.')
        for material in (readme, guide):
            self.assertTrue(material.startswith(f'# Waimanu Linux® distribution {VERSION}'))
        self.assertIn('github-fetch', guide)
        self.assertIn('acastiglia/linux400@' + REGISTRY, guide)
        self.assertIn('-p 2222 alice@127.0.0.1', guide)
        for path in self.args.output.rglob('*'):
            if path.is_file():
                self.assertFalse(path.is_symlink())
                for forbidden in (b'Private preview', b'QA-only', str(self.root).encode()):
                    self.assertNotIn(forbidden, path.read_bytes())
        self.args.output = self.root / 'second'
        self.assertEqual(alpha.prepare(self.args), checksum)
        for name in files:
            self.assertEqual((self.repository / name).read_bytes(), (self.args.output / 'repository' / name).read_bytes())

    def test_preview_cannot_replace_the_documentation_logo_even_with_new_checksums(self):
        (self.args.preview / 'waimanu-linux.svg').write_text('<svg/>')
        self.refresh()
        self.reject()

    def test_wrong_revision_registry_digest_or_platform(self):
        for data in [dict(release_tag='v1.2.3-beta.1'), dict(source_commit='4' * 40), dict(docker_digest='preview'),
                     dict(docker_digest=IMAGE), dict(docker_digest=REGISTRY + '\n')]:
            with self.subTest(data=data), patch.dict(vars(self.args), data):
                self.reject()
        for data in [dict(source_commit='4' * 40), dict(tags=['wrong']), dict(platform='linux/arm64'),
                     dict(checks=[]), dict(scout=dict(image_id=IMAGE,age_cves=1)), dict(archive_sha256='0' * 64)]:
            with self.subTest(data=data), patch.dict(self.report['tests']['docker'], data):
                self.refresh()
                self.reject()

    def test_missing_evidence_and_wrong_profile(self):
        with patch.dict(self.report['tests']['full'], {'offline_recovery': False}):
            self.refresh()
            self.reject()
        item = self.args.preview / 'components-full.json'
        item.write_text(json.dumps(dict(json.loads(item.read_text()), profile='degraded')))
        self.refresh()
        self.reject()

    def test_corrupt_media_tools_and_notice_archives_are_rejected(self):
        files = [self.archive, *(self.args.preview / alpha.iso(VERSION, p) for p in alpha.PROFILES)]
        files += list(self.args.tools.iterdir()) + list(self.args.notices.iterdir())
        for path in files:
            with self.subTest(file=path.name):
                original = path.read_bytes()
                path.write_bytes(original + b'changed')
                self.reject()
                path.write_bytes(original)

    def test_forged_compose_duplicate_checksums_and_unexpected_notice(self):
        path = self.args.preview / 'SHA256SUMS'
        path.write_text(path.read_text() * 2)
        self.reject()
        self.refresh()
        extra = self.args.notices / 'extra.zip'
        extra.write_bytes(b'QA-only')
        self.reject()
        extra.unlink()
        (self.args.preview / 'compose.yaml').write_text('services: {}')
        self.refresh()
        self.reject()

    def test_links_and_oversized_assets_leave_no_public_output(self):
        with patch.object(alpha, 'MAX_ASSET', 1):
            self.reject()
        for path in (self.args.tools / 'l400-ptf-create', self.args.preview / alpha.iso(VERSION, 'full'),
                     self.args.notices / next(iter(self.notices))):
            with self.subTest(file=path.name):
                moved = path.rename(self.root / path.name)
                path.symlink_to(moved)
                self.reject()
                path.unlink()
                moved.rename(path)

    def test_never_replaces_an_existing_or_racing_destination(self):
        self.args.output.mkdir()
        with self.assertRaises(ValueError):
            alpha.prepare(self.args)
        self.args.output.rmdir()
        original = alpha.preview.publish

        def race(folder, destination):
            destination.mkdir()
            (destination / 'keep').write_text('mine')
            original(folder, destination)

        with patch.object(alpha.preview, 'publish', side_effect=race), self.assertRaises(FileExistsError):
            alpha.prepare(self.args)
        self.assertEqual((self.args.output / 'keep').read_text(), 'mine')
        self.assertFalse(list(self.root.glob('.linux400-alpha-*')))


if __name__ == '__main__':
    unittest.main()
