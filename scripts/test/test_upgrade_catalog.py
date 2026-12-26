"""Exercise spare-disk command migration with real xattrs and both schema contracts."""
import os
from pathlib import Path
import sys
import tempfile
import unittest
from unittest.mock import patch

from command_schema import command_schema

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / 'runtime'))
import l400_upgrade_catalog as catalog


class CommandSchemaTests(unittest.TestCase):
    def test_target_is_the_current_service_contract(self):
        self.assertEqual(catalog.CURRENT[0], int(command_schema()))


class CommandTransitionTests(unittest.TestCase):
    def setUp(self):
        job = tempfile.TemporaryDirectory()
        self.addCleanup(job.cleanup)
        self.destination = Path(job.name) / 'restored'
        self.template = Path(job.name) / 'new'
        for place in self.destination, self.template:
            place.mkdir(mode=0o700)
            os.setxattr(place, 'user.l400.objtype', b'*LIB')
        self.old = self.destination / 'GRTOBJAUT'
        self.added = self.destination / 'DSPAUTL'
        self.write(self.old, 103, b'a', b'*PUBLIC:*EXCLUDE')
        target = int(command_schema())
        self.write(self.template / self.old.name, target, b'b')
        self.write(self.template / self.added.name, target, b'c')
        for name, place, version in [('PREVIOUS', self.destination, 103), ('CURRENT', self.template, target)]:
            records = {p.name: catalog.read_entry(p) for p in place.iterdir()}
            digest = catalog.fingerprint(catalog.definitions(records))
            self.enterContext(patch.object(catalog, name, (version, len(records), digest)))

    @staticmethod
    def write(path, version, letter, auth=b'*PUBLIC:*USE'):
        path.touch(0o600)
        for key, value in [('objtype', b'*CMD'), ('objattr', b'CMD'), ('id', letter * 32),
                           ('owner', b'QSECOFR'), ('owner_uid', b'0'),
                           ('auth', auth), ('auth.manifest', auth + b' version=2')]:
            os.setxattr(path, 'user.l400.' + key, value)
        for field in catalog.DEFINITIONS:
            value = str(version) if field.endswith('schema') else f'{path.name} at {version}'
            os.setxattr(path, field, value.encode())

    def plan(self):
        return catalog.prepare(self.destination, self.template)

    def test_mixed_schemas_are_not_an_upgrade_source(self):
        self.write(self.added, 116, b'd')
        with self.assertRaisesRegex(ValueError, 'mixed'):
            self.plan()
        self.assertEqual(catalog.read_entry(self.old)[catalog.COMMAND + 'schema'], b'103')

    def test_migrates_only_command_definitions(self):
        unrelated = self.destination / 'CUSTOMER'
        unrelated.write_text('leave unchanged')
        before = catalog.read_entry(self.old)
        inode = self.old.stat().st_ino
        plan = self.plan()
        self.assertFalse(self.added.exists())
        self.assertEqual(catalog.read_entry(self.old), before)
        plan.apply()
        self.assertEqual(self.old.stat().st_ino, inode)
        expected = catalog.read_entry(self.template / self.old.name)
        for key, value in catalog.read_entry(self.old).items():
            self.assertEqual(value, expected[key] if key in catalog.DEFINITIONS else before[key])
        self.assertEqual(catalog.read_entry(self.added), catalog.read_entry(self.template / self.added.name))
        self.assertEqual(unrelated.read_text(), 'leave unchanged')
        with self.assertRaises(ValueError):
            self.plan()

    def test_occupied_name_and_hardlink_do_not_touch_old_grants(self):
        before = catalog.read_entry(self.old)
        self.added.symlink_to(self.old)
        with self.assertRaises(ValueError):
            self.plan()
        self.added.unlink()
        os.link(self.old, self.added)
        with self.assertRaises(ValueError):
            self.plan()
        self.added.unlink()
        self.assertEqual(catalog.read_entry(self.old), before)

    def test_wrong_source_and_template_fail_before_mutation(self):
        for p in self.old, self.template / self.old.name:
            with self.subTest(command=p.name):
                key = 'user.l400.cmd.params'
                saved = os.getxattr(p, key)
                os.setxattr(p, key, b'different')
                with self.assertRaises(ValueError):
                    self.plan()
                self.assertFalse(self.added.exists())
                os.setxattr(p, key, saved)

    def test_changed_authority_is_never_overwritten(self):
        plan = self.plan()
        os.setxattr(self.old, 'user.l400.auth', b'new')
        with self.assertRaises(ValueError):
            plan.apply()
        self.assertEqual(os.getxattr(self.old, 'user.l400.auth'), b'new')
        self.assertEqual(os.getxattr(self.old, 'user.l400.cmd.schema'), b'103')

    def test_power_loss_after_one_change_requires_another_spare(self):
        original = os.fsync
        def interrupt(fd):
            original(fd)
            raise InterruptedError('simulated interruption')
        with patch.object(os, 'fsync', side_effect=interrupt), self.assertRaises(InterruptedError):
            self.plan().apply()
        with self.assertRaises(ValueError):
            self.plan()
