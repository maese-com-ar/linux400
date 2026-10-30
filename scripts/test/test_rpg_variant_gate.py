#!/usr/bin/env python3
"""Prevent an unbudgeted core build; these tests do not compile RPG."""
from pathlib import Path
import sys
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / 'dev'))
from rpg_variant_gate import decision, invoke

SOURCE = Path('/workspace/project/rpg_frontend/src/lib.rs')
DEPS = Path('/workspace/project/target/debug/deps')


def exact():
    return ['--crate-name', 'l400_rpg_frontend', '--edition=2024', str(SOURCE),
            '--crate-type', 'lib', '--emit=dep-info,metadata,link',
            '-C', 'embed-bitcode=no', '-C', 'debuginfo=2',
            '-C', 'metadata=9c5600e0c4e8420c', '-C', 'extra-filename=-70833ab1b459092d',
            '--out-dir', str(DEPS)]


class GateTests(unittest.TestCase):
    def test_metadata_probes_cannot_smuggle_a_compile(self):
        self.assertEqual(decision(['-vV'], SOURCE, DEPS), 'probe')
        self.assertEqual(decision(['--print=cfg'], SOURCE, DEPS), 'probe')
        self.assertEqual(decision(['--print=cfg', '--emit=link'], SOURCE, DEPS), 'deny')
        self.assertEqual(decision(['--print=cfg', '--out-dir', str(DEPS)], SOURCE, DEPS), 'deny')

    def test_only_original_graph_profile_and_paths_are_accepted(self):
        self.assertEqual(decision(exact(), SOURCE, DEPS), 'rpg')
        for old, new in [('l400_rpg_frontend', 'l400'), ('debuginfo=2', 'debuginfo=0'),
                         ('extra-filename=-70833ab1b459092d', 'extra-filename=-another'),
                         (str(DEPS), '/workspace/other'), (str(SOURCE), '/workspace/other.rs')]:
            args = [new if arg == old else arg for arg in exact()]
            self.assertEqual(decision(args, SOURCE, DEPS), 'deny', new)
        self.assertEqual(decision(exact() + ['-C', 'panic=abort'], SOURCE, DEPS), 'deny')

    def test_denied_core_never_calls_compiler_and_allowed_argv_is_unchanged(self):
        records = []
        args = exact()
        with patch('rpg_variant_gate.subprocess.run') as compiler:
            compiler.return_value.returncode = 0
            self.assertEqual(invoke('/compiler', args, SOURCE, DEPS, records.append), 0)
            compiler.assert_called_once_with(['/compiler', *args])
            compiler.reset_mock()
            denied = ['l400' if arg == 'l400_rpg_frontend' else arg for arg in args]
            self.assertEqual(invoke('/compiler', denied, SOURCE, DEPS, records.append), 86)
            compiler.assert_not_called()
        self.assertEqual([r['decision'] for r in records], ['rpg', 'deny'])


if __name__ == '__main__':
    unittest.main()
