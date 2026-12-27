"""Check local preview contents, source and image identity without a Docker daemon."""
import copy
import json
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / 'build'))
import private_preview as preview
import container_receipt as exercise


IMAGE = 'sha256:' + '3' * 64
ARCHIVE = '5' * 64
VERSION = '0.3.0-alpha.1'
TAG = 'acastiglia/linux400:' + VERSION


class Delivery(unittest.TestCase):
    def setUp(self):
        temp = TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.output = self.root / 'preview'
        self.output.mkdir()

    def test_index_links_only_selected_assets_and_worksheet_starts_blank(self):
        artifacts, media = [], {}
        for name in ['full.iso', 'degraded.iso', 'terminal.tar.gz']:
            source = self.root / name
            source.write_bytes(name.encode('ascii'))
            digest = preview.digest(source)
            artifacts.append((source, digest, source.stem, 'Preview'))
            if source.suffix == '.iso':
                media[source.stem] = digest
        (self.root / 'debug.log').write_text('omitted')
        candidate = dict(version=VERSION, source_commit='7' * 40, media_sha256=media)
        report = dict(tests=dict(docker=dict(checker_sha256=preview.digest(preview.CHECKER),
                                             archive_sha256=artifacts[-1][1], image_id=IMAGE)))
        preview.write_assets(self.output, candidate, report, {p: {} for p in media}, artifacts)
        links = preview.Links()
        page = (self.output / 'index.html').read_text()
        links.feed(page)
        caption = 'Linux® is the registered trademark of Linus Torvalds in the U.S. and other countries.'
        self.assertIn('<title>Waimanu Linux® distribution ' + VERSION, page)
        self.assertIn('<h1>Waimanu Linux® distribution</h1>', page)
        self.assertIn('src="waimanu-linux.svg"', page)
        self.assertIn(f'<small>{caption}</small></footer>', page)
        setup = (self.output / 'README.md').read_text()
        self.assertTrue(setup.startswith(f'# Waimanu Linux® distribution {VERSION}'))
        self.assertIn('](waimanu-linux.svg)', setup)
        self.assertEqual(setup.rstrip().splitlines()[-1], caption)
        self.assertEqual(links.files, {'full.iso', 'degraded.iso', 'terminal.tar.gz', 'compose.yaml',
                                       'verify_terminal_archive.py', 'components-full.json',
                                       'components-degraded.json', 'operator-review.html', 'SHA256SUMS',
                                       'README.md', 'candidate.json', 'verification.json', 'waimanu-linux.svg'})
        self.assertEqual({p.name for p in self.output.iterdir()}, links.files | {'index.html'})
        self.assertIn(IMAGE, setup)
        self.assertEqual((self.output / 'waimanu-linux.svg').read_bytes(),
                         (preview.ROOT / 'branding/waimanu-linux.svg').read_bytes())
        self.assertIn(candidate['source_commit'], (self.output / 'operator-review.html').read_text())
        self.assertEqual(json.loads((self.output / 'candidate.json').read_text()), candidate)
        result = subprocess.check_output(['sha256sum', '--check', 'SHA256SUMS'], cwd=self.output)
        self.assertEqual(result.count(b': OK'), len(links.files))

    def test_changing_approved_bytes_or_using_a_link_fails(self):
        original = self.root / 'original'
        original.write_text('input')
        link = self.root / 'pointer'
        link.symlink_to(original)
        with self.assertRaises(ValueError):
            preview.duplicate(self.output, link, preview.digest(original))
        with self.assertRaises(ValueError):
            preview.duplicate(self.output, original, ARCHIVE)
        self.assertFalse((self.output / 'SHA256SUMS').exists())

    def test_output_cannot_overwrite_even_an_empty_directory_or_link(self):
        staging = self.root / 'in-progress'
        staging.mkdir()
        (staging / 'keep').write_text('preview')
        with self.assertRaises(FileExistsError):
            preview.publish(staging, self.output)
        link = self.root / 'empty'
        link.symlink_to(self.output)
        with self.assertRaises(FileExistsError):
            preview.publish(staging, link)
        self.assertTrue(link.is_symlink())
        new = self.root / 'released'
        preview.publish(staging, new)
        self.assertEqual((new / 'keep').read_text(), 'preview')

    def test_links_stay_in_folder(self):
        for link in ['..', '/absolute', 'http://example.org', 'bad/path', '%2e%2e', 'a?b', '#outside']:
            with self.subTest(link=link), self.assertRaises(ValueError):
                preview.Links().feed(f'<a href="{link}">bad</a>')

    def test_incomplete_installed_and_live_evidence_fails_closed(self):
        candidate = dict(version=VERSION, source_commit='1' * 40, media_sha256={'full': ARCHIVE})
        stage = self.root / 'full'
        (stage / 'install').mkdir(parents=True)
        data = dict(source_commit='1' * 40, runtime_version='0.3.0', host_tools={})
        (stage / 'components.json').write_text(json.dumps(data))
        (stage / 'install/summary.json').write_text('{"completed_stages":[]}')
        for tools in [['util-linux'], []]:
            with (self.subTest(tools=tools),
                  patch.object(preview.media_inventory, 'review', return_value=dict(tools_to_review=tools)),
                  patch.object(preview, 'verify_receipt') as verify,
                  patch.object(preview.candidate_review, 'verify_platform'),
                  self.assertRaises(ValueError)):
                preview.medium(self.root, 'full', '0.3.0', candidate)
            if tools:
                verify.assert_not_called()
            else:
                self.assertEqual(verify.call_args.kwargs, dict(require_kernel=True, require_terminals=True,
                                 require_recovery=True, require_maintenance=True, require_console=True))

    def test_previous_media_require_independent_pins_for_one_source(self):
        one = ('older-full.iso', 'a' * 64, 'b' * 40)
        two = ('older-degraded.iso', 'c' * 64, one[2])
        self.assertEqual(preview.previous_media(None, None), dict(full=None, degraded=None))
        self.assertEqual(preview.previous_media(one, two)['degraded'], two)
        for a, b in [(None, two), (one, None), (one, one), (one, (*two[:2], 'd' * 40))]:
            with self.subTest(a=a, b=b), self.assertRaises(ValueError):
                preview.previous_media(a, b)

    def test_complete_gate_and_rollback_use_original_paths_and_external_pins(self):
        stage = self.root / 'full'
        rc = stage / 'rc-evidence' / VERSION
        install = rc / 'install-qemu'
        install.mkdir(parents=True)
        (stage / 'upgrade').mkdir()
        (install / 'summary.json').write_text('{"completed_stages":["installed"]}')
        iso = stage / f'linux400-{VERSION}-full-x86_64.iso'
        candidate = dict(version=VERSION, source_commit='1' * 40, media_sha256={'full': ARCHIVE})
        previous = ('prior.iso', '2' * 64, '3' * 40)
        info = dict(runtime_version='0.3.0', source_commit=candidate['source_commit'],
                    iso_sha256=ARCHIVE, host_tools={})
        record = dict(**info, version=VERSION, inventory=info, live={'login': {'summary_sha256': '4' * 64}})
        result = dict(before={'commands': 116}, rollback={'commands': 116},
                      after={'upgrade': 'CONFIRMED'}, application='6' * 64)
        with (patch.object(preview.candidate_review, 'receipt',
                           return_value=(record, iso, {}, dict(tools_to_review=[]))) as checked,
              patch.object(preview.candidate_review, 'verify_platform'),
              patch.object(preview.candidate_review, 'transition', return_value=result) as transition):
            def pack():
                return preview.medium(self.root, 'full', '0.3.0', candidate, rc=True, previous=previous)
            original, _, summary = pack()
            self.assertEqual(original, iso)
            self.assertTrue(summary['rc_gates'])
            self.assertEqual(summary['upgrade'], result)
            checked.assert_called_once_with(rc, 'full')
            transition.assert_called_once_with([stage / 'upgrade', *previous], 'full', info)
            result['rollback'] = {'commands': 99}
            with self.assertRaisesRegex(ValueError, 'rollback'):
                pack()
            record['source_commit'] = '9' * 40
            with self.assertRaisesRegex(ValueError, 'preview pins'):
                pack()

    def test_rc_mode_never_falls_back_to_incomplete_component_checks(self):
        (self.root / 'full/install').mkdir(parents=True)
        candidate = dict(version=VERSION, source_commit='1' * 40, media_sha256={'full': ARCHIVE})
        with self.assertRaises(ValueError):
            preview.medium(self.root, 'full', '0.3.0', candidate, rc=True)


