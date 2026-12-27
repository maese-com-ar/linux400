"""Distribution identity is separate from runtime identifiers and published releases."""
import hashlib
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / 'build'))
import stage_distribution_brand as brand


class DistributionBrand(unittest.TestCase):
    def test_stage_follows_release_label_and_preserves_base_and_logo(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            (root / 'etc').mkdir()
            (root / 'etc/alpine-release').write_text('3.25.1\n')
            host = root / 'outside-file'
            host.write_text('unchanged')
            (root / 'etc/os-release').symlink_to(host)
            brand.stage(root)
            content = (root / 'etc/os-release').read_bytes()
            self.assertEqual((root / 'usr/lib/os-release').read_bytes(), content)
            self.assertFalse((root / 'etc/os-release').is_symlink())
            self.assertEqual(host.read_text(), 'unchanged')
            _, version = brand.versions(brand.SOURCE)
            for value in ('NAME="Waimanu Linux"', 'ID=waimanu', 'ID_LIKE=alpine',
                          f'VERSION_ID="{version}"', 'LOGO=waimanu-linux',
                          'HOME_URL="https://github.com/maese-com-ar/linux400"'):
                self.assertIn(value.encode(), content.splitlines())
            self.assertEqual((root / 'etc/alpine-release').read_text(), '3.25.1\n')
            logo = root / 'usr/share/pixmaps/waimanu-linux.png'
            self.assertEqual(logo.read_bytes(), brand.LOGO.read_bytes())
            self.assertEqual(hashlib.sha256(logo.read_bytes()).hexdigest(),
                             '6e54ed585bd245dea2f2756b8238b7ca11306f94421b7b5eb4da03490e9ab4c6')

    def test_production_isolated_python_entrypoint(self):
        with tempfile.TemporaryDirectory() as temp:
            work = Path(temp)
            root = work / 'root'
            root.mkdir()
            # Neither the current directory nor PYTHONPATH should shadow the
            # checkout's release metadata under the builder's exact flags.
            (work / 'release_version.py').write_text('raise AssertionError("Wrong import")\n')
            script = brand.SOURCE / 'scripts/build/stage_distribution_brand.py'
            subprocess.run([sys.executable, '-IB', str(script), str(root)],
                           cwd=work, env={**os.environ, 'PYTHONPATH': str(work)},
                           capture_output=True, text=True, check=True, timeout=10)
            metadata = (root / 'etc/os-release').read_bytes()
            self.assertEqual((root / 'usr/lib/os-release').read_bytes(), metadata)
            _, version = brand.versions(brand.SOURCE)
            for value in ('NAME="Waimanu Linux"', 'ID=waimanu', 'ID_LIKE=alpine',
                          f'VERSION_ID="{version}"', 'LOGO=waimanu-linux'):
                self.assertIn(value.encode(), metadata.splitlines())
            logo = root / 'usr/share/pixmaps/waimanu-linux.png'
            self.assertEqual(logo.read_bytes(), brand.LOGO.read_bytes())
            self.assertEqual(hashlib.sha256(logo.read_bytes()).hexdigest(),
                             '6e54ed585bd245dea2f2756b8238b7ca11306f94421b7b5eb4da03490e9ab4c6')

    def test_rejects_outside_root_symlink(self):
        with tempfile.TemporaryDirectory() as temp:
            base = Path(temp)
            root = base / 'root'
            root.mkdir()
            (root / 'usr').symlink_to(base, target_is_directory=True)
            with self.assertRaises(ValueError):
                brand.stage(root)
            self.assertFalse((base / 'lib').exists())


if __name__ == '__main__':
    unittest.main()
