"""A10. Exercise copy, data transition barriers and maintenance on private trees."""
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / 'runtime'))
import l400_maintenance as maintenance
import l400_upgrade as upgrade
import l400_upgrade_catalog as commands
import test_upgrade_catalog as fixtures


def provision(root, level, image):
    for directory in ('opt/l400/bin', 'opt/l400/rpg/bin', 'lib/l400', 'var/lib/l400', 'l400', 'etc/l400'):
        (root / directory).mkdir(mode=0o755, parents=True, exist_ok=True)

    def put(name, data, mode=0o644):
        p = root / name
        p.parent.mkdir(parents=True, exist_ok=True)
        p.write_bytes(data)
        p.chmod(mode)

    put(upgrade.PROFILE, b'artifact_profile=degraded\n')
    put('opt/l400/base-version', b'0.2.0\n')
    put('opt/l400/live-demo-toolchain.json', b'{"c":1,"cl":2,"cobol":3,"library_directory":4}', 0o600)
    put('opt/l400/rpg-toolchain.candidate.json', json.dumps({'rpg': {'level': level}}).encode())
    put('etc/l400/toolchain.json', upgrade.toolchain(root), 0o600)
    put('etc/l400/installed', b'installed-pg19\n')
    binary = image + bytes([level])
    for name in maintenance.Maintenance(root).allowed:
        put(name[1:], binary, 0o755)
    for name in (*upgrade.TOOLS, 'opt/l400/bin/l400-bootstrap', 'opt/l400/rpg/bin/rpg400c', 'lib/l400/libl400.a'):
        if level != 103 or name not in upgrade.ADDITIONS:
            put(name, binary, 0o755)
    (root / 'opt/l400/bin/STATUS').symlink_to('/opt/l400/bin/l400cmd')
    maintenance.Maintenance(root).initialize(upgrade.BASE)


class SpareTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        with tempfile.TemporaryDirectory() as temp:
            sample = Path(temp) / 'entry'
            subprocess.run(['cc', '-x', 'c', '-static', '-nostdlib', '-s', '-fno-stack-protector',
                            '-Wl,-e,entry', '-o', sample, '-'],
                           input=b'int entry(void) { return 0; }', check=True, timeout=30)
            cls.image = sample.read_bytes()

    def setUp(self):
        self.addCleanup(os.umask, os.umask(0o077))
        entries = fixtures.CommandTransitionTests()
        self.addCleanup(entries.doCleanups)
        entries.setUp()
        work = entries.destination.parent
        self.spare = work / 'spare'
        self.medium = work / 'medium'
        self.template = work / 'template'
        self.template.mkdir()
        provision(self.spare, 103, self.image)
        provision(self.medium, 115, self.image)
        entries.destination.rename(self.spare / 'l400/QSYS')
        entries.template.rename(self.template / 'QSYS')
        self.metadata = dict(profile='degraded', postgres_id='54321', disk_guid='spare-id')
        self.pin = '0' * 64
        self.query = lambda db, sql: '0' if 'count' in sql else self.pg
        self.pg = '7'

    def migrate(self):
        with maintenance.opened(self.spare) as session:
            upgrade.install(session, self.medium, self.spare / 'l400', self.metadata, self.pin, self.template)

    def start(self):
        return upgrade.start(self.spare, self.metadata['postgres_id'], self.query)

    def test_migration_keeps_the_trust_store_and_requires_postgres_confirmation(self):
        fingerprint = 'a' * 64
        with maintenance.opened(self.spare) as session:
            session.signer(fingerprint, False)
        self.assertIsNone(self.start())
        self.migrate()
        self.assertEqual(upgrade.current(self.spare)['phase'], 'PENDING')
        self.assertEqual(upgrade.manifest(self.spare), upgrade.manifest(self.medium))
        with maintenance.opened(self.spare) as session:
            session.verify()
            self.assertEqual(session.state['trust'], {fingerprint: 'allow'})
        trial = self.start()
        with self.assertRaises(ValueError):
            upgrade.finish(self.spare, trial, self.query)
        self.pg = '8'
        upgrade.finish(self.spare, trial, self.query)
        self.assertEqual(upgrade.current(self.spare)['phase'], 'CONFIRMED')
        self.assertIsNone(self.start())
        self.pg = '7'
        with self.assertRaises(ValueError):
            self.start()

    def test_interrupted_first_boot_never_retries_on_changed_data(self):
        self.migrate()
        self.start()
        self.pg = '8'
        with self.assertRaises(ValueError):
            self.start()

    def test_unfinished_install_never_publishes_installed_marker(self):
        with patch.object(commands.Transition, 'apply', side_effect=InterruptedError), self.assertRaises(InterruptedError):
            self.migrate()
        self.assertEqual((self.spare / 'etc/l400/installed').read_text(), 'upgrade-incomplete\n')
        with self.assertRaises(ValueError):
            self.start()

    def test_existing_service_header_is_never_replaced(self):
        target = self.spare / 'usr/include/l400_service_v1.h'
        target.write_bytes(b'local')
        with self.assertRaisesRegex(ValueError, 'cabecera'):
            self.migrate()
        self.assertEqual(target.read_bytes(), b'local')
        self.assertEqual((self.spare / 'etc/l400/installed').read_text(), 'installed-pg19\n')
        target.unlink()
        target.symlink_to('missing')
        with self.assertRaises(ValueError):
            self.migrate()
        self.assertTrue(target.is_symlink())

    def test_modified_payload_or_wrong_cluster_never_opens(self):
        self.migrate()
        with self.assertRaises(ValueError):
            upgrade.start(self.spare, 'wrong', self.query)
        (self.spare / 'lib/l400/libl400.a').write_bytes(b'bad')
        with self.assertRaises(ValueError):
            self.start()
        self.assertEqual(upgrade.current(self.spare)['phase'], 'PENDING')

    def test_profile_or_pending_patch_rejected_before_activation(self):
        path = self.medium / upgrade.PROFILE
        path.write_text('artifact_profile=full\n')
        with self.assertRaises(ValueError):
            self.migrate()
        path.write_text('artifact_profile=degraded\n')
        with maintenance.opened(self.spare) as session:
            session.state['scheduled'] = dict(id='MAINT')
            with self.assertRaises(ValueError):
                upgrade.source_check(session, self.medium)
        self.assertIsNone(upgrade.current(self.spare))
        self.assertEqual((self.spare / 'etc/l400/installed').read_text(), 'installed-pg19\n')

    def test_corrupt_receipt_never_reopens(self):
        self.migrate()
        (self.spare / upgrade.HISTORY).write_bytes(b'{"state":{}}')
        with self.assertRaises(ValueError):
            self.start()
