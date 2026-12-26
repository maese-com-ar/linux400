#!/usr/bin/env python3
"""Synthetic metadata fixtures; no synthetic ELF is executed."""
import hashlib
import json
from pathlib import Path
import os
import stat
import sys
import tempfile
import unittest
sys.path.insert(0, str(Path(__file__).resolve().parents[1] / 'dev'))
from llvm_native_retention import Retention


class RetentionTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.root = Path(self.tmp.name)
        self.saved = self.root / 'qualified'
        self.saved.mkdir()
        self.fixtures = self.root / 'current'
        self.fixtures.mkdir()
        self.keeper = self.saved / 'llvm-old'
        self.keeper.write_bytes(b'\x7fELFqualified bytes')
        self.keeper.chmod(0o700)
        self.index = self.root / 'index.json'
        self.journal = self.root / 'journal.jsonl'
        self.write_index()

    def write_index(self):
        self.index.write_text(json.dumps(dict(schema=1, result='QUALIFIED_LLVM_ELF_RETENTION_INDEX',
            root=str(self.saved), entries=[dict(path=str(self.keeper), sha256=self.sha(self.keeper),
                bytes=self.keeper.stat().st_size, mode=stat.S_IMODE(self.keeper.stat().st_mode))])))

    @staticmethod
    def sha(path):
        return hashlib.sha256(path.read_bytes()).hexdigest()

    def fresh(self, payload=b'\x7fELFqualified bytes', name='llvm-fresh'):
        path = self.fixtures / name
        path.write_bytes(payload)
        path.chmod(0o700)
        return dict(case=name, compiler_sha256='new compiler', source_sha256='new source',
            elf_path=str(path), elf_sha256=self.sha(path), elf_bytes=path.stat().st_size,
            elf_exit=0, compile_exit=0, compile_reused=False, observed_stdout='fresh result')

    def test_duplicate_is_removed_only_after_fresh_success_record_and_kept_inode_unchanged(self):
        before = self.keeper.stat()
        record = self.fresh()
        current = Path(record['elf_path'])
        result = Retention(self.index, self.fixtures, self.journal).finish(record)
        self.assertFalse(current.exists())
        self.assertEqual(Path(result['elf_path']), self.keeper)
        self.assertEqual(result['compiler_sha256'], 'new compiler')
        self.assertEqual(result['observed_stdout'], 'fresh result')
        self.assertFalse(result['compile_reused'])
        self.assertEqual((self.keeper.stat().st_ino, self.keeper.stat().st_nlink), (before.st_ino, 1))
        events = [json.loads(line)['event'] for line in self.journal.read_text().splitlines()]
        self.assertEqual(events, ['verified_duplicate_intent', 'generated_duplicate_removed'])

    def test_unique_output_is_retained_and_can_back_later_identical_new_output(self):
        retention = Retention(self.index, self.fixtures, self.journal)
        first = retention.finish(self.fresh(b'\x7fELFnew unique', 'llvm-one'))
        self.assertTrue(Path(first['elf_path']).exists())
        second_path = self.fixtures / 'llvm-two'
        second = retention.finish(self.fresh(b'\x7fELFnew unique', 'llvm-two'))
        self.assertFalse(second_path.exists())
        self.assertEqual(second['elf_path'], first['elf_path'])

    def test_corrupt_retained_reference_never_removes_current_output(self):
        record = self.fresh()
        self.keeper.write_bytes(b'\x7fELFchanged')
        with self.assertRaises(ValueError):
            Retention(self.index, self.fixtures, self.journal).finish(record)
        self.assertTrue(Path(record['elf_path']).exists())

    def test_corrupt_current_record_never_removes_its_file(self):
        record = self.fresh()
        record['elf_sha256'] = 'wrong'
        with self.assertRaises(ValueError):
            Retention(self.index, self.fixtures, self.journal).finish(record)
        self.assertTrue(Path(record['elf_path']).exists())

    def test_outside_or_symlink_output_is_never_removed(self):
        retention = Retention(self.index, self.fixtures, self.journal)
        record = self.fresh()
        outside = self.root / 'outside'
        outside.write_bytes(Path(record['elf_path']).read_bytes())
        record['elf_path'] = str(outside)
        with self.assertRaises(ValueError):
            retention.finish(record)
        self.assertTrue(outside.exists())
        link = self.fixtures / 'llvm-link'
        link.symlink_to(outside)
        record['elf_path'] = str(link)
        with self.assertRaises(ValueError):
            retention.finish(record)
        self.assertTrue(link.is_symlink())

    def test_hardlinked_current_output_is_rejected_without_changing_alias(self):
        record = self.fresh()
        alias = self.fixtures / 'alias'
        os.link(record['elf_path'], alias)
        with self.assertRaises(ValueError):
            Retention(self.index, self.fixtures, self.journal).finish(record)
        self.assertEqual(alias.stat().st_nlink, 2)
        self.assertTrue(Path(record['elf_path']).exists())

    def test_index_cannot_escape_declared_qualified_root(self):
        outside = self.root / 'outside'
        outside.write_bytes(self.keeper.read_bytes())
        d = json.loads(self.index.read_text())
        d['entries'][0]['path'] = str(outside)
        self.index.write_text(json.dumps(d))
        with self.assertRaises(ValueError):
            Retention(self.index, self.fixtures, self.journal)

    def test_retained_mode_change_is_detected_before_removal(self):
        record = self.fresh()
        self.keeper.chmod(0o600)
        with self.assertRaises(ValueError):
            Retention(self.index, self.fixtures, self.journal).finish(record)
        self.assertTrue(Path(record['elf_path']).exists())

    def test_unexecuted_or_c_oracle_records_cannot_authorize_working_file_removal(self):
        for change in ['exit', 'c']:
            record = self.fresh(name='llvm-' + change)
            if change == 'exit':
                record.pop('elf_exit')
            else:
                record['case'] = 'c-reference'
            with self.assertRaises(ValueError):
                Retention(self.index, self.fixtures, self.journal).finish(record)
            self.assertTrue(Path(record['elf_path']).exists())


if __name__ == '__main__':
    unittest.main()
