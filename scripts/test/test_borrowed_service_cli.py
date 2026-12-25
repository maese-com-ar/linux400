#!/usr/bin/env python3
"""Actual artifact-only CLI on explicitly prepared own source; never load images.

Set L400_BORROWED_CLI_FIXTURES, L400_SRV400C, L400_IMAGE_FRONTEND and its SHA.
Existing compilers come from RUSTC/COBC. No installed runtime/credentials required.
"""
import copy
import hashlib
import json
import os
from pathlib import Path
import subprocess
import tempfile
import unittest


@unittest.skipUnless(os.environ.get('L400_BORROWED_CLI_FIXTURES'), 'explicit own CLI fixture directory required')
class BorrowedCLI(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.sources = Path(os.environ['L400_BORROWED_CLI_FIXTURES'])
        cls.binary = Path(os.environ['L400_SRV400C'])
        cls.repo = Path(__file__).resolve().parents[2]
        cls.directory = tempfile.TemporaryDirectory(prefix='borrowed-cli-')
        cls.addClassCleanup(cls.directory.cleanup)
        cls.root = Path(cls.directory.name)
        cls.reports = {}
        cls.artifacts = {}
        for lang in ['c', 'cobol', 'rpg', 'rust']:
            for kind in ['package', 'image']:
                output = cls.root / f'{lang}.{kind}'
                result = cls.invoke('compile', '--input', cls.sources / f'{lang}.source', '--config', cls.sources / f'{lang}.json', '--output', output, '--emit', kind, *cls.tools(lang))
                if result.returncode:
                    raise AssertionError(f'{lang}/{kind}: {result.stderr}')
                cls.artifacts[lang, kind] = output
                cls.reports[lang, kind] = json.loads(result.stdout)
        if os.environ.get('L400_BORROWED_CLI_EVIDENCE'):
            report = {'binary_sha256': hashlib.sha256(cls.binary.read_bytes()).hexdigest(), 'source_sha256': {lang: hashlib.sha256((cls.sources / f'{lang}.source').read_bytes()).hexdigest() for lang in ['c', 'cobol', 'rpg', 'rust']}, 'artifacts': {f'{lang}/{kind}': value for (lang, kind), value in cls.reports.items()}, 'native_artifacts_executed': False, 'installed_runtime': False}
            Path(os.environ['L400_BORROWED_CLI_EVIDENCE']).write_text(json.dumps(report, indent=2) + '\n')

    @classmethod
    def invoke(cls, *arguments):
        env = os.environ.copy()
        env.pop('L400_TOOLCHAIN_ARTIFACT_ONLY', None)
        return subprocess.run([str(cls.binary), 'borrowed', *map(str, arguments)], env=env, capture_output=True, text=True, timeout=90)

    @classmethod
    def tools(cls, lang):
        if lang == 'c':
            return ['-I', str(cls.repo / 'libl400/include'), '-I', str(cls.sources)]
        if lang == 'cobol':
            return ['--cobc', os.environ['COBC']]
        return ['--rustc', os.environ['RUSTC'], '--frontend-rlib', os.environ['L400_IMAGE_FRONTEND'], '--frontend-dependencies', str(Path(os.environ['L400_IMAGE_FRONTEND']).parent), '--frontend-sha256', os.environ['L400_IMAGE_FRONTEND_SHA256']]

    def rejected(self, *arguments):
        result = self.invoke(*arguments)
        self.assertNotEqual(result.returncode, 0, result.stdout)
        self.assertTrue(result.stderr)
        return result

    def test_four_languages_produce_and_inspect_canonical_data_without_activation(self):
        for (lang, kind), output in self.artifacts.items():
            with self.subTest(lang=lang, kind=kind):
                report = self.reports[lang, kind]
                self.assertEqual((report['language'], report['kind']), (lang, kind))
                self.assertFalse(report['runtime_activated'])
                self.assertFalse(report['provenance_verified'])
                self.assertTrue(report['inspection_only'])
                self.assertEqual(report['artifact_sha256'], hashlib.sha256(output.read_bytes()).hexdigest())
                self.assertEqual(output.stat().st_mode & 0o777, 0o600)
                self.assertFalse(any(key.startswith('user.l400') for key in os.listxattr(output)))
                inspected = self.invoke('inspect', '--input', output)
                self.assertEqual(inspected.returncode, 0, inspected.stderr)
                self.assertEqual(json.loads(inspected.stdout), report)
                self.assertEqual(report['descriptor']['descriptor_version'], 2)
                self.assertEqual(report['profile']['context'], 'borrowed-imports-v1')
                self.assertEqual(report['receipt'] is None, kind == 'package')

    def test_config_validation_is_compiler_free_and_versions_are_explicit(self):
        for lang in ['c', 'cobol', 'rpg', 'rust']:
            result = self.invoke('check-config', '--config', self.sources / f'{lang}.json')
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertEqual(json.loads(result.stdout), dict(config_version=1, language=lang, valid=True, source_not_compiled=True, runtime_activated=False))
        config = json.loads((self.sources / 'c.json').read_text())
        for mutation in ['version', 'unknown', 'state', 'context', 'descriptor', 'language', 'nested-unknown', 'missing-pin']:
            bad = copy.deepcopy(config)
            if mutation == 'version':
                bad['config_version'] = 2
            elif mutation == 'unknown':
                bad['sql'] = {}
            elif mutation == 'state':
                bad['construction']['plan']['state']['state_bytes'] = 0
            elif mutation == 'context':
                bad['construction']['plan']['descriptor']['exports'][0]['context'] = 'none'
            elif mutation == 'descriptor':
                bad['construction']['plan']['descriptor']['descriptor_version'] = 1
            elif mutation == 'language':
                bad['construction']['language'] = 'sql'
            elif mutation == 'nested-unknown':
                bad['construction']['plan']['active'] = True
            else:
                bad['construction']['plan']['profile']['imports'] = [dict(alias='POST')]
            path = self.root / f'{mutation}.json'
            path.write_text(json.dumps(bad))
            self.rejected('check-config', '--config', path)

    def test_declared_imports_are_preserved_as_data_without_resolving_target(self):
        config = json.loads((self.sources / 'c.json').read_text())
        declared = dict(alias='POST', service='APP/TARGET', object_id='own-cli-synthetic-target-id', artifact_sha256=hashlib.sha256(b'own synthetic target, not a runtime artifact').hexdigest(), export=config['construction']['plan']['descriptor']['exports'][0])
        config['construction']['plan']['profile']['imports'] = [declared]
        path = self.root / 'declared-import.json'
        path.write_text(json.dumps(config))
        checked = self.invoke('check-config', '--config', path)
        self.assertEqual(checked.returncode, 0, checked.stderr)
        output = self.root / 'declared-import.pkg'
        built = self.invoke('compile', '--config', path, '--input', self.sources / 'c.source', '--output', output, *self.tools('c'))
        self.assertEqual(built.returncode, 0, built.stderr)
        self.assertEqual(json.loads(built.stdout)['profile']['imports'], [declared])
        inspected = self.invoke('inspect', '--input', output)
        self.assertEqual(inspected.returncode, 0, inspected.stderr)
        self.assertEqual(json.loads(inspected.stdout), json.loads(built.stdout))

    def test_legacy_static_entry_and_help_remain_available(self):
        result = subprocess.run([str(self.binary), '--help'], capture_output=True, text=True, timeout=10)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn('--language', result.stdout)
        self.assertIn('srv400c borrowed --help', result.stdout)
        output = self.root / 'old-static-entry'
        result = subprocess.run([str(self.binary), '--language', 'rpg', '--config', str(self.sources / 'rpg.json'), '--input', str(self.sources / 'rpg.source'), '--output', str(output)], capture_output=True, text=True, timeout=10)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn('Explicit --rustc required', result.stderr)
        self.assertFalse(output.exists())

    def test_existing_file_directory_and_dangling_link_are_preserved(self):
        for kind in ['file', 'directory', 'symlink']:
            output = self.root / f'existing-{kind}'
            if kind == 'file':
                output.write_bytes(b'unique-own-sentinel')
            elif kind == 'directory':
                output.mkdir()
            else:
                output.symlink_to('own-missing-target')
            self.rejected('compile', '--input', self.sources / 'c.source', '--config', self.sources / 'c.json', '--output', output)
            if kind == 'file':
                self.assertEqual(output.read_bytes(), b'unique-own-sentinel')
            elif kind == 'directory':
                self.assertTrue(output.is_dir())
            else:
                self.assertEqual(os.readlink(output), 'own-missing-target')

    def test_language_tools_and_options_never_fall_back(self):
        for lang, extra in [('c', ['--cobc', '/not-a-compiler']), ('cobol', []), ('rpg', []), ('rust', [*self.tools('rust'), '-I', str(self.sources)])]:
            output = self.root / f'wrong-tools-{lang}'
            self.rejected('compile', '--input', self.sources / f'{lang}.source', '--config', self.sources / f'{lang}.json', '--output', output, *extra)
            self.assertFalse(output.exists())
        for extra in [['--activate'], ['--emit', 'elf'], ['--emit', 'image', '--emit', 'package'], ['--frontend-rlib', 'partial'], ['--sql'], ['--language', 'c']]:
            output = self.root / 'bad-args'
            self.rejected('compile', '--input', self.sources / 'c.source', '--config', self.sources / 'c.json', '--output', output, *extra)
            self.assertFalse(output.exists())

    def test_corruption_truncation_static_unknown_and_symlink_input_are_rejected(self):
        for lang in ['c', 'cobol', 'rpg', 'rust']:
            for kind in ['package', 'image']:
                data = self.artifacts[lang, kind].read_bytes()
                for name, bad in [('truncated', data[:-1]), ('corrupt', data[:-1] + bytes([data[-1] ^ 1])), ('trailing', data + b'extra')]:
                    path = self.root / f'{lang}-{kind}-{name}'
                    path.write_bytes(bad)
                    self.rejected('inspect', '--input', path)
        alias = self.root / 'alias-artifact'
        alias.symlink_to(self.artifacts['c', 'package'])
        self.rejected('inspect', '--input', alias)
        unknown = self.root / 'unknown'
        unknown.write_bytes(b'L400SERVICE1\x00' + b'0' * 64)
        self.rejected('inspect', '--input', unknown)

    def test_invalid_source_frontend_and_config_never_publish_output(self):
        source = self.root / 'invalid-source'
        source.write_text('not a supported source')
        for lang in ['c', 'cobol', 'rpg', 'rust']:
            output = self.root / f'invalid-{lang}'
            self.rejected('compile', '--input', source, '--config', self.sources / f'{lang}.json', '--output', output, *self.tools(lang))
            self.assertFalse(output.exists())
        output = self.root / 'wrong-frontend'
        tools = self.tools('rust')
        tools[-1] = '0' * 64
        self.rejected('compile', '--input', self.sources / 'rust.source', '--config', self.sources / 'rust.json', '--output', output, *tools)
        self.assertFalse(output.exists())
        alias = self.root / 'alias-source'
        alias.symlink_to(self.sources / 'c.source')
        self.rejected('compile', '--input', alias, '--config', self.sources / 'c.json', '--output', output, *self.tools('c'))
        self.assertFalse(output.exists())


if __name__ == '__main__':
    unittest.main()
