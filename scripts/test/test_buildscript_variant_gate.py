from pathlib import Path
import sys
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / 'dev'))
from buildscript_variant_gate import decision, invoke

ROOT = Path('/workspace/project')
TARGET = ROOT / 'target'


def exact():
    deps = TARGET / 'debug/deps'
    return ['--crate-name', 'build_script_build', '--edition=2024', str(ROOT / 'libl400/build.rs'),
            '--crate-type', 'bin', '--emit=dep-info,link', '-C', 'embed-bitcode=no',
            '--cfg', 'feature="default"', '-C', 'metadata=55e894d1622a32db',
            '-C', 'extra-filename=-6ea4951798b01bbb', '--out-dir',
            str(TARGET / 'debug/build/l400-6ea4951798b01bbb'), '--extern',
            'cc=' + str(deps / 'libcc-36ba111b830d8116.rlib'), '--extern',
            'l400_rpg_frontend=' + str(deps / 'libl400_rpg_frontend-70833ab1b459092d.rlib')]


class GateTests(unittest.TestCase):
    def test_exact_default_build_script_only(self):
        self.assertEqual(decision(exact(), ROOT, TARGET), 'build-script')
        for old, new in [('build_script_build', 'l400'), ('feature="default"', 'feature="native-service-c-tests"'),
                         ('metadata=55e894d1622a32db', 'metadata=other'),
                         (str(ROOT / 'libl400/build.rs'), '/other/build.rs')]:
            self.assertEqual(decision([new if a == old else a for a in exact()], ROOT, TARGET), 'deny')
        self.assertEqual(decision(exact() + ['--cfg', 'feature="native-service-c-tests"'], ROOT, TARGET), 'deny')
        self.assertEqual(decision(exact() + ['--cfg=feature="native-service-c-tests"'], ROOT, TARGET), 'deny')
        self.assertEqual(decision(exact() + ['--extern=other=/other.rlib'], ROOT, TARGET), 'deny')
        self.assertEqual(decision(exact() + ['-C', 'debuginfo=0'], ROOT, TARGET), 'deny')

    def test_probes_and_unchanged_forwarding(self):
        self.assertEqual(decision(['-vV'], ROOT, TARGET), 'probe')
        self.assertEqual(decision(['--print=cfg', '--emit=link'], ROOT, TARGET), 'deny')
        records = []
        with patch('rpg_variant_gate.subprocess.run') as compiler:
            compiler.return_value.returncode = 0
            self.assertEqual(invoke('/rustc', exact(), ROOT, TARGET, records.append), 0)
            compiler.assert_called_once_with(['/rustc', *exact()])
            compiler.reset_mock()
            self.assertEqual(invoke('/rustc', ['--crate-name', 'l400'], ROOT, TARGET, records.append), 86)
            compiler.assert_not_called()
