"""Failure barriers for the installed toolchain check; not Alpine acceptance."""
import argparse
import importlib.util
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest import mock

SCRIPT = Path(__file__).resolve().parents[1] / 'runtime/l400_toolchain_check.py'
SPEC = importlib.util.spec_from_file_location('l400_toolchain_check', SCRIPT)
CHECK = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(CHECK)


class DistributionToolchainTests(unittest.TestCase):
    def fixture(self, root):
        for directory in ['bin','lib','include']:(root/directory).mkdir()
        for name in ['c400c','cob400c','clc','l400-pg-backup','l400-spool-backup','l400-dtaq-backup','l400-dtaara-backup','l400-message-backup']:
            p=root/'bin'/name;p.write_text('#!/bin/sh\nexit 0\n');p.chmod(0o700)
        for name in ['lib/libl400.a','include/l400_runtime.h','include/l400_service_v1.h','include/l400-runtime.cpy']:
            (root/name).write_text('Synthetic preflight fixture, not compiled artifacts')
        return argparse.Namespace(bin_dir=root/'bin',library_dir=root/'lib',include_dir=root/'include',
                                  cc=sys.executable,cobc=sys.executable,timeout=1)

    def test_missing_cobol_compiler_fails_before_commands_and_keeps_parent_environment(self):
        with tempfile.TemporaryDirectory() as temporary:
            args=self.fixture(Path(temporary));args.cobc='/no-such-distribution-compiler'
            with mock.patch.dict(os.environ,{'L400_RUNTIME_SOCKET':'parent-value'}):
                report=CHECK.validate(args)
                self.assertEqual(os.environ['L400_RUNTIME_SOCKET'],'parent-value')
            self.assertEqual(report['result'],'failed')
            self.assertIn('compiler is unavailable',report['error'])
            self.assertEqual(report['commands'],[])

    def test_non_executable_packaged_wrapper_is_not_accepted(self):
        with tempfile.TemporaryDirectory() as temporary:
            root=Path(temporary);args=self.fixture(root);(root/'bin/cob400c').chmod(0o600)
            report=CHECK.validate(args)
            self.assertEqual(report['result'],'failed')
            self.assertIn('cob400c',report['error'])
            self.assertEqual(report['commands'],[])

    def test_missing_service_header_stops_before_invoking_a_compiler(self):
        with tempfile.TemporaryDirectory() as temporary:
            args = self.fixture(Path(temporary))
            (args.include_dir / 'l400_service_v1.h').unlink()
            report = CHECK.validate(args)
            self.assertEqual(report['result'], 'failed')
            self.assertIn('l400_service_v1.h', report['error'])
            self.assertEqual(report['commands'], [])

    def test_missing_component_backup_fails_before_any_toolchain_command(self):
        for name in ['l400-spool-backup', 'l400-dtaq-backup', 'l400-message-backup']:
            with self.subTest(binary=name), tempfile.TemporaryDirectory() as temporary:
                root=Path(temporary);args=self.fixture(root);(root/'bin'/name).unlink()
                report=CHECK.validate(args)
                self.assertEqual(report['result'],'failed')
                self.assertIn(name,report['error'])
                self.assertEqual(report['commands'],[])

    def test_missing_interpreter_is_a_reported_failure(self):
        with tempfile.TemporaryDirectory() as temporary:
            root=Path(temporary);args=self.fixture(root)
            (root/'bin/c400c').write_text('#!/no-such-interpreter\n')
            report=CHECK.validate(args)
            self.assertEqual(report['result'],'failed')
            self.assertIn('c400c',report['error'])

    def test_timeout_never_produces_a_passing_report(self):
        with tempfile.TemporaryDirectory() as temporary:
            args=self.fixture(Path(temporary))
            with mock.patch.object(CHECK.subprocess,'run',side_effect=subprocess.TimeoutExpired('fixture',1)):
                report=CHECK.validate(args)
            self.assertEqual(report['result'],'failed')
            self.assertIn('timed out',report['error'])

    def test_zero_exit_without_native_abi_marker_is_rejected(self):
        with tempfile.TemporaryDirectory() as temporary:
            args=self.fixture(Path(temporary))
            with mock.patch.object(CHECK.subprocess,'run',return_value=subprocess.CompletedProcess([],0,'','')):
                report=CHECK.validate(args)
            self.assertEqual(report['result'],'failed')
            self.assertIn('Toolchain check failed',report['error'])
            self.assertNotIn('c400c compiles and runs',str(report['checks']))

    def test_failed_recheck_replaces_stale_success_report_privately(self):
        with tempfile.TemporaryDirectory() as temporary:
            root=Path(temporary);evidence=root/'evidence.json';evidence.write_text('{"result":"passed"}')
            evidence.chmod(0o644)
            result=subprocess.run([sys.executable,str(SCRIPT),'--bin-dir',str(root/'missing'),
                '--cobc','/no-such-compiler','--evidence',str(evidence)],capture_output=True,text=True,timeout=10)
            self.assertEqual(result.returncode,1)
            self.assertEqual(json.loads(evidence.read_text())['result'],'failed')
            self.assertEqual(evidence.stat().st_mode & 0o777,0o600)
            self.assertEqual(list(root.glob('.toolchain-evidence-*')),[])


if __name__=='__main__':
    unittest.main()
