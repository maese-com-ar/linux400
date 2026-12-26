"""Distribution identity is separate from runtime identifiers and published releases."""
import hashlib
from pathlib import Path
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
                          f'VERSION_ID="{version}"', 'LOGO=waimanu-linux'):
                self.assertIn(value.encode(), content.splitlines())
            self.assertEqual((root / 'etc/alpine-release').read_text(), '3.25.1\n')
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
