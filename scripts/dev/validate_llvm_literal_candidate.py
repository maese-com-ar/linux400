#!/usr/bin/env python3
"""Validate bounded LLVM literal messages using qualified private compilers/runtime.

Creates a fresh evidence directory; executes only uncataloged fixture ELFs.
The supplied compiler binaries and real libl400.a must already be qualified.
"""
import argparse
from pathlib import Path
import hashlib
import json
import os
import subprocess

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument('--llvm-compiler', type=Path, required=True)
parser.add_argument('--c-compiler', type=Path, required=True)
parser.add_argument('--runtime-library', type=Path, required=True)
parser.add_argument('--evidence', type=Path, required=True)
args = parser.parse_args()
evidence = args.evidence.resolve()
evidence.mkdir(mode=0o700, exist_ok=False)
fixture = evidence / 'fixtures'
fixture.mkdir(mode=0o700)
llvm, normal = args.llvm_compiler.resolve(), args.c_compiler.resolve()
runtime = args.runtime_library.resolve()
if runtime.name != 'libl400.a' or runtime.open('rb').read(8) != b'!<arch>\n':
    parser.error('Supply the qualified canonical libl400.a runtime archive')
runtime_dir = runtime.parent
sha = lambda path: hashlib.file_digest(path.open('rb'), 'sha256').hexdigest()
runtime_hash = sha(runtime)
env = os.environ.copy()
for name in ['ORACLE_SSH_PRIVATE_KEY', 'L400_RUNTIME_SOCKET', 'L400_RUNTIME_FD', 'L400_ROOT', 'L400_RUN_DIR', 'L400_SPOOL_DIR']:
    env.pop(name, None)
env.update(L400_TOOLCHAIN_ARTIFACT_ONLY='1', L400_LIB_PATH=str(runtime_dir))
results = []


def compile_case(label, compiler, source, success, extra=()):
    input_path = fixture / (label + '.clp')
    output_path = fixture / label
    input_path.write_text(source)
    result = subprocess.run(
        [str(compiler), '--input', str(input_path), '--output', str(output_path), *extra],
        env=env, stdout=subprocess.PIPE, stderr=subprocess.PIPE, timeout=60,
    )
    (evidence / (label + '.stdout')).write_bytes(result.stdout)
    (evidence / (label + '.stderr')).write_bytes(result.stderr)
    assert (result.returncode == 0) == success, (label, result)
    record = dict(case=label, compiler_sha256=sha(compiler), source_sha256=sha(input_path),
                  compile_exit=result.returncode, stdout_sha256=hashlib.sha256(result.stdout).hexdigest(),
                  stderr_sha256=hashlib.sha256(result.stderr).hexdigest())
    if success:
        assert output_path.read_bytes()[:4] == b'\x7fELF'
        assert not any(key.startswith('user.l400.') for key in os.listxattr(output_path))
        run = subprocess.run([str(output_path)], env=env, stdout=subprocess.PIPE,
                             stderr=subprocess.PIPE, timeout=10)
        assert run.returncode == 0 and run.stderr == b'', (label, run)
        record.update(elf_sha256=sha(output_path), elf_bytes=output_path.stat().st_size,
                      elf_exit=run.returncode, observed_stdout=run.stdout.decode('utf-8'))
    else:
        assert not output_path.exists(), label
        assert not list(fixture.glob('.clc-*')), label
    results.append(record)
    return record


messages = ['FIRST', '', 'último \'texto\' con "comillas" y \\ruta', 'FIRST']
expected = ''.join('[L400 SNDPGMMSG] ' + message + '\n' for message in messages)
for form in ['literal', 'positional']:
    commands = []
    for index, message in enumerate(messages):
        literal = "'" + message.replace("'", "''") + "'"
        if form == 'positional' and index < 3:
            commands.append(f'SNDPGMMSG {literal}')
        else:
            commands.append(f'SNDPGMMSG MSG({literal})' if index == 0 else
                            f"SNDPGMMSG MSGTYPE('*info') MSG({literal})")
    source = 'PGM\n' + '\n'.join(commands) + '\nENDPGM\n'
    for family, compiler in [('llvm', llvm), ('c', normal)]:
        label = family + '-' + form
        record = compile_case(label, compiler, source, True)
        banner = ('[L400 SNDPGMMSG] [clc] Ejecutando programa CL compilado desde '
                  + str(fixture / (label + '.clp')) + '\n') if family == 'c' else ''
        assert record['observed_stdout'] == banner + expected, record
        record['existing_c_compiler_banner'] = banner
        record['observed_user_messages'] = record['observed_stdout'][len(banner):]
empty = compile_case('llvm-empty', llvm, 'PGM\nENDPGM\n', True)
assert empty['observed_stdout'] == ''
for label, unsupported in [
    ('call', "SNDPGMMSG MSG('first')\nCALL PGM(QGPL/NEVER)"),
    ('escape', "SNDPGMMSG MSG('text') MSGTYPE(*ESCAPE)"),
    ('inquiry', "SNDPGMMSG MSG('text') MSGTYPE(*INQ)"),
    ('message-file', "SNDPGMMSG MSG('text') MSGF(QGPL/NEVER) MSGID(CPF9898)"),
    ('operator-queue', "SNDPGMMSG MSG('text') TOMSGQ(QSYSOPR)"),
    ('variable', "DCL VAR(&TEXT)\nSNDPGMMSG MSG(&TEXT)"),
    ('control', "IF COND(1 *EQ 1) THEN(SNDPGMMSG MSG('text'))"),
    ('duplicate-message', "SNDPGMMSG MSG('first') MSG('second')"),
    ('duplicate-info', "SNDPGMMSG MSG('text') MSGTYPE(*INFO) MSGTYPE(*INFO)"),
    ('positional-mixed', "SNDPGMMSG 'text' MSGTYPE(*INFO)"),
    ('positional-many', "SNDPGMMSG 'first' 'second'"),
    ('positional-dynamic', "SNDPGMMSG &TEXT"),
    ('positional-unquoted', "SNDPGMMSG TEXT"),
    ('nul', "SNDPGMMSG MSG('a\0b')"),
]:
    compile_case('llvm-reject-' + label, llvm, 'PGM\n' + unsupported + '\nENDPGM\n', False)
compile_case('llvm-reject-module', llvm, source, False, ('--module', '--entry', 'L400CL_NO_MODULE'))
assert sha(runtime) == runtime_hash
report = dict(result='PASS_REAL_RUNTIME_LITERAL_INFO_USER_MESSAGES_C_PARITY_WITH_EXISTING_C_BANNER',
              compiler_sources='Operator-supplied qualified compiler binaries, identified by SHA256',
              runtime_archive_sha256=sha(runtime), runtime_archive_bytes=runtime.stat().st_size,
              positive_native_executions=5, negative_cli_cases=15, messages=messages,
              catalog_publication=False, installed_CALL=False, cases=results)
(evidence / 'literal-consumer.json').write_text(json.dumps(report, ensure_ascii=False, indent=2) + '\n')
print('PASS: real runtime, named/positional C/LLVM user-message parity; existing C banner checked separately including empty/UTF8/quotes/backslash/duplicate messages; 15 unsupported cases rejected.')
