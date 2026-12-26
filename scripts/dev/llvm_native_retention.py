"""Retain exact qualified ELF bytes after freshly compiling and running a fixture.

Only a duplicate just generated in this invocation's fresh fixtures directory
may be unlinked. Existing evidence and retained files are never changed or linked.
"""
import hashlib
import json
import os
from pathlib import Path
import stat


def artifact(path, root, digest=None, size=None, mode=None):
    path, root = Path(path), Path(root)
    if (not path.is_absolute() or path.resolve() != path or root.resolve() != root
            or not path.is_relative_to(root)):
        raise ValueError('ELF path escapes its canonical declared root')
    with path.open('rb') as stream:
        before = os.fstat(stream.fileno())
        if not stat.S_ISREG(before.st_mode) or before.st_nlink != 1:
            raise ValueError('ELF must be a regular file with one link')
        if stream.read(4) != b'ELF':
            raise ValueError('Not an ELF artifact')
        stream.seek(0)
        actual = hashlib.file_digest(stream, 'sha256').hexdigest()
        after = os.fstat(stream.fileno())
    snapshot = lambda s: (s.st_dev, s.st_ino, s.st_nlink, s.st_size, s.st_mode,
                           s.st_uid, s.st_gid, s.st_mtime_ns, s.st_ctime_ns)
    if snapshot(before) != snapshot(after) or os.listxattr(path, follow_symlinks=False):
        raise ValueError('ELF identity changed or has unreviewed xattrs')
    if ((digest is not None and actual != digest) or (size is not None and before.st_size != size)
            or (mode is not None and stat.S_IMODE(before.st_mode) != mode)):
        raise ValueError('ELF bytes, size or mode changed')
    return dict(path=str(path), root=str(root), sha256=actual, bytes=before.st_size,
                mode=stat.S_IMODE(before.st_mode), uid=before.st_uid, gid=before.st_gid,
                snapshot=snapshot(before))


class Retention:
    def __init__(self, index, fixtures, journal):
        self.fixtures = Path(fixtures)
        if self.fixtures.resolve() != self.fixtures or not self.fixtures.is_dir():
            raise ValueError('Working fixtures must be a canonical existing directory')
        self.journal = Path(journal)
        data = json.loads(Path(index).read_text())
        if data.get('schema') != 1 or data.get('result') != 'QUALIFIED_LLVM_ELF_RETENTION_INDEX':
            raise ValueError('Not a qualified retention index')
        root = Path(data['root'])
        self.references = {}
        for entry in data['entries']:
            reference = artifact(entry['path'], root, entry['sha256'], entry['bytes'], entry['mode'])
            if reference['sha256'] in self.references:
                raise ValueError('Ambiguous retention index')
            self.references[reference['sha256']] = reference

    def event(self, value):
        with self.journal.open('a') as stream:
            stream.write(json.dumps(value) + '\n')
            stream.flush()
            os.fsync(stream.fileno())

    def finish(self, record):
        if (not record.get('case', '').startswith('llvm-') or record.get('compile_reused') is not False
                or record.get('compile_exit') != 0 or 'elf_exit' not in record):
            raise ValueError('Only freshly compiled and executed LLVM working artifacts qualify')
        path = Path(record['elf_path'])
        if path.parent != self.fixtures:
            raise ValueError('Only this invocation\'s direct working output may be retired')
        current = artifact(path, self.fixtures, record['elf_sha256'], record['elf_bytes'])
        reference = self.references.get(current['sha256'])
        result = dict(record)
        if reference is None:
            self.references[current['sha256']] = current
            result['elf_retention'] = 'unique_generated_file'
            return result
        kept = artifact(reference['path'], reference['root'], reference['sha256'],
                        reference['bytes'], reference['mode'])
        if (kept['snapshot'] != reference['snapshot'] or kept['path'] == current['path']
                or (kept['mode'], kept['uid'], kept['gid']) != (current['mode'], current['uid'], current['gid'])):
            raise ValueError('Retained identity changed or cannot replace this working copy')
        if artifact(path, self.fixtures)['snapshot'] != current['snapshot']:
            raise ValueError('Working identity changed before retirement')
        self.event(dict(event='verified_duplicate_intent', generated_path=str(path),
                        retained_path=kept['path'], sha256=current['sha256'], bytes=current['bytes'],
                        compiler_sha256=record['compiler_sha256'], source_sha256=record['source_sha256'],
                        elf_exit=record['elf_exit'], compile_reused=False))
        path.unlink()
        self.event(dict(event='generated_duplicate_removed', generated_path=str(path),
                        retained_path=kept['path'], sha256=current['sha256']))
        result.update(elf_path=kept['path'], generated_elf_path=str(path), generated_duplicate_removed=True,
                      elf_retention='identical_retained_bytes_after_fresh_compile_and_execution')
        return result
