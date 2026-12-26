"""Keep media labels, service versions and maintenance levels aligned."""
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
    def test_branch_packaging_preserves_the_public_label(self):
        workflow = (ROOT / '.github/workflows/branch-packaging.yml').read_text()
        self.assertIn('VERSION=$(python3 -IB scripts/build/release_version.py)', workflow)
        self.assertIn('name=linux400-${{ steps.version.outputs.value }}.iso', workflow)
        self.assertIn('VERSION: ${{ steps.version.outputs.value }}', workflow)
        with TemporaryDirectory() as directory:
            manifest = Path(directory) / 'libl400/Cargo.toml'
            manifest.parent.mkdir()
            for label in ['0.3.0-alpha.1', '0.3.0-rc.8', '0.3.0']:
                manifest.write_text('[package]\nversion="0.3.0"\n'
                                    f'[package.metadata.linux400]\nrelease="{label}"\n')
                result = subprocess.check_output([sys.executable, '-IB', release_version.__file__,
                                                  '--source', directory], text=True)
                self.assertEqual(result, label + '\n')

    def test_workspace_uses_a_single_base_and_stage_does_not_replace_files(self):
        base, release = release_version.versions(ROOT)
        members = tomllib.loads((ROOT / 'Cargo.toml').read_text())['workspace']['members']
        for member in members:
            data = tomllib.loads((ROOT / member / 'Cargo.toml').read_text())
            self.assertEqual(data['package']['version'], base, member)
        with TemporaryDirectory() as directory:
            command = [sys.executable, '-IB', release_version.__file__, '--stage', directory]
            subprocess.run(command, check=True)
            for filename, expected in [('base-version', base), ('release-version', release)]:
                self.assertEqual((Path(directory) / filename).read_text(), expected + '\n')
            self.assertEqual(l400_release.label(Path(directory), expected=base), release)
            self.assertNotEqual(subprocess.run(command, capture_output=True).returncode, 0)

    def test_reject_malformed_versions_or_a_different_release_series(self):
        with TemporaryDirectory() as directory:
            path = Path(directory) / 'libl400/Cargo.toml'
            path.parent.mkdir()
            for base, release in [('0.2.0', '0.3.0-alpha.1'), ('02.3.0', '02.3.0'),
                                  ('0.1000000.0', '0.1000000.0'), ('0.3.0', '0.3.0-rc.' + 64 * '9'),
                                  ('0.3.1', '0.3.1-rc.0'), ('0.3.1', '0.3.1-alpha.1/extra')]:
                path.write_text(f'[package]\nversion="{base}"\n[package.metadata.linux400]\nrelease="{release}"\n')
                with self.assertRaises(ValueError):
                    release_version.versions(Path(directory).resolve())
