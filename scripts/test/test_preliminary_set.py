#!/usr/bin/env python3
"""Pure recipe validation in a private synthetic Git tree; tools are never run."""
import copy
import hashlib
import importlib.util
import json
from pathlib import Path
import subprocess
import tempfile
import unittest

SPEC = importlib.util.spec_from_file_location('preliminary_set', Path(__file__).parents[1] / 'build/preliminary_set.py')
MODULE = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(MODULE)


class Recipes(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory(prefix='preliminary-recipe-')
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        self.repo = self.root / 'repo'
        self.repo.mkdir()
        self.files = {}
        for lang in ['c', 'rpg', 'cobol']:
            config = {'language': lang, 'descriptor': {'descriptor_version': 3, 'abi': 'local3'},
                      'profile': {'profile_version': 2, 'context': 'borrowed', 'imports': []},
                      'requirements': {'sql': True, 'display': None}}
            self.files[f'scripts/test/fixtures/resource_cli/{lang}.json'] = json.dumps(config)
            self.files['source.' + lang] = 'own synthetic source, never compiled'
        for name, text in self.files.items():
            path = self.repo / name
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(text)
        subprocess.run(['git', 'init', '-q', self.repo], check=True)
        subprocess.run(['git', '-C', self.repo, 'add', '.'], check=True)
        subprocess.run(['git', '-C', self.repo, '-c', 'user.name=Synthetic Fixture', '-c', 'user.email=fixture@example.invalid',
                        'commit', '-qm', 'finite fixture'], check=True)
        rev = subprocess.check_output(['git', '-C', self.repo, 'rev-parse', 'HEAD'], text=True).strip()
        tree = subprocess.check_output(['git', '-C', self.repo, 'rev-parse', 'HEAD^{tree}'], text=True).strip()
        self.lock = {'lock_version': 1, 'native_abi': 3, 'source_revision': rev, 'full_source_tree': tree,
                     'checked_inputs': {n: hashlib.sha256(t.encode()).hexdigest() for n, t in self.files.items()},
                     'languages': {n: 'source.' + n for n in ['c', 'rpg', 'cobol']}, 'abi': 'local3',
                     'context': 'borrowed', 'target': 'explicit-synthetic-target'}
        self.tools = {}
        for name in ['srv400c', 'rustc', 'cobc', 'frontend']:
            p = self.root / name
            p.write_text('tool identity fixture; must never be executed')
            self.tools[name] = p
        self.out = self.root / 'new-output'

    def test_plan_preserves_language_phases_without_execution_or_trust(self):
        report = MODULE.recipes(self.repo, self.out, self.tools, self.lock)
        self.assertFalse(self.out.exists())
        for field in ['commands_executed', 'native_review_issued', 'administratively_admitted', 'runtime_activated', 'deployment_ready']:
            self.assertIs(report[field], False)
        for item in report['steps']:
            self.assertEqual([c[2] for c in item['commands']], ['check-config', 'compile', 'inspect', 'build-image', 'inspect-image'])
            self.assertFalse(item['deployment_config'])
        self.assertEqual(len(report['tools']['frontend']['sha256']), 64)

    def test_changed_or_missing_source_rejected_before_output(self):
        for name in ['source.c', 'scripts/test/fixtures/resource_cli/rpg.json']:
            path = self.repo / name
            old = path.read_bytes()
            path.write_bytes(old + b' ')
            with self.assertRaises(ValueError):
                MODULE.recipes(self.repo, self.out, self.tools, self.lock)
            path.write_bytes(old)
        (self.repo / 'source.c').unlink()
        with self.assertRaises(ValueError):
            MODULE.recipes(self.repo, self.out, self.tools, self.lock)
        self.assertFalse(self.out.exists())

    def test_forged_tree_abi_and_path_escape_are_rejected(self):
        for mutate in [lambda c: c.update(full_source_tree='0' * 40), lambda c: c.update(native_abi=2),
                       lambda c: c['checked_inputs'].update({'../outside': 'a' * 64})]:
            bad = copy.deepcopy(self.lock)
            mutate(bad)
            with self.assertRaises(ValueError):
                MODULE.recipes(self.repo, self.out, self.tools, bad)

    def test_existing_output_missing_tool_or_symlink_input_never_mutates_data(self):
        self.out.mkdir()
        with self.assertRaises(ValueError):
            MODULE.recipes(self.repo, self.out, self.tools, self.lock)
        self.out.rmdir()
        tool = self.tools['rustc']
        tool.unlink()
        with self.assertRaises(ValueError):
            MODULE.recipes(self.repo, self.out, self.tools, self.lock)
        tool.symlink_to(self.tools['cobc'])
        with self.assertRaises(ValueError):
            MODULE.recipes(self.repo, self.out, self.tools, self.lock)
        self.assertFalse(self.out.exists())


if __name__ == '__main__':
    unittest.main()
