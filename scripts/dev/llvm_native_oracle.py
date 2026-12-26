"""Validate a C oracle's exact inputs/artifacts before reusing native execution."""
import hashlib
import json
from pathlib import Path


def sha(path):
    with Path(path).open('rb') as stream:
        return hashlib.file_digest(stream, 'sha256').hexdigest()


def load(path, identity):
    path = Path(path).resolve()
    report = json.loads(path.read_text())
    if report.get('result') != 'C_ORACLE_PREPARED' or report.get('oracle_version') != 1:
        raise ValueError('Not a prepared C oracle')
    if report.get('identity') != identity:
        raise ValueError('C oracle compiler/runtime/target/link identity changed')
    return report, path.parent


def case(report, base, label, source, expected_exit=0):
    matches = [entry for entry in report['cases'] if entry['case'] == label]
    if len(matches) != 1:
        raise ValueError('C oracle case missing or ambiguous')
    entry = matches[0]
    if entry['source_sha256'] != hashlib.sha256(source.encode('utf-8')).hexdigest():
        raise ValueError('C oracle source changed')
    fixture = Path(base) / 'fixtures'
    source_path, binary = Path(entry['source_path']), Path(entry['elf_path'])
    if source_path.parent != fixture or binary.parent != fixture:
        raise ValueError('C oracle paths escape its fixture directory')
    if any(p.is_symlink() or p.resolve() != p for p in [source_path, binary]):
        raise ValueError('C oracle paths must be regular canonical artifacts')
    if sha(source_path) != entry['source_sha256'] or sha(binary) != entry['elf_sha256']:
        raise ValueError('C oracle source or ELF bytes changed')
    with binary.open('rb') as stream:
        magic = stream.read(4)
    if binary.stat().st_size != entry['elf_bytes'] or magic != b'\x7fELF':
        raise ValueError('C oracle ELF identity changed')
    if entry['elf_exit'] != expected_exit:
        raise ValueError('C oracle exit differs from the expected program outcome')
    return entry.copy()
