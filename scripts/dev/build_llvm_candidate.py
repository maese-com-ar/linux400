#!/usr/bin/env python3
"""Build the private LLVM CLI at a stable work path, without changing dependencies.

Run inside the existing budget supervisor. The work directory is mutable build
output; qualified historical compilers and evidence are never pruned here.
"""
import argparse
import hashlib
import json
from pathlib import Path
import subprocess

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument('--work-dir', type=Path, required=True)
args = parser.parse_args()
work = args.work_dir.resolve()
work.mkdir(mode=0o700, parents=True, exist_ok=True)
prefix = work / 'clc-llvm'
def source_hashes():
    sources = subprocess.check_output(
        ['git', 'ls-files', '--cached', '--others', '--exclude-standard', 'cl_compiler/clc'],
        text=True).splitlines()
    sources += ['cl_compiler/Cargo.toml', 'cl_compiler/Cargo.lock']
    return {name: hashlib.sha256(Path(name).read_bytes()).hexdigest() for name in sources}


before = source_hashes()
command = ['cargo', 'rustc', '--manifest-path', 'cl_compiler/Cargo.toml', '-p', 'clc',
           '--bin', 'clc', '--no-default-features', '--features', 'llvm-backend',
           '--profile', 'dev', '--locked', '--offline', '--',
           '-C', 'strip=debuginfo', '-o', str(prefix)]
subprocess.run(command, check=True)
if source_hashes() != before:
    raise SystemExit('Compiler sources changed during build; do not qualify this output')
# With custom -o Cargo may advertise the default path, which belongs to C.
# Inspect only this stable private prefix and reject ambiguous/stale outputs.
outputs = []
for path in work.glob('clc-llvm*'):
    if path.is_file() and not path.is_symlink():
        with path.open('rb') as stream:
            if stream.read(4) == b'\x7fELF':
                outputs.append(path)
if len(outputs) != 1:
    raise SystemExit(f'Expected one private ELF, found {len(outputs)}; preserve and inspect')
binary = outputs[0]
with binary.open('rb') as stream:
    digest = hashlib.file_digest(stream, 'sha256').hexdigest()
receipt = dict(compiler=str(binary), sha256=digest, bytes=binary.stat().st_size,
               source_head=subprocess.check_output(['git', 'rev-parse', 'HEAD'], text=True).strip(),
               command=command, mutable_work_output=True, dependencies_flags_unchanged=True)
receipt['source_files_sha256'] = before
receipt['source_worktree_clean'] = not bool(subprocess.check_output(['git', 'status', '--porcelain']))
(work / 'compiler-current.json').write_text(json.dumps(receipt, indent=2) + '\n')
print(json.dumps(receipt), flush=True)
