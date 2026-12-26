"""Signed PTF lifecycle on isolated regular files using the real staging producer."""
from contextlib import contextmanager
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch
import uuid

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / 'runtime'))
import l400_maintenance as manager
import l400_ptf_payload as payload
import l400_ptf_signature as signature

FIRST, SECOND = 'os400-tui', 'l400-session'


def invoke(*args, data=b''):
    return subprocess.check_output(args, timeout=45, input=data)


def ticket():
    return str(uuid.uuid4())


class SignedPackageFixture(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        if not hasattr(cls, 'validator'):
            from test_workspace import build, artifact
            cls.validator = artifact(build('-p', 'l400-ptf-create'), 'l400-ptf-create')
        sandbox = tempfile.TemporaryDirectory()
        cls.addClassCleanup(sandbox.cleanup)
        cls.work = Path(sandbox.name)
        cls.private = cls.work / 'private'
        cls.public = cls.work / 'public'
        invoke(signature.OPENSSL, 'genpkey', '-algorithm', 'ED25519', '-out', cls.private)
        invoke(signature.OPENSSL, 'pkey', '-in', cls.private, '-pubout', '-out', cls.public)
        _, cls.fingerprint = signature.load_key(cls.public, False)
        cls.binaries = []
        for number in range(3):
            path = cls.work / str(number)
            invoke('cc', '-x', 'c', '-static', '-nostdlib', '-s', '-fno-stack-protector', '-Wl,-e,entry',
                   '-o', path, '-', data=f'int entry(void) {{return {number};}}'.encode())
            cls.binaries.append(path.read_bytes())

    def package(self, origin='0.2.0', target='0.2.1', name='PTF001', revision=1,
                names=(FIRST, SECOND), directory='/opt/l400/bin', mode='755', data=None):
        with tempfile.TemporaryDirectory(dir=self.work) as tmp:
            root = Path(tmp)
            archive = root / 'package.tar.gz'
            files = []
            for tool in names:
                item = root / tool
                item.write_bytes(self.binaries[revision] if data is None else data)
                files.append(f'{item}:{directory}/{tool}:{mode}')
            invoke(self.validator, '--id', name, '--name', 'Synthetic release', '--origin-version', origin,
                   '--target-version', target, '--files', *files, '--output', archive)
            message = root / 'msg'
            message.write_bytes(signature.DOMAIN + archive.read_bytes())
            signed = invoke(signature.OPENSSL, 'pkeyutl', '-sign', '-rawin', '-inkey', self.private, '-in', message)
            return {'package.tar.gz': archive.read_bytes(), 'public.pem': self.public.read_bytes(), 'signature': signed}


class InstalledFixture(SignedPackageFixture):
    def setUp(self):
        tree = tempfile.TemporaryDirectory(dir=self.work)
        self.addCleanup(tree.cleanup)
        self.root = Path(tree.name)
        self.bin = self.root / 'opt/l400/bin'
        self.bin.mkdir(parents=True)
        for directory in [self.root / 'var/lib/l400', self.root / 'opt/l400/hooks']:
            directory.mkdir(parents=True)
        for directory in ('opt', 'opt/l400', 'opt/l400/bin', 'var', 'var/lib', 'var/lib/l400'):
            (self.root / directory).chmod(0o755)
        label = self.bin.parent / 'profile'
        label.write_text('artifact_profile=degraded\n')
        label.chmod(0o644)
        for path in payload.TOOLS:
            item = self.root / path[1:]
            item.write_bytes(self.binaries[0])
            item.chmod(0o755)
        manager.Maintenance(self.root).initialize('0.2.0')
        self.statefile = self.root / manager.DIRECTORY / 'inventory.json'
        self.inputs = self.package()

    @contextmanager
    def open(self):
        with manager.opened(self.root, self.validator) as state:
            yield state

    def stage(self):
        with self.open() as state:
            state.signer(self.fingerprint, False)
            state.load(self.inputs)

    def startup(self, expected, revision):
        boot = ticket()
        with self.open() as state:
            state.boot(boot)
        with self.open() as state:
            state.confirm(boot)
        with self.open() as state:
            self.assertEqual(state.report()['version'], expected)
            public = state.confirmed_level(boot)
            self.assertTrue(public.startswith(f'L400PTF1 {boot} 0.2.0 {expected}\n'.encode()))
            self.assertNotIn(self.fingerprint.encode(), public)
            self.assertEqual(len(public.splitlines()), len(state.state['active']) + 1)
            self.assertIsNone(state.state['transition'])
            for filename in (FIRST, SECOND):
                self.assertEqual((self.bin / filename).read_bytes(), self.binaries[revision])


class PtfLifecycle(InstalledFixture):
    def test_wrong_key_bad_signature_and_modified_archive_never_load(self):
        with self.open() as state:
            with self.assertRaisesRegex(ValueError, 'unknown or revoked'):
                state.load(self.inputs)
            state.signer(self.fingerprint, False)
            for key, change in [('signature', bytes(64)), ('package.tar.gz', b'modified'), ('public.pem', b'?')]:
                snapshot = self.statefile.read_bytes()
                with self.assertRaises(ValueError):
                    state.load({**self.inputs, key: change})
                self.assertEqual(self.statefile.read_bytes(), snapshot)
                self.assertEqual(list(state.store.iterdir()), [])
            state.verify()

    def test_unapproved_destination_payload_mode_and_version_rejected(self):
        with self.open() as state:
            state.signer(self.fingerprint, False)
            before = self.statefile.read_bytes()
            for parameters in [dict(directory='/etc'), dict(names=('l400-loader',)), dict(mode='644'),
                               dict(data=b'#!/bin/sh\nexit 0'), dict(target='0.3.0'), dict(target='0.2.0'),
                               dict(target='0.2.02'), dict(origin='0.1.0', target='0.1.1'), dict(revision=0)]:
                with self.subTest(parameters=parameters), self.assertRaises(ValueError):
                    state.load(self.package(**parameters))
                self.assertEqual(self.statefile.read_bytes(), before)

    def test_deferred_apply_immediate_remove_and_version_chain(self):
        self.stage()
        with self.open() as state:
            state.change('APYPTF', 'PTF001', deferred=True)
            self.assertEqual(state.current, '0.2.0')
            state.verify()
        self.startup('0.2.1', 1)
        with self.open() as state:
            with self.assertRaises(ValueError):
                state.load(self.package('0.2.1', '0.2.2', revision=2))
            state.load(self.package('0.2.1', '0.2.2', 'PTF002', 2))
            state.change('APYPTF', 'PTF002')
            self.assertEqual(state.current, '0.2.1')
            with self.assertRaises(ValueError):
                state.confirmed_level(ticket())
        self.startup('0.2.2', 2)
        with self.open() as state:
            with self.assertRaises(ValueError):
                state.change('RMVPTF', 'PTF001')
            state.change('RMVPTF', 'PTF002')
        self.startup('0.2.1', 1)
        with self.open() as state:
            state.change('RMVPTF', 'PTF001', deferred=True)
        self.startup('0.2.0', 0)
        with self.open() as state:
            self.assertEqual(list(state.store.iterdir()), [])
            self.assertEqual(state.report()['audit'][-1]['event'], 'COMMIT-RMVPTF')

    def test_revocation_cancels_deferred_apply_and_cannot_be_undone(self):
        self.stage()
        with self.open() as state:
            state.change('APYPTF', 'PTF001', deferred=True)
            state.signer(self.fingerprint, True)
            self.assertIsNone(state.state['loaded'])
            self.assertIsNone(state.state['scheduled'])
            with self.assertRaises(ValueError):
                state.signer(self.fingerprint, False)
            with self.assertRaises(ValueError):
                state.load(self.inputs)
        self.startup('0.2.0', 0)

    def test_interrupt_before_during_and_after_publishing_each_file(self):
        self.stage()
        for cut in range(3):
            with self.subTest(replaced=cut), self.open() as state:
                replace = state.replace
                count = 0

                def interrupt(*args):
                    nonlocal count
                    if cut == 0:
                        raise InterruptedError()
                    replace(*args)
                    count += 1
                    if count == cut:
                        raise InterruptedError()

                with patch.object(state, 'replace', side_effect=interrupt), self.assertRaises(InterruptedError):
                    state.change('APYPTF', 'PTF001')
            self.startup('0.2.0', 0)

    def test_failed_trial_rolls_back_on_the_following_ipl(self):
        self.stage()
        attempt = ticket()
        with self.open() as state:
            state.change('APYPTF', 'PTF001')
            state.boot(attempt)
            with self.assertRaises(ValueError):
                state.confirm(ticket())
        with self.open() as state, self.assertRaises(ValueError):
            state.boot(attempt)
        self.startup('0.2.0', 0)

    def test_rollback_interruption_restores_committed_patch(self):
        self.stage()
        with self.open() as state:
            state.change('APYPTF', 'PTF001')
        self.startup('0.2.1', 1)
        with self.open() as state:
            replace = state.replace

            def interrupt(*args):
                replace(*args)
                raise InterruptedError()

            with patch.object(state, 'replace', side_effect=interrupt), self.assertRaises(InterruptedError):
                state.change('RMVPTF', 'PTF001')
        self.startup('0.2.1', 1)

    def test_cancel_and_unknown_on_disk_content(self):
        self.stage()
        with self.open() as state:
            state.change('APYPTF', 'PTF001', deferred=True)
            state.cancel()
            state.change('APYPTF', 'PTF001')
            state.cancel()
            state.change('APYPTF', 'PTF001')
            (self.bin / FIRST).write_bytes(b'not a known version')
            with self.assertRaises(ValueError):
                state.cancel()
            self.assertEqual((self.bin / FIRST).read_bytes(), b'not a known version')
        with self.open() as state, self.assertRaises(ValueError):
            state.boot(ticket())

    def test_conflict_changed_mode_hardlink_and_symlink_block_apply(self):
        self.stage()
        tool = self.bin / FIRST
        outside = self.root / 'protected'
        outside.write_bytes(self.binaries[0])
        outside.chmod(0o755)
        with self.open() as state:
            for kind in ('hardlink', 'symlink', 'mode', 'drift'):
                tool.unlink()
                if kind == 'hardlink':
                    os.link(outside, tool)
                elif kind == 'symlink':
                    tool.symlink_to(outside)
                else:
                    tool.write_bytes(self.binaries[int(kind == 'drift')])
                    tool.chmod(0o775 if kind == 'mode' else 0o755)
                with self.subTest(kind=kind), self.assertRaises((ValueError, OSError)):
                    state.change('APYPTF', 'PTF001')
                self.assertEqual(outside.read_bytes(), self.binaries[0])

    def test_tampered_payload_and_inventory_no_space_and_exclusive_open(self):
        self.stage()
        with self.open() as state:
            with self.assertRaises(BlockingIOError), self.open():
                self.fail('overlapping maintenance lock')
            with patch.object(shutil, 'disk_usage', return_value=type('Volume', (), {'free': 0})), \
                    self.assertRaisesRegex(ValueError, 'espacio'):
                state.change('APYPTF', 'PTF001')
            store = state.store / state.state['loaded']['package']['signature']
            store.write_bytes(bytes(64))
            with self.assertRaisesRegex(ValueError, 'dañada'):
                state.change('APYPTF', 'PTF001')
            state.verify()
        self.statefile.write_bytes(self.statefile.read_bytes().replace(b'0.2.0', b'0.2.3'))
        with self.assertRaises(ValueError), self.open():
            self.fail('modified state accepted')


if __name__ == '__main__':
    os.umask(0o077)
    if sys.argv[1:2] == ['--validator']:
        PtfLifecycle.validator = Path(sys.argv[2]).resolve(strict=True)
        del sys.argv[1:3]
    unittest.main()