class Exercise(unittest.TestCase):
    def test_ssh_check_requires_independent_exercises_and_matching_inputs(self):
        inputs = exercise.sources()
        built = exercise.recipe(TAG, IMAGE, inputs, None, '1' * 64)
        reloaded = exercise.recipe('acastiglia/linux400:preview', IMAGE, inputs, ARCHIVE, '2' * 64)
        checks = exercise.check_pair(built, reloaded, IMAGE, ARCHIVE, VERSION)
        self.assertIn('ssh-80x24', checks)
        self.assertIn('ssh-132x27', checks)
        for key, replacement in [('run_id', built['run_id']), ('checks', checks[1:]), ('image', TAG),
                                 ('image_id', 'sha256:' + ARCHIVE), ('archive_sha256', None),
                                 ('result', 'skipped'), ('platform', 'linux/arm64'), ('extra', 'unexpected')]:
            wrong = dict(reloaded, **{key: replacement})
            with self.subTest(key=key), self.assertRaises(ValueError):
                exercise.check_pair(built, wrong, IMAGE, ARCHIVE, VERSION)
        wrong = copy.deepcopy(built)
        wrong['inputs_sha256']['compose.yaml'] = ARCHIVE
        with self.assertRaises(ValueError):
            exercise.check_pair(wrong, reloaded, IMAGE, ARCHIVE, VERSION)

    @patch.object(exercise, 'image_id', return_value=IMAGE + ' linux/amd64')
    def test_compose_must_run_same_image_then_replace_the_container(self, lookup):
        first, other = 'a' * 64, 'b' * 64
        with TemporaryDirectory() as tmp:
            report = Path(tmp) / 'checked.json'
            proof = exercise.Exercise(TAG, report, None)
            with (patch.object(subprocess, 'check_output', return_value='sha256:' + ARCHIVE + ' ' + first),
                  self.assertRaises(ValueError)):
                proof.observe(lambda *args: first)
            for container in [first, first, other]:
                with patch.object(subprocess, 'check_output', return_value=IMAGE + ' ' + container):
                    proof.observe(lambda *args: container)
                if container == first:
                    with self.assertRaises(ValueError):
                        proof.finish()
                    self.assertFalse(report.exists())
            proof.finish()
            self.assertEqual(json.loads(report.read_text())['image_id'], IMAGE)
            self.assertEqual(lookup.call_count, 2)


if __name__ == '__main__':
    unittest.main()
