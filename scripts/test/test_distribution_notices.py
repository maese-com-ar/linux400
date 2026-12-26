"""Exercise the source and notice boundary with small offline archives."""
import hashlib
import io
from pathlib import Path
import sys
import tarfile
import tempfile
import unittest
from unittest.mock import patch
import zipfile

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / 'build'))
import distribution_notices as package


def pair(directory, candidate, components_sha256):
    """Return valid, synthetic ZIPs and their independent digests for packaging tests."""
    directory = Path(directory)
    directory.mkdir(exist_ok=True)
    identity = package.identity(candidate, components_sha256)
    prefix = f'linux400-{candidate["version"]}'
    docs = {name: (package.ROOT / name).read_bytes() for name in package.LOCAL}
    package.notice(docs, b'Example external copyright')
    with tempfile.TemporaryDirectory() as tmp:
        source = Path(tmp) / 'source'
        source.write_bytes(b'Test source')
        pin = package.digest(source)
        entries = {folder + '/example.tar.gz': (source, pin)
                   for folder in ('crates', 'recipes', 'rust', 'boot', 'distfiles', 'go')}
        docs['inputs.json'] = package.encoded({'sources_sha256': dict.fromkeys(entries, pin)})
        package.write_zip(directory / (prefix + '-sources.zip'), identity, entries)
        package.write_zip(directory / (prefix + '-notices.zip'), identity, docs)
    return package.verify(directory, candidate, components_sha256)


def archive(path, entries):
    with tarfile.open(path, 'w:gz') as tar:
        for name, content in entries.items():
            info = tarfile.TarInfo(name)
            info.size = len(content)
            tar.addfile(info, io.BytesIO(content))


