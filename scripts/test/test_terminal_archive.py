"""Offline verification of Docker Engine and OCI metadata with synthetic layers."""
import gzip
import hashlib
import io
import json
from pathlib import Path
import sys
import tarfile
from tempfile import TemporaryDirectory
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / 'build'))
import verify_terminal_archive as archive


def encoded(data):
    return json.dumps(data, sort_keys=True).encode('ascii')


def sha(data):
    return hashlib.sha256(data).hexdigest()


class TerminalArchive(unittest.TestCase):
    def setUp(self):
        self.tmp = TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.path = Path(self.tmp.name) / 'terminal.docker.tar.gz'
        self.export('0.3.0-alpha.1')

    def export(self, version):
        self.version, self.git = version, 'b' * 40
        self.files = {}
        self.layers = [self.add('layer.v1.tar', data) for data in [b'x' * 320000, b'y' * 512]]
        config = self.add('config.v1+json', encoded({
            'os': 'linux', 'architecture': 'amd64',
            'rootfs': {'type': 'layers', 'diff_ids': [d['digest'] for d in self.layers]},
            'config': {'Entrypoint': archive.ENTRY, 'ExposedPorts': {'22/tcp': {}},
                       'Healthcheck': {'Test': ['CMD-SHELL', 'test']},
                       'Labels': {'org.opencontainers.image.revision': self.git,
                                  'org.opencontainers.image.version': self.version}}}))
        self.image = config['digest']
        kind = archive.OCI + 'manifest.v1+json'
        manifest = self.add('manifest.v1+json', encoded(
            dict(schemaVersion=2, mediaType=kind, config=config, layers=self.layers)))
        names, references, tags = [], [], {}
        for tag in ['preview', self.version]:
            name = f'{archive.REPOSITORY}:{tag}'
            names.append(name)
            tags[tag] = self.layers[-1]['digest'][7:]
            references.append(dict(manifest, annotations={'org.opencontainers.image.ref.name': tag,
                                                          'io.containerd.image.name': 'docker.io/' + name}))
        self.files['repositories'] = encoded({archive.REPOSITORY: tags})
        self.files['index.json'] = encoded(dict(schemaVersion=2, mediaType=archive.OCI + 'index.v1+json',
                                                manifests=references))
        self.files['oci-layout'] = encoded(dict(imageLayoutVersion='1.0.0'))
        self.files['manifest.json'] = encoded([
            dict(Config=archive.blob(self.image), RepoTags=names,
                 Layers=[archive.blob(d['digest']) for d in self.layers],
                 LayerSources={d['digest']: d for d in self.layers})])

    def add(self, kind, data):
        identity = 'sha256:' + sha(data)
        self.files[archive.blob(identity)] = data
        return dict(mediaType=archive.OCI + kind, digest=identity, size=len(data))

    def write(self, *, duplicate=False, trailing=b''):
        data = io.BytesIO()
        with tarfile.open(fileobj=data, mode='w') as tar:
            for key, raw in self.files.items():
                member = tarfile.TarInfo(key)
                member.size = len(raw)
                tar.addfile(member, io.BytesIO(raw))
                if duplicate and key == 'manifest.json':
                    tar.addfile(member, io.BytesIO(raw))
        output = gzip.compress(data.getvalue() + trailing)
        self.path.write_bytes(output)
        return sha(output)

    def verify(self, digest=None, *, image=None, revision=None, version=None):
        return archive.verify(self.path, digest or self.write(), image or self.image,
                              revision or self.git, version or self.version)

    def test_exact_export_without_import(self):
        self.add('legacy', encoded({'id': 'a' * 64, 'container_config': {}}))
        result = self.verify()
        self.assertEqual(result['tags'], ['acastiglia/linux400:0.3.0-alpha.1', 'acastiglia/linux400:preview'])
        self.assertEqual(result['layers'], [d['digest'] for d in self.layers])

    def test_archive_accepts_the_distribution_label_only(self):
        for version in ('0.3.0-alfa.3', '0.3.0-beta.1', '0.3.0'):
            with self.subTest(version=version):
                self.export(version)
                self.assertEqual(self.verify()['version'], version)
        for version in ('v0.3.0-alfa.3', '0.3.0-alfa.0', '0.3.0-beta.01', '0.3.0-ga'):
            with self.subTest(version=version), self.assertRaisesRegex(ValueError, 'distribution label'):
                self.export(version)
                self.verify()

    def test_external_identity(self):
        digest = self.write()
        for key, value in [('image', 'sha256:' + 'a' * 64), ('revision', 'f' * 40), ('version', '0.3.0-rc.1')]:
            with self.subTest(key), self.assertRaises(ValueError):
                self.verify(digest, **{key: value})
        with self.assertRaisesRegex(ValueError, 'Archive SHA-256'):
            self.verify('0' * 64)

    def test_altered_layer_even_after_rehashing_outer_archive(self):
        self.files[archive.blob(self.layers[0]['digest'])] = b'z' * 320000
        with self.assertRaisesRegex(ValueError, 'Blob contents'):
            self.verify()

    def test_disagreement_between_manifests(self):
        for path, modify in [
            ('manifest.json', lambda data: data[0]['RepoTags'].append('acastiglia/linux400:latest')),
            ('manifest.json', lambda data: data[0]['Layers'].reverse()),
            ('repositories', lambda data: data[archive.REPOSITORY].pop('preview')),
            ('index.json', lambda data: data['manifests'][1].update(size=15)),
            ('index.json', lambda data: data['manifests'][0]['annotations'].update(
                {'io.containerd.image.name': 'docker.io/example/other:preview'})),
        ]:
            with self.subTest(path):
                original = self.files[path]
                new = json.loads(original)
                modify(new)
                self.files[path] = encoded(new)
                with self.assertRaises(ValueError):
                    self.verify()
                self.files[path] = original

    def test_ambiguous_or_extra_input(self):
        with self.assertRaisesRegex(ValueError, 'duplicate'):
            self.verify(self.write(duplicate=True))
        with self.assertRaisesRegex(ValueError, 'Unexpected data'):
            self.verify(self.write(trailing=b'another archive'))
        self.files['oci-layout'] = b'{"imageLayoutVersion":"1.0.0","imageLayoutVersion":"1.0.0"}'
        with self.assertRaisesRegex(ValueError, 'Duplicate JSON'):
            self.verify()
        self.files['../../sensitive'] = b'file'
        with self.assertRaisesRegex(ValueError, 'archive path'):
            self.verify()

    def test_no_links(self):
        digest = self.write()
        link = self.path.with_suffix('.link')
        link.symlink_to(self.path)
        self.path = link
        with self.assertRaises(OSError):
            self.verify(digest)


if __name__ == '__main__':
    unittest.main()
