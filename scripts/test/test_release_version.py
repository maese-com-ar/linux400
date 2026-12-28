"""Keep media labels, service versions and maintenance levels aligned."""
import os
from pathlib import Path
from tempfile import TemporaryDirectory
import subprocess
import sys
import tomllib
import unittest

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / 'scripts/build'))
sys.path.insert(0, str(ROOT / 'scripts/runtime'))
import l400_release
import release_version


class VersionTests(unittest.TestCase):
    def test_compose_defaults_to_the_distribution_release(self):
        _, release = release_version.versions(ROOT)
        images = [line.strip() for line in (ROOT / 'compose.yaml').read_text().splitlines()
                  if line.strip().startswith('image:')]
        self.assertEqual(images, ['image: ${L400_IMAGE:-acastiglia/linux400:' + release + '}'])

    def test_local_packaging_preserves_the_public_label(self):
        with TemporaryDirectory() as directory:
            manifest = Path(directory) / 'libl400/Cargo.toml'
            manifest.parent.mkdir()
            # Isolate the filename and archive path from the real x86_64 builder.
            scripts = Path(directory) / 'scripts/build'
            scripts.mkdir(parents=True)
            (scripts / 'release_version.py').write_bytes(Path(release_version.__file__).read_bytes())
            builder = scripts / 'build_distribution.sh'
            builder.write_text('#!/bin/sh\nset -eu\nprintf "%s" "$VERSION" > "$OUTPUT_DIR/$ISO_NAME.iso"\n')
            builder.chmod(0o700)
            for label in ['0.3.0-alpha.1', '0.3.0-alfa.3', '0.3.0-beta.1', '0.3.0-rc.8', '0.3.0']:
                manifest.write_text('[package]\nversion="0.3.0"\n'
                                    f'[package.metadata.linux400]\nrelease="{label}"\n')
                result = subprocess.check_output([sys.executable, '-IB', release_version.__file__,
                                                  '--source', directory], text=True)
                self.assertEqual(result, label + '\n')
                (Path(directory) / 'base-version').write_text('0.3.0\n')
                (Path(directory) / 'release-version').write_text(label + '\n')
                for name in ('base-version', 'release-version'):
                    (Path(directory) / name).chmod(0o644)
                self.assertEqual(l400_release.label(Path(directory), expected='0.3.0'), label)
                output = Path(directory) / label
                env = dict(PATH=os.environ['PATH'], L400_SRC_DIR=directory,
                           OUTPUT_DIR=str(output), RUN_RC_GATE='0')
                run = subprocess.run(['bash', ROOT / 'scripts/build/build_release_rc.sh'],
                                     env=env, capture_output=True, text=True, timeout=10)
                self.assertEqual(run.returncode, 0, run.stderr)
                evidence = output / 'rc-evidence' / label
                image = evidence / 'artifacts' / f'linux400-{label}.iso'
                self.assertEqual(image.read_text(), label)
                self.assertIn('qualification=internal-not-qualified', (evidence / 'rc-manifest.env').read_text())

    def test_public_tags_keep_the_exact_channel_and_numeric_ga_label(self):
        for label, tag in [('0.3.0-alpha.2', 'release/0.3.0-alpha.2'),
                           ('0.3.0-alfa.3', 'v0.3.0-alfa.3'), ('1.1.4-beta.13', 'v1.1.4-beta.13'),
                           ('1.1.4', 'v1.1.4')]:
            with self.subTest(label=label):
                self.assertEqual(release_version.public_tag(label), tag)
                self.assertEqual(release_version.public_tag(label, tag), tag)
        self.assertEqual(release_version.public_tag('1.1.4', 'v1.1.4-ga'), 'v1.1.4-ga')
        for label, tag in [('0.3.0-alfa.3', 'release/0.3.0-alfa.3'), ('0.3.0-beta.1', 'v0.3.0-ga'),
                           ('0.3.0-beta.1', 'v0.3.0-beta.2'), ('0.3.0-rc.1', None),
                           ('0.3.0', 'v0.3.1'), ('0.3.0', 'v0.3.0-ga.1')]:
            with self.subTest(label=label, tag=tag), self.assertRaises(ValueError):
                release_version.public_tag(label, tag)

    def test_workspace_uses_a_single_base_and_stage_does_not_replace_files(self):
        base, release = release_version.versions(ROOT)
        members = tomllib.loads((ROOT / 'Cargo.toml').read_text())['workspace']['members']
        for member in members:
            data = tomllib.loads((ROOT / member / 'Cargo.toml').read_text())
            self.assertEqual(data['package']['version'], base, member)
        with TemporaryDirectory() as directory:
            command = [sys.executable, '-IB', release_version.__file__, '--stage', directory]
            # install_userspace sets this before invoking the version helper.
            subprocess.run(command, check=True, umask=0o022)
            for filename, expected in [('base-version', base), ('release-version', release)]:
                self.assertEqual((Path(directory) / filename).read_text(), expected + '\n')
            self.assertEqual(l400_release.label(Path(directory), expected=base), release)
            self.assertNotEqual(subprocess.run(command, capture_output=True).returncode, 0)
            (Path(directory) / 'base-version').chmod(0o664)
            with self.assertRaises(ValueError):
                l400_release.label(Path(directory), expected=base)

    def test_reject_malformed_versions_or_a_different_release_series(self):
        with TemporaryDirectory() as directory:
            path = Path(directory) / 'libl400/Cargo.toml'
            path.parent.mkdir()
            for base, release in [('0.2.0', '0.3.0-alpha.1'), ('02.3.0', '02.3.0'),
                                  ('0.1000000.0', '0.1000000.0'), ('0.3.0', '0.3.0-rc.' + 64 * '9'),
                                  ('0.3.1', '0.3.1-alfa.0'), ('0.3.1', '0.3.1-beta.01'),
                                  ('0.3.1', '0.3.1-ga'), ('0.3.1', 'v0.3.1-alfa.1'),
                                  ('0.3.1', '0.3.1-rc.0'), ('0.3.1', '0.3.1-alpha.1/extra')]:
                path.write_text(f'[package]\nversion="{base}"\n[package.metadata.linux400]\nrelease="{release}"\n')
                with self.assertRaises(ValueError):
                    release_version.versions(Path(directory).resolve())