class Notices(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.candidate = dict(version='0.3.0-alpha.1', source_commit='1' * 40,
                              media_sha256={'full': '2' * 64, 'degraded': '3' * 64})
        self.components = {'full': 'a' * 64, 'degraded': 'b' * 64}

    def test_both_zips_reproduce_and_bind_both_profiles(self):
        out = self.root / 'first'
        first = pair(out, self.candidate, self.components)
        self.assertEqual(first, pair(self.root / 'second', self.candidate, self.components))
        self.assertEqual(len(first), 2)
        with self.assertRaisesRegex(ValueError, 'identity'):
            package.verify(out, dict(self.candidate, source_commit='2' * 40), self.components)
        with self.assertRaisesRegex(ValueError, 'identity'):
            package.verify(out, self.candidate, dict(self.components, degraded='1' * 64))
        with self.assertRaises(FileExistsError):
            pair(out, self.candidate, self.components)

    def test_private_files_are_not_archived(self):
        (self.root / 'private.rs').write_bytes(b'Confidential')
        paths = pair(self.root, self.candidate, self.components)
        for name in paths:
            with zipfile.ZipFile(self.root / name) as file:
                for entry in file.namelist():
                    self.assertNotIn('private', entry)
                    self.assertNotIn(b'Confidential', file.read(entry))

    def test_noncanonical_layout_and_changed_bytes(self):
        for name in pair(self.root, self.candidate, self.components):
            path = self.root / name
            original = path.read_bytes()
            for data in (b'other' + original, original + b'other', original[:-2] + b'\x01\x00X',
                         original[:39] + bytes([original[39] ^ 1]) + original[40:]):
                with self.subTest(name=name):
                    path.write_bytes(data)
                    with self.assertRaises((ValueError, zipfile.BadZipFile)):
                        package.verify(self.root, self.candidate, self.components)
            path.write_bytes(original)

    def test_offline_only_by_default_and_no_cache_overwrite(self):
        path = self.root / 'example'
        url = 'https://example.invalid/source'
        pin = package.sha(b'original')
        with patch('urllib.request.build_opener') as opener:
            with self.assertRaises(ValueError):
                package.obtain(self.root, path.name, url, pin, False)
            path.write_bytes(b'wrong')
            with self.assertRaisesRegex(ValueError, 'Changed source'):
                package.obtain(self.root, path.name, url, pin, True)
            self.assertEqual(path.read_bytes(), b'wrong')
            path.unlink()
            path.symlink_to(self.root / 'missing')
            with self.assertRaises(ValueError):
                package.obtain(self.root, path.name, url, pin, True)
            opener.assert_not_called()

    def test_invalid_download_is_never_promoted(self):
        with patch('urllib.request.build_opener') as opener:
            response = opener.return_value.open.return_value.__enter__.return_value
            response.status = 200
            response.read.side_effect = [b'wrong', b'']
            with self.assertRaisesRegex(ValueError, 'Changed source'):
                package.obtain(self.root, 'asset', 'https://example.invalid/source', package.sha(b'good'), True)
        self.assertFalse(list(self.root.iterdir()))

    def test_source_changes_between_check_and_copy_are_rejected(self):
        path = self.root / 'file'
        path.write_bytes(b'substituted')
        with self.assertRaisesRegex(ValueError, 'Source changed'):
            package.write_zip(self.root / 'copy.zip', b'{}', {'boot/asset': (path, package.sha(b'pinned'))})

    def test_inline_checksums_verify_patches_without_executing_recipe(self):
        local = b'local patch'
        pin = hashlib.sha512(local).hexdigest()
        source_pin = 'a' * 128
        prefix = 'aports-123-main-a/main/a/'
        recipe = f'echo danger > {self.root}/executed\nsha512sums="{pin}  patch\n{source_pin}  source.tgz"\n'
        archive(self.root / 'a', {prefix + 'APKBUILD': recipe.encode(), prefix + 'patch': local})
        self.assertEqual(package.recipe_inputs(self.root / 'a', 'main/a', '123'), {'source.tgz': source_pin})
        self.assertFalse((self.root / 'executed').exists())
        archive(self.root / 'b', {prefix + 'APKBUILD': recipe.encode(), prefix + 'patch': b'changed'})
        with self.assertRaisesRegex(ValueError, 'Changed patch'):
            package.recipe_inputs(self.root / 'b', 'main/a', '123')

    def test_malformed_or_relative_distfiles_fail_closed(self):
        for name in ('../private.rs', 'wrong/leaf', '.hidden', 'bad name', 'url?x'):
            with self.subTest(name=name):
                text = 'sha512sums="\n' + '9' * 128 + '  ' + name + '\n"\n'
                archive(self.root / 'a', {'aports-rev-main-a/main/a/APKBUILD': text.encode()})
                with self.assertRaises(ValueError):
                    package.recipe_inputs(self.root / 'a', 'main/a', 'rev')

    def test_only_license_documents_from_a_crate_are_indexed(self):
        path = self.root / 'x.crate'
        docs = {}
        archive(path, {'x/LICENSE': b'license', 'x/sub/NOTICE.md': b'notice', 'x/example.rs': b'source'})
        found = package.crate_notices(path, 'x', docs)
        self.assertEqual(set(found), {'LICENSE', 'sub/NOTICE.md'})
        self.assertEqual(set(docs.values()), {b'license', b'notice'})
        archive(path, {'x/../LICENSE': b'wrong'})
        with self.assertRaises(ValueError):
            package.crate_notices(path, 'x', {})

    def test_only_verified_local_declarations_enter_the_notices(self):
        lock = self.root / 'Cargo.lock'
        manifest = self.root / 'example/Cargo.toml'
        manifest.parent.mkdir()
        fields = 'name = "sample"\nversion = "0.1.0"\n'
        lock.write_text('[[package]]\n' + fields)
        row = dict(name='sample', version='0.1.0', source='example/Cargo.toml', license=package.LICENSE)
        cargo = dict(lock_sha256=package.digest(lock), packages=[row])
        sources = {}
        with patch.object(package, 'ROOT', self.root):
            for license_field in ('', 'license = "MIT"\n', f'license = "{package.LICENSE}"\n'):
                manifest.write_text('[package]\n' + fields + license_field + '# private data\n')
                row['sha256'] = package.digest(manifest)
                args = (cargo, self.root, self.root, {}, False, {}, sources)
                if license_field != f'license = "{package.LICENSE}"\n':
                    with self.assertRaisesRegex(ValueError, 'license'):
                        package.cargo_inputs(*args)
                else:
                    output = package.cargo_inputs(*args)
                    self.assertFalse(sources)
                    self.assertNotIn(b'private data', package.encoded(output))
                    self.assertNotIn(b'Cargo.toml', package.encoded(output))

    def test_nested_upstream_license_files_travel_with_the_notice_archive(self):
        source = self.root / 'dep.tar.gz'
        archive(source, {'dep/doc/COPYING': b'license', 'dep/README': b'notes'})
        docs = {}
        result = package.source_notices(source, docs)
        self.assertEqual(set(result), {'dep/doc/COPYING'})
        self.assertEqual(docs[result['dep/doc/COPYING']], b'license')


if __name__ == '__main__':
    unittest.main()
