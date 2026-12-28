"""Exercise OCI conversion and publication without a daemon or a live registry."""
import base64
from contextlib import redirect_stdout
import hashlib
import io
import json
import os
from pathlib import Path
import subprocess
import sys
import tarfile
import tempfile
import unittest
from unittest.mock import patch

HERE = Path(__file__).resolve().parent
sys.path[:0] = [str(HERE), str(HERE.parent / 'ci')]
import docker_release as release
import test_terminal_archive

VERSION = '0.3.0-alfa.3'
COMMIT = 'b' * 40
USER = 'test-publisher'
TOKEN = 'not-a-real-token'


class DockerRelease(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.path = Path(self.temp.name) / 'release.tar'
        self.input = test_terminal_archive.TerminalArchive()
        self.input.setUp()
        self.addCleanup(self.input.doCleanups)
        self.remote = {}
        self.writes = []
        self.credentials = {'DOCKERHUB_USERNAME': USER, 'DOCKERHUB_TOKEN': TOKEN}
        self.enterContext(patch.dict(os.environ, self.credentials))
        self.skopeo = self.enterContext(patch.object(release.subprocess, 'run', side_effect=self.execute))

    def prepare(self, version=VERSION, name='usr/bin/terminal', content=None):
        add = self.input.add

        def wrap(kind, data):
            if kind != 'layer.v1.tar':
                return add(kind, data)
            stream = io.BytesIO()
            with tarfile.open(fileobj=stream, mode='w') as layer:
                entry = tarfile.TarInfo(name)
                payload = data if content is None else content + data[:1]
                entry.size = len(payload)
                layer.addfile(entry, io.BytesIO(payload))
            return add(kind, stream.getvalue())

        with patch.object(self.input, 'add', side_effect=wrap):
            self.input.export(version)
        self.input.write()
        return release.prepare(self.input.path, version, COMMIT, self.path)

    def execute(self, command, **options):
        self.assertEqual(command[:3], ['skopeo', '--override-arch=amd64', '--override-os=linux'])
        self.assertEqual(options['env']['PATH'].split(':')[0], '/opt/waimanu-channel')
        self.assertEqual(command[4], '--authfile')
        self.assertEqual(options['stderr'], subprocess.DEVNULL)
        self.assertEqual(options['stdin'], subprocess.DEVNULL)
        self.assertFalse(set(options['env']).intersection(self.credentials))
        auth = base64.b64encode(f'{USER}:{TOKEN}'.encode()).decode()
        for value in (USER, TOKEN, auth):
            self.assertNotIn(value, str((command, options)))
        self.assertEqual(command[5], '/proc/self/fd/' + str(options['pass_fds'][0]))
        self.assertEqual(json.loads(Path(command[5]).read_bytes()), {'auths': {'docker.io': {'auth': auth}}})
        data = b''
        if command[3] == 'list-tags':
            self.assertEqual(command[6:], ['--tls-verify=true', release.REMOTE])
            data = release.encode(dict(Repository='docker.io/acastiglia/linux400', Tags=list(self.remote)))
        else:
            name, tag = command[-1].rsplit(':', 1)
            self.assertEqual(name, 'docker://docker.io/acastiglia/linux400')
            if command[3] == 'inspect':
                self.assertEqual(command[6:-1], ['--tls-verify=true', '--raw'])
                data = self.remote[tag]
            else:
                self.assertEqual(command[3], 'copy')
                self.assertEqual(command[6:-2], ['--dest-tls-verify=true', '--preserve-digests'])
                transport, directory, version = command[-2].split(':')
                self.assertEqual(transport, 'oci')
                root = Path(directory)
                item, = release.metadata(root / 'index.json')['manifests']
                self.assertEqual(item['annotations']['org.opencontainers.image.ref.name'], version)
                self.writes.append(tag)
                self.remote[tag] = (root / release.blob(item['digest'])).read_bytes()
        return subprocess.CompletedProcess(command, 0, data)

    def test_reproducible_archive_preserves_image_identity(self):
        digest = self.prepare()
        with tarfile.open(self.path) as output:
            manifest = output.extractfile(release.blob(digest)).read()
            self.assertEqual(digest, 'sha256:' + hashlib.sha256(manifest).hexdigest())
            data = json.loads(manifest)
            self.assertEqual(data['config']['digest'], self.input.image)
            for layer in data['layers']:
                self.assertEqual(layer['mediaType'], release.OCI + 'layer.v1.tar+gzip')
            self.assertTrue(all(member.mtime == 0 for member in output))
        other = self.path.with_name('second.tar')
        self.assertEqual(release.prepare(self.input.path, VERSION, COMMIT, other), digest)
        self.assertEqual(other.read_bytes(), self.path.read_bytes())
        with self.assertRaises(FileExistsError):
            self.prepare()
        self.skopeo.assert_not_called()

    def test_cli_emits_only_the_manifest_digest(self):
        digest = self.prepare()
        other = self.path.with_name('cli.tar')
        argv = ['docker_release.py', 'prepare', str(self.input.path), VERSION, COMMIT, str(other)]
        old = os.umask(0o077)
        try:
            with patch.object(sys, 'argv', argv), redirect_stdout(io.StringIO()) as output:
                release.main()
        finally:
            os.umask(old)
        self.assertEqual(output.getvalue(), digest + '\n')
        self.assertEqual(self.path.read_bytes(), other.read_bytes())
        self.skopeo.assert_not_called()

    def test_unexpected_files_and_symlinks_rejected(self):
        digest = self.prepare()
        link = self.path.with_name('link.tar')
        link.symlink_to(self.path)
        with self.assertRaises(OSError):
            release.push(link, VERSION, COMMIT, digest, VERSION)
        with tarfile.open(self.path, mode='a') as outer:
            entry = tarfile.TarInfo('blobs/sha256/' + '1' * 64)
            entry.size = 1
            outer.addfile(entry, io.BytesIO(b'x'))
        with self.assertRaisesRegex(ValueError, 'Unexpected OCI payload'):
            release.push(self.path, VERSION, COMMIT, digest, VERSION)
        self.skopeo.assert_not_called()

    def test_reject_age_program_and_package(self):
        for name in ('usr/bin/age', 'bin/age-keygen', 'lib/apk/db/installed'):
            with self.subTest(name=name), self.assertRaisesRegex(ValueError, 'age'):
                self.prepare(name=name, content=b'P:age\n')
            self.assertFalse(self.path.exists())

    def test_numbered_tags_never_replaced_and_aliases_follow_the_channel(self):
        for version, permitted in ((VERSION, ['alfa', 'preview']), ('0.3.0-beta.1', ['beta']), ('0.3.0', ['latest'])):
            with self.subTest(version=version):
                digest = self.prepare(version)
                for tag in [version, *permitted]:
                    self.remote[tag] = b'previous'
                    if tag == version:
                        with self.assertRaisesRegex(ValueError, 'numbered'):
                            release.push(self.path, version, COMMIT, digest, tag)
                        self.assertEqual(self.remote.pop(tag), b'previous')
                    before = len(self.writes)
                    release.push(self.path, version, COMMIT, digest, tag)
                    release.push(self.path, version, COMMIT, digest, tag)
                    self.assertEqual(self.writes[before:], [tag])
                for other in {'alfa', 'preview', 'beta', 'latest', 'v' + version, 'other'} - set(permitted):
                    with self.assertRaises(ValueError):
                        release.push(self.path, version, COMMIT, digest, other)
                self.path.unlink()

    def test_push_rejects_wrong_identity_or_shifted_bytes_before_access(self):
        digest = self.prepare()
        for version, commit, expected in [(VERSION, '0' * 40, digest), ('0.3.0-alfa.4', COMMIT, digest),
                                          (VERSION, COMMIT, 'sha256:' + '0' * 64)]:
            with self.assertRaises((OSError, ValueError)):
                release.push(self.path, version, commit, expected, version)
        with tarfile.open(self.path) as outer:
            manifest = json.loads(outer.extractfile(release.blob(digest)).read())
            first = outer.getmember(release.blob(manifest['layers'][0]['digest']))
        with self.path.open('rb+') as stream:
            stream.seek(first.offset_data)
            stream.write(b'corrupt')
        with self.assertRaises(ValueError):
            release.push(self.path, VERSION, COMMIT, digest, VERSION)
        self.skopeo.assert_not_called()

    def test_deny_missing_credentials_failed_listing_and_readback_mismatch(self):
        digest = self.prepare()
        with patch.dict(os.environ, DOCKERHUB_TOKEN=''), self.assertRaises(ValueError):
            release.push(self.path, VERSION, COMMIT, digest, VERSION)
        self.skopeo.assert_not_called()
        self.skopeo.side_effect = [subprocess.CompletedProcess([], 1, b'', TOKEN.encode())]
        with self.assertRaisesRegex(ValueError, '^skopeo list-tags failed$'):
            release.push(self.path, VERSION, COMMIT, digest, VERSION)
        self.assertFalse(self.writes)
        self.skopeo.side_effect = lambda cmd, **kw: (subprocess.CompletedProcess(cmd, 0, b'wrong')
                                                     if 'inspect' in cmd else self.execute(cmd, **kw))
        with self.assertRaisesRegex(ValueError, 'differs after upload'):
            release.push(self.path, VERSION, COMMIT, digest, VERSION)


if __name__ == '__main__':
    unittest.main()
