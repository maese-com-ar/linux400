"""Receipt integrity tests; synthetic ELF bytes are never executed."""
import copy
import importlib.util
import json
from pathlib import Path
import tempfile
import unittest

path = Path(__file__).resolve().parents[1] / 'dev' / 'llvm_native_oracle.py'
spec = importlib.util.spec_from_file_location('llvm_native_oracle', path)
oracle = importlib.util.module_from_spec(spec)
spec.loader.exec_module(oracle)


class OracleIntegrity(unittest.TestCase):
    def setUp(self):
        self.directory = tempfile.TemporaryDirectory()
        self.base = Path(self.directory.name).resolve()
        fixture = self.base / 'fixtures'
        fixture.mkdir()
        self.source = 'PGM\nSNDPGMMSG MSG(\'hello\')\nENDPGM\n'
        source, binary = fixture / 'c-compact.clp', fixture / 'c-compact'
        source.write_text(self.source)
        binary.write_bytes(b'\x7fELFsynthetic receipt fixture, not native qualification')
        self.identity = dict(c_compiler_sha256='C', runtime_archive_sha256='R', strip=True)
        self.entry = dict(case='c-compact', source_path=str(source), elf_path=str(binary),
                          source_sha256=oracle.sha(source), elf_sha256=oracle.sha(binary),
                          elf_bytes=binary.stat().st_size, elf_exit=0)
        self.report = dict(result='C_ORACLE_PREPARED', oracle_version=1,
                           identity=self.identity, cases=[self.entry])

    def tearDown(self):
        self.directory.cleanup()

    def test_verified_receipt_identifies_the_same_immutable_inputs(self):
        receipt = self.base / 'c-oracle.json'
        receipt.write_text(json.dumps(self.report))
        report, base = oracle.load(receipt, self.identity)
        self.assertEqual(oracle.case(report, base, 'c-compact', self.source), self.entry)

    def test_runtime_or_link_identity_changes_are_rejected(self):
        receipt = self.base / 'c-oracle.json'
        receipt.write_text(json.dumps(self.report))
        for key in self.identity:
            changed = self.identity.copy()
            changed[key] = 'changed'
            with self.assertRaises(ValueError):
                oracle.load(receipt, changed)

    def test_another_source_cannot_reuse_the_receipt(self):
        with self.assertRaises(ValueError):
            oracle.case(self.report, self.base, 'c-compact', self.source + '\n')

    def test_modified_binary_is_rejected(self):
        Path(self.entry['elf_path']).write_bytes(b'\x7fELFchanged')
        with self.assertRaises(ValueError):
            oracle.case(self.report, self.base, 'c-compact', self.source)

    def test_expected_runtime_failure_cannot_be_replayed_as_success(self):
        self.entry['elf_exit'] = 1
        self.assertEqual(oracle.case(self.report, self.base, 'c-compact', self.source, 1)['elf_exit'], 1)
        with self.assertRaises(ValueError):
            oracle.case(self.report, self.base, 'c-compact', self.source, 0)

    def test_modified_source_file_is_rejected(self):
        Path(self.entry['source_path']).write_text(self.source + '\n')
        with self.assertRaises(ValueError):
            oracle.case(self.report, self.base, 'c-compact', self.source)

    def test_duplicate_case_is_ambiguous(self):
        self.report['cases'].append(self.entry.copy())
        with self.assertRaises(ValueError):
            oracle.case(self.report, self.base, 'c-compact', self.source)

    def test_outside_or_symlink_artifacts_are_rejected(self):
        report = copy.deepcopy(self.report)
        report['cases'][0]['elf_path'] = str(self.base / 'outside')
        with self.assertRaises(ValueError):
            oracle.case(report, self.base, 'c-compact', self.source)
        binary = Path(self.entry['elf_path'])
        alias = binary.with_name('alias')
        alias.symlink_to(binary)
        report['cases'][0]['elf_path'] = str(alias)
        with self.assertRaises(ValueError):
            oracle.case(report, self.base, 'c-compact', self.source)


if __name__ == '__main__':
    unittest.main()
