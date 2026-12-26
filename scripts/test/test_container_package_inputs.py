"""Offline barriers only. These tests do not claim Docker or ISO acceptance."""
import json
import hashlib
import os
from pathlib import Path
import subprocess
import sys
import tarfile
import tempfile
import unittest

SCRIPT = Path(__file__).resolve().parents[1] / 'build/build_container.sh'


class ContainerInputsTests(unittest.TestCase):
    def pack(self, root, archive):
        return subprocess.run([sys.executable, '-IB', SCRIPT.with_name('terminal_rootfs.py'), root, archive],
                              capture_output=True, text=True, timeout=10)

    def test_terminal_tree_preserves_helper_and_root_ownership(self):
        with tempfile.TemporaryDirectory() as temporary:
            directory = Path(temporary)
            root = self.fixture(directory)
            helper = root / 'bin/bbsuid'
            helper.parent.mkdir()
            helper.write_bytes(b'staged test executable')
            helper.chmod(0o4111)
            archive = directory / 'rootfs.tar'
            result = self.pack(root, archive)
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertEqual(helper.stat().st_mode & 0o7777, 0o4111)
            with tarfile.open(archive) as stream:
                self.assertTrue(all(m.uid == m.gid == 0 for m in stream))
                member, = [m for m in stream if Path(m.name) == Path('bin/bbsuid')]
                self.assertEqual(member.mode, 0o4111)
                self.assertEqual(stream.extractfile(member).read(), b'staged test executable')
            self.assertNotEqual(self.pack(root, archive).returncode, 0)

    def test_terminal_packer_refuses_links_and_mounted_state(self):
        with tempfile.TemporaryDirectory() as temporary:
            directory = Path(temporary)
            root = self.fixture(directory)
            helper = root / 'bin/bbsuid'
            helper.parent.mkdir()
            outside = directory / 'outside'
            outside.write_bytes(b'must not change')
            outside.chmod(0o4111)
            helper.symlink_to(outside)
            archive = directory / 'rootfs.tar'
            self.assertNotEqual(self.pack(root, archive).returncode, 0)
            self.assertFalse(archive.exists())
            self.assertEqual(outside.stat().st_mode & 0o7777, 0o4111)
            helper.unlink()
            os.link(outside, helper)
            self.assertNotEqual(self.pack(root, archive).returncode, 0)
            helper.unlink()
            state = root / 'etc/ssh/ssh_host_ed25519_key'
            state.parent.mkdir(parents=True)
            state.write_text('synthetic key')
            self.assertNotEqual(self.pack(root, archive).returncode, 0)
            self.assertFalse(archive.exists())

    def test_terminal_archive_rejects_local_owners_and_private_state_before_docker(self):
        for case in ('owner', 'l400/DATA', 'etc/l400/access', 'etc/ssh/ssh_host_ed25519_key', 'var/lib/l400/pid'):
            with self.subTest(case=case), tempfile.TemporaryDirectory() as temporary:
                directory = Path(temporary)
                archive = directory / 'invalid.tar'
                with tarfile.open(archive, 'w') as stream:
                    member = tarfile.TarInfo(case)
                    if case == 'owner':
                        member.uid = 1000
                    stream.addfile(member)
                result = self.run_builder(directory, directory / 'missing', ROOTFS_ARCHIVE=str(archive),
                                          CONTAINER_MODE='terminal')
                self.assertIn('terminal archive', result.stderr)
                self.assertFalse((directory / 'calls').exists())

    def fixture(self, directory):
        root = directory / 'rootfs'
        base = root / 'opt/l400'
        (base / 'bin').mkdir(parents=True)
        (base / 'profile').write_text('artifact_profile=degraded\n')
        notices = root / 'usr/share/doc/linux400'
        notices.mkdir(parents=True)
        for filename in ('LICENSE-MIT', 'LICENSE-APACHE', 'NOTICE'):
            (notices / filename).write_bytes((SCRIPT.parents[2] / filename).read_bytes())
            (notices / filename).chmod(0o644)
        for name in ('l400-bootstrap', 'l400-runtime', 'l400-session', 'os400-tui', 'l400cmd'):
            binary = base / 'bin' / name
            binary.write_text('#!/bin/sh\nexit 0\n')
            binary.chmod(0o700)
        artifacts = {}
        required = ['/lib/l400/libl400.a', '/usr/include/l400_runtime.h', '/usr/include/l400_service_v1.h', '/usr/include/l400-runtime.cpy',
                    '/usr/bin/gcc', '/usr/bin/cobc']
        required.extend('/opt/l400/bin/' + name for name in ('c400c', 'cob400c', 'clc',
            'l400-pg-backup', 'l400-spool-backup', 'l400-dtaq-backup', 'l400-dtaara-backup', 'l400-message-backup'))
        for name in required:
            path = root / name.lstrip('/')
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text('Synthetic preflight fixture, NOT installed toolchain acceptance\n')
            artifacts[name] = hashlib.sha256(path.read_bytes()).hexdigest()
        (base / 'toolchain-validation.json').write_text(json.dumps({'result': 'passed', 'artifacts': artifacts}))
        return root

    def run_builder(self, directory, root, **overrides):
        tools = directory / 'tools'
        tools.mkdir()
        docker = tools / 'docker'
        docker.write_text('#!/bin/sh\necho unexpected-docker >> "$CALLS"\nexit 91\n')
        docker.chmod(0o700)
        return subprocess.run(['bash', str(SCRIPT)], capture_output=True, text=True,
                              env={**os.environ, 'PATH': str(tools) + ':' + os.environ['PATH'],
                                   'ROOTFS_DIR': str(root), 'OUTPUT_DIR': str(directory / 'output'),
                                   'CALLS': str(directory / 'calls'), **overrides}, timeout=10)

    def test_terminal_rejects_mixed_maintenance_and_public_versions(self):
        release = subprocess.check_output([sys.executable, '-IB', SCRIPT.with_name('release_version.py')], text=True).strip()
        for case in ('base', 'release'):
            with tempfile.TemporaryDirectory() as temporary:
                directory = Path(temporary)
                root = self.fixture(directory)
                (root / 'opt/l400/base-version').write_text(('9.9.9' if case == 'base' else release.split('-')[0]) + '\n')
                (root / 'opt/l400/release-version').write_text(('9.9.9' if case == 'release' else release) + '\n')
                result = self.run_builder(directory, root, CONTAINER_MODE='terminal')
                self.assertNotEqual(result.returncode, 0)
                self.assertIn('image version', result.stderr)
                self.assertFalse((directory / 'calls').exists())

    def test_stale_or_missing_notices_stop_both_input_paths_before_docker(self):
        for archive in (False, True):
            for case, name in [('missing', 'LICENSE-APACHE'), ('changed', 'NOTICE'),
                               ('unreadable', 'LICENSE-MIT'), ('linked', 'NOTICE')]:
                with self.subTest(case=case, archive=archive), tempfile.TemporaryDirectory() as temporary:
                    directory = Path(temporary)
                    root = self.fixture(directory)
                    file = root / 'usr/share/doc/linux400' / name
                    if case == 'missing':
                        file.unlink()
                    elif case == 'changed':
                        file.write_bytes(b'?' + file.read_bytes()[1:])
                    elif case == 'unreadable':
                        file.chmod(0o600)
                    elif case == 'linked':
                        file.unlink()
                        file.symlink_to(SCRIPT.parents[2] / name)
                    path = directory / 'rootfs.tar'
                    if archive:
                        with tarfile.open(path, 'w') as stream:
                            stream.add(root, arcname='.')
                    result = self.run_builder(directory, root, ROOTFS_ARCHIVE=str(path) if archive else '')
                    self.assertNotEqual(result.returncode, 0)
                    self.assertIn('distribution notice: ' + name, result.stderr)
                    self.assertFalse((directory / 'calls').exists())

    def test_terminal_refuses_an_execute_only_login_shell_before_docker(self):
        release = subprocess.check_output([sys.executable, '-IB', SCRIPT.with_name('release_version.py')], text=True).strip()
        with tempfile.TemporaryDirectory() as temporary:
            directory = Path(temporary)
            root = self.fixture(directory)
            (root / 'opt/l400/base-version').write_text(release.split('-')[0] + '\n')
            (root / 'opt/l400/release-version').write_text(release + '\n')
            session = root / 'usr/local/bin/l400-session'
            session.parent.mkdir(parents=True, exist_ok=True)
            session.write_text('#!/bin/sh\nexit 0\n')
            session.chmod(0o711)
            result = self.run_builder(directory, root, CONTAINER_MODE='terminal')
            self.assertNotEqual(result.returncode, 0)
            self.assertIn('0755 session script', result.stderr)
            self.assertFalse((directory / 'calls').exists())

    def test_existing_context_is_preserved_before_docker(self):
        with tempfile.TemporaryDirectory() as temporary:
            directory = Path(temporary)
            context = directory / 'output/container-build'
            context.mkdir(parents=True)
            (context / 'evidence').write_text('preserve')
            result = self.run_builder(directory, self.fixture(directory))
            self.assertEqual(result.returncode, 2)
            self.assertEqual((context / 'evidence').read_text(), 'preserve')
            self.assertFalse((directory / 'calls').exists())

    def test_full_or_unvalidated_rootfs_never_reaches_docker(self):
        for invalid in ('full', 'failed', 'missing-binary'):
            with self.subTest(invalid=invalid), tempfile.TemporaryDirectory() as temporary:
                directory = Path(temporary)
                root = self.fixture(directory)
                base = root / 'opt/l400'
                if invalid == 'full':
                    (base / 'profile').write_text('artifact_profile=full\n')
                elif invalid == 'failed':
                    (base / 'toolchain-validation.json').write_text('{"result":"failed"}')
                else:
                    (base / 'bin/l400-runtime').unlink()
                result = self.run_builder(directory, root)
                self.assertNotEqual(result.returncode, 0)
                self.assertFalse((directory / 'calls').exists())
                self.assertFalse((directory / 'output').exists())

    def test_invalid_archive_does_not_fall_back_to_valid_directory(self):
        with tempfile.TemporaryDirectory() as temporary:
            directory = Path(temporary)
            root = self.fixture(directory)
            archive = directory / 'invalid.tar'
            with tarfile.open(archive, 'w') as stream:
                member = tarfile.TarInfo('../escape')
                stream.addfile(member)
            result = self.run_builder(directory, root, ROOTFS_ARCHIVE=str(archive))
            self.assertNotEqual(result.returncode, 0)
            self.assertFalse((directory / 'calls').exists())
            self.assertFalse((directory / 'output').exists())

    def test_changed_attested_bytes_cannot_reuse_old_pass_marker(self):
        with tempfile.TemporaryDirectory() as temporary:
            directory = Path(temporary)
            root = self.fixture(directory)
            (root / 'lib/l400/libl400.a').write_text('changed after validation')
            result = self.run_builder(directory, root)
            self.assertNotEqual(result.returncode, 0)
            self.assertIn('stale toolchain artifact evidence', result.stderr)
            self.assertFalse((directory / 'calls').exists())

    def test_valid_numeric_owner_archive_reaches_daemon_check_without_extraction(self):
        with tempfile.TemporaryDirectory() as temporary:
            directory = Path(temporary)
            root = self.fixture(directory)
            archive = directory / 'rootfs.tar'
            with tarfile.open(archive, 'w') as stream:
                stream.add(root, arcname='.')
            result = self.run_builder(directory, directory / 'no-directory', ROOTFS_ARCHIVE=str(archive))
            self.assertEqual(result.returncode, 91)
            self.assertEqual((directory / 'calls').read_text(), 'unexpected-docker\n')
            self.assertFalse((directory / 'output').exists())

    def test_internal_gcc_hardlink_keeps_exact_hash_validation(self):
        with tempfile.TemporaryDirectory() as temporary:
            directory = Path(temporary)
            root = self.fixture(directory)
            gcc = root / 'usr/bin/gcc'
            os.link(gcc, gcc.with_name('target-gcc'))
            archive = directory / 'rootfs.tar'
            with tarfile.open(archive, 'w') as stream:
                stream.add(root, arcname='.')
            result = self.run_builder(directory, directory / 'no-directory', ROOTFS_ARCHIVE=str(archive))
            self.assertEqual(result.returncode, 91, result.stderr)
            self.assertEqual((directory / 'calls').read_text(), 'unexpected-docker\n')


if __name__ == '__main__':
    unittest.main()
