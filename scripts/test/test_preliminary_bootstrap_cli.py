#!/usr/bin/env python3
"""Only plan/readonly modes of an explicit already-built bootstrap binary.
Never invokes its mutating/default mode; all xattrs are synthetic private files.
"""
import json
import os
from pathlib import Path
import subprocess
import tempfile
import unittest


@unittest.skipUnless(os.environ.get('L400_PRELIM_BOOTSTRAP'), 'explicit existing binary required')
class ReadonlyBootstrapCLI(unittest.TestCase):
    def setUp(self):
        self.temporary = tempfile.TemporaryDirectory(prefix='preliminary-bootstrap-')
        self.addCleanup(self.temporary.cleanup)
        self.root = Path(self.temporary.name)
        self.binary = os.environ['L400_PRELIM_BOOTSTRAP']
        self.sentinel = self.root / 'must-not-be-bootstrapped'
        self.env = dict(os.environ, L400_ROOT=str(self.sentinel))

    def invoke(self, *args):
        # A future accidental mutating invocation in this harness fails locally.
        self.assertTrue('--plan-preliminary' in args or '--verify-preliminary' in args)
        return subprocess.run([self.binary, *map(str, args)], capture_output=True, text=True, env=self.env, timeout=10)

    def plan(self):
        r = self.invoke('--plan-preliminary')
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertFalse(self.sentinel.exists())
        p = json.loads(r.stdout)
        self.assertTrue(p['inspection_only'])
        self.assertFalse(p['authorizes_execution'] or p['runtime_activated'])
        return p

    def materialize(self, plan):
        for lib in plan['libraries']:
            path = self.root / lib
            path.mkdir()
            os.setxattr(path, 'user.l400.objtype', b'*LIB')
        for c in plan['commands']:
            path = self.root / 'QSYS' / c['name']
            path.write_bytes(b'synthetic command; never execute')
            attrs = {'user.l400.objtype': c['objtype'], 'user.l400.cmd.schema': str(c['schema']),
                     'user.l400.cmd.authority': c['authority'], 'user.l400.cmd.status': c['status'],
                     'user.l400.cmd.params': c['parameters']}
            for key, value in attrs.items():
                os.setxattr(path, key, value.encode())

    def test_plan_does_not_touch_default_root_and_ambiguous_modes_fail(self):
        self.plan()
        for args in [('--plan-preliminary', '--root', self.root),
                     ('--plan-preliminary', '--verify-preliminary', '--root', self.root),
                     ('--verify-preliminary',)]:
            r = self.invoke(*args)
            self.assertNotEqual(r.returncode, 0)
        self.assertFalse(self.sentinel.exists())
        self.assertEqual(list(self.root.iterdir()), [])

    def test_verify_accepts_only_exact_catalog_metadata_without_authorizing_activation(self):
        self.materialize(self.plan())
        before = (self.root / 'QSYS/CALL').read_bytes()
        r = self.invoke('--verify-preliminary', '--root', self.root)
        self.assertEqual(r.returncode, 0, r.stderr)
        report = json.loads(r.stdout)
        self.assertTrue(report['metadata_matches'])
        self.assertFalse(report['ready_to_activate'])
        self.assertEqual((self.root / 'QSYS/CALL').read_bytes(), before)
        os.removexattr(self.root / 'QSYS/CALL', 'user.l400.cmd.params')
        r = self.invoke('--verify-preliminary', '--root', self.root)
        self.assertNotEqual(r.returncode, 0)
        self.assertFalse(json.loads(r.stdout)['metadata_matches'])
        self.assertNotIn('user.l400.cmd.params', os.listxattr(self.root / 'QSYS/CALL'))
        self.assertFalse(self.sentinel.exists())


if __name__ == '__main__':
    unittest.main()
