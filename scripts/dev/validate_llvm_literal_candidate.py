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
import platform
import re
import shutil
import subprocess
import sys

import llvm_native_oracle
import llvm_native_retention

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument('--llvm-compiler', type=Path)
parser.add_argument('--c-compiler', type=Path, required=True)
parser.add_argument('--runtime-library', type=Path, required=True)
parser.add_argument('--evidence', type=Path, required=True)
parser.add_argument('--compact-native', action='store_true',
                    help='Combine parity programs into one closed program to bound retained ELF storage')
parser.add_argument('--suite', choices=['literal', 'cpf', 'return', 'if', 'handler', 'nested', 'block', 'logical'], default='literal')
parser.add_argument('--prepare-c-oracle', action='store_true')
parser.add_argument('--c-oracle', type=Path)
parser.add_argument('--strip-native-debuginfo', action='store_true')
parser.add_argument('--llvm-retention-index', type=Path,
                    help='Retire only newly generated exact duplicate LLVM outputs after fresh execution; keep canonical bytes, no hardlinks')
args = parser.parse_args()
if args.prepare_c_oracle and args.c_oracle:
    parser.error('Preparing and reusing an oracle are separate operations')
if not args.prepare_c_oracle and args.llvm_compiler is None:
    parser.error('--llvm-compiler is required for LLVM validation')
evidence = args.evidence.resolve()
evidence.mkdir(mode=0o700, exist_ok=False)
fixture = evidence / 'fixtures'
fixture.mkdir(mode=0o700)
llvm = args.llvm_compiler.resolve() if args.llvm_compiler else None
normal = args.c_compiler.resolve()
runtime = args.runtime_library.resolve()
with runtime.open('rb') as stream:
    archive_magic = stream.read(8)
if runtime.name != 'libl400.a' or archive_magic != b'!<arch>\n':
    parser.error('Supply the qualified canonical libl400.a runtime archive')
runtime_dir = runtime.parent
sha = llvm_native_oracle.sha
runtime_hash = sha(runtime)
env = os.environ.copy()
for name in ['ORACLE_SSH_PRIVATE_KEY', 'L400_RUNTIME_SOCKET', 'L400_RUNTIME_FD', 'L400_ROOT', 'L400_RUN_DIR', 'L400_SPOOL_DIR']:
    env.pop(name, None)
env.update(L400_TOOLCHAIN_ARTIFACT_ONLY='1', L400_LIB_PATH=str(runtime_dir))
real_cc = Path(shutil.which('cc')).resolve()
identity = dict(c_compiler_sha256=sha(normal), runtime_archive_sha256=runtime_hash,
                runtime_library_dir=str(runtime_dir), target=platform.machine(),
                strip_native_debuginfo=args.strip_native_debuginfo, cc_sha256=sha(real_cc),
                compact_native=args.compact_native, link_recipe='native-cc-v1')
if args.strip_native_debuginfo:
    linker_dir = evidence / 'linker'
    linker_dir.mkdir(mode=0o700)
    wrapper = linker_dir / 'cc'
    wrapper_source = ('#!' + sys.executable + '\nimport os, sys\n'
                       'args = sys.argv[1:]\n'
                       "flags = [] if any(a in args for a in ['-c', '-S', '-E']) else ['-Wl,--strip-debug']\n"
                      + 'os.execv(' + repr(str(real_cc)) + ', [' + repr(str(real_cc)) + '] + flags + args)\n')
    identity['link_recipe'] = hashlib.sha256(wrapper_source.encode()).hexdigest()
    wrapper.write_text(wrapper_source)
    wrapper.chmod(0o700)
    env['PATH'] = str(linker_dir) + os.pathsep + env['PATH']
oracle = llvm_native_oracle.load(args.c_oracle, identity) if args.c_oracle else None

retention = llvm_native_retention.Retention(args.llvm_retention_index, fixture, evidence / 'retention-journal.jsonl') if args.llvm_retention_index else None
results = []
parity_programs = []


def compile_case(label, compiler, source, success, extra=(), expected_exit=0):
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
                  source_path=str(input_path), compile_reused=False,
                  compile_exit=result.returncode, stdout_sha256=hashlib.sha256(result.stdout).hexdigest(),
                  stderr_sha256=hashlib.sha256(result.stderr).hexdigest())
    if success:
        with output_path.open('rb') as stream:
            assert stream.read(4) == b'\x7fELF'
        assert not any(key.startswith('user.l400.') for key in os.listxattr(output_path))
        run = subprocess.run([str(output_path)], env=env, stdout=subprocess.PIPE,
                             stderr=subprocess.PIPE, timeout=10)
        assert run.returncode == expected_exit and run.stderr == b'', (label, run)
        record.update(elf_sha256=sha(output_path), elf_bytes=output_path.stat().st_size, elf_path=str(output_path),
                      elf_exit=run.returncode, observed_stdout=run.stdout.decode('utf-8'))
    else:
        assert not output_path.exists(), label
        assert not list(fixture.glob('.clc-*')), label
    if success and compiler == llvm and retention is not None:
        record = retention.finish(record)
    results.append(record)
    return record


messages = ['FIRST', '', 'último \'texto\' con "comillas" y \\ruta', 'FIRST']


def check_messages(form, source, messages, expected_exit=0):
    expected = ''.join('[L400 SNDPGMMSG] ' + message + '\n' for message in messages)
    cached = llvm_native_oracle.case(*oracle, 'c-' + form, source, expected_exit) if oracle else None
    families = [('c', normal)] if args.prepare_c_oracle else [('llvm', llvm), ('c', normal)]
    for family, compiler in families:
        label = family + '-' + form
        if family == 'c' and cached is not None:
            record = cached
            binary = Path(record['elf_path'])
            assert not any(key.startswith('user.l400.') for key in os.listxattr(binary))
            run = subprocess.run([str(binary)], env=env, capture_output=True, timeout=10)
            assert run.returncode == expected_exit and run.stderr == b'', run
            record.update(compile_reused=True, elf_exit=run.returncode, observed_stdout=run.stdout.decode('utf-8'))
            (evidence / (label + '.replay.stdout')).write_bytes(run.stdout)
            (evidence / (label + '.replay.stderr')).write_bytes(run.stderr)
            results.append(record)
        else:
            record = compile_case(label, compiler, source, True, expected_exit=expected_exit)
        banner = ('[L400 SNDPGMMSG] [clc] Ejecutando programa CL compilado desde '
                  + record['source_path'] + '\n') if family == 'c' else ''
        assert record['observed_stdout'] == banner + expected, record
        record['existing_c_compiler_banner'] = banner
        record['observed_user_messages'] = record['observed_stdout'][len(banner):]


def compare_messages(form, source, messages):
    if args.compact_native:
        parity_programs.append((source, messages))
    else:
        check_messages(form, source, messages)


def prepared_oracle():
    assert sha(runtime) == runtime_hash
    prepared = dict(result='C_ORACLE_PREPARED', oracle_version=1, identity=identity, cases=results)
    (evidence / 'c-oracle.json').write_text(json.dumps(prepared, ensure_ascii=False, indent=2) + '\n')
    print(f'PASS: prepared C oracle; {len(results)} native executions; no LLVM result claimed.')
    raise SystemExit(0)


if args.suite in ['cpf', 'return', 'if', 'handler', 'nested', 'block', 'logical']:
    fixture_name = {'cpf': 'cpf-monmsg', 'return': 'closed-return', 'if': 'closed-if', 'handler': 'handler-if', 'nested': 'nested-if', 'block': 'block-else', 'logical': 'known-logical'}[args.suite]
    catalog_dir = Path(__file__).resolve().parents[2] / 'cl_compiler/clc/tests/fixtures' / fixture_name
    catalog = {case['id']: case for case in json.loads((catalog_dir / 'cases.json').read_text())['cases']}
    groups = [('handled', ['CM03', 'CM01', 'CM04', 'CM06', 'CM07', 'CM09', 'CM10']),
              ('program-fallback', ['CM05']), ('unhandled', ['CM02']), ('handler-failure', ['CM08'])]
    if args.suite in ['return', 'if', 'handler', 'nested', 'block', 'logical']:
        groups = [(name.lower(), [name]) for name in catalog]
    for form, case_ids in groups:
        lines, expected = ['PGM'], []
        for case_id in case_ids:
            case = catalog[case_id]
            source = (catalog_dir / case['source_file']).read_text()
            assert set(re.findall(r'&[A-Z0-9_]+', source)) <= {'&A'}
            commands = source.replace('&A', '&' + case_id).splitlines()
            assert commands[0] == 'PGM' and commands[-1] == 'ENDPGM'
            lines.extend(commands[1:-1])
            expected.extend(case['expected']['user_messages'])
        lines.append('ENDPGM')
        check_messages(form, '\n'.join(lines) + '\n', expected, catalog[case_ids[-1]]['expected']['exit'])
    if args.prepare_c_oracle:
        prepared_oracle()
    negative_sources = [
        ('unsupported-handler', (catalog_dir / 'CM11.clp').read_text()),
        ('unsupported-unreached-handler', "PGM\nMONMSG MSGID(CPF0006) EXEC(CALL PGM(QGPL/NEVER))\nENDPGM\n"),
        ('duplicate-id', "PGM\nMONMSG MSGID(CPF0006) MSGID(CPF0000)\nENDPGM\n"),
        ('unknown-monitor-keyword', "PGM\nMONMSG MSGID(CPF0006) OTHER('not ignored')\nENDPGM\n"),
        ('invalid-id', "PGM\nMONMSG MSGID(NOTCPF)\nENDPGM\n"),
    ] if args.suite == 'cpf' else [
        ('return-operand', "PGM\nRETURN 0\nENDPGM\n"),
        ('return-value', "PGM\nRETURN RTNVAL(0)\nENDPGM\n"),
        ('return-handler-operand', "PGM\nMONMSG MSGID(CPF0006) EXEC(RETURN 0)\nENDPGM\n"),
        ('unsupported-after-return', "PGM\nRETURN\nCALL PGM(QGPL/NEVER)\nENDPGM\n"),
        ('unsupported-unreached-handler', "PGM\nRETURN\nMONMSG MSGID(CPF0006) EXEC(CALL PGM(QGPL/NEVER))\nENDPGM\n"),
        ('unsupported-composed-if-return', "PGM\nIF COND(1 *EQ 1 *AND 1.0 *EQ 1) THEN(RETURN)\nENDPGM\n"),
    ]
    if args.suite == 'if':
        negative_sources = [
            ('dynamic-condition', "PGM\nDCL VAR(&A) TYPE(*CHAR) VALUE('1')\nIF COND(&A *EQ 1) THEN(RETURN)\nENDPGM\n"),
            ('decimal-condition', "PGM\nIF COND(1.0 *EQ 1) THEN(RETURN)\nENDPGM\n"),
            ('large-condition', "PGM\nIF COND(1000000000000000 *EQ 0) THEN(RETURN)\nENDPGM\n"),
            ('unsupported-false-child', "PGM\nIF COND(0 *EQ 1) THEN(CALL PGM(QGPL/NEVER))\nENDPGM\n"),
            ('nested-composed-if', "PGM\nIF COND(1 *EQ 1) THEN(IF COND(1 *EQ 1 *AND 1.0 *EQ 1) THEN(RETURN))\nENDPGM\n"),
            ('dynamic-block-if', "PGM\nDCL VAR(&A) TYPE(*CHAR) VALUE('1')\nIF COND(&A *EQ 1) THEN(DO)\nRETURN\nENDDO\nENDPGM\n"),
            ('handler-composed-if', "PGM\nMONMSG MSGID(CPF0006) EXEC(IF COND(1 *EQ 1 *AND 1.0 *EQ 1) THEN(RETURN))\nENDPGM\n"),
            ('unreachable-dynamic-if', "PGM\nDCL VAR(&A) TYPE(*CHAR) VALUE('1')\nRETURN\nIF COND(&A *EQ 1) THEN(RETURN)\nENDPGM\n"),
        ]
    if args.suite == 'handler':
        negative_sources = [
            ('nested-composed-if', "PGM\nMONMSG MSGID(CPF0006) EXEC(IF COND(1 *EQ 1) THEN(IF COND(1 *EQ 1 *AND 1.0 *EQ 1) THEN(RETURN)))\nENDPGM\n"),
            ('hidden-call', "PGM\nMONMSG MSGID(CPF0006) EXEC(IF COND(0 *EQ 1) THEN(CALL PGM(QGPL/NEVER)))\nENDPGM\n"),
            ('dynamic-if', "PGM\nDCL VAR(&A) TYPE(*CHAR) VALUE('1')\nMONMSG MSGID(CPF0006) EXEC(IF COND(&A *EQ 1) THEN(RETURN))\nENDPGM\n"),
            ('unknown-child', "PGM\nMONMSG MSGID(CPF0006) EXEC(IF COND(0 *EQ 1) THEN(SNDPGMMSG MSG('x') OTHER(1)))\nENDPGM\n"),
            ('invalid-return', "PGM\nMONMSG MSGID(CPF0006) EXEC(IF COND(0 *EQ 1) THEN(RETURN 0))\nENDPGM\n"),
            ('invalid-integer', "PGM\nMONMSG MSGID(CPF0006) EXEC(IF COND(1.0 *EQ 1) THEN(RETURN))\nENDPGM\n"),
        ]
    if args.suite == 'nested':
        def nested_if(depth, leaf):
            for _ in range(depth):
                leaf = 'IF COND(1 *EQ 1) THEN(' + leaf + ')'
            return leaf
        negative_sources = [
            ('hidden-call', "PGM\nIF COND(0 *EQ 1) THEN(IF COND(1 *EQ 1) THEN(CALL PGM(QGPL/NEVER)))\nENDPGM\n"),
            ('dynamic-nested', "PGM\nDCL VAR(&A) TYPE(*CHAR) VALUE('1')\nIF COND(1 *EQ 1) THEN(IF COND(&A *EQ 1) THEN(RETURN))\nENDPGM\n"),
            ('block-nested', "PGM\nIF COND(1 *EQ 1) THEN(IF COND(1 *EQ 1) THEN(DO))\nENDPGM\n"),
            ('depth33', 'PGM\n' + nested_if(33, 'RETURN') + '\nENDPGM\n'),
            ('handler-depth32', 'PGM\nMONMSG MSGID(CPF0006) EXEC(' + nested_if(32, 'RETURN') + ')\nENDPGM\n'),
            ('invalid-return', "PGM\nIF COND(1 *EQ 1) THEN(IF COND(1 *EQ 1) THEN(RETURN 0))\nENDPGM\n"),
            ('decimal-nested', "PGM\nIF COND(1 *EQ 1) THEN(IF COND(1.0 *EQ 1) THEN(RETURN))\nENDPGM\n"),
            ('escape-nested', "PGM\nIF COND(0 *EQ 1) THEN(IF COND(1 *EQ 1) THEN(SNDPGMMSG MSG('x') MSGTYPE(*ESCAPE)))\nENDPGM\n"),
        ]
    if args.suite == 'block':
        negative_sources = [
            ('false-call', "PGM\nIF COND(0 *EQ 1) THEN(DO)\nCALL PGM(QGPL/NEVER)\nENDDO\nENDPGM\n"),
            ('false-else-call', "PGM\nIF COND(1 *EQ 1) THEN(DO)\nRETURN\nELSE\nCALL PGM(QGPL/NEVER)\nENDDO\nENDPGM\n"),
            ('dynamic-block', "PGM\nDCL VAR(&A) TYPE(*CHAR) VALUE('1')\nIF COND(&A *EQ 1) THEN(DO)\nRETURN\nENDDO\nENDPGM\n"),
            ('composed-block', "PGM\nIF COND(1 *EQ 1 *AND 1.0 *EQ 1) THEN(DO)\nRETURN\nENDDO\nENDPGM\n"),
            ('while-block', "PGM\nDOWHILE COND(0 *EQ 1)\nRETURN\nENDDO\nENDPGM\n"),
            ('block-keyword', "PGM\nIF COND(1 *EQ 1) THEN(DO) OTHER(1)\nRETURN\nENDDO\nENDPGM\n"),
        ]
    if args.suite == 'logical':
        negative_sources = [
            ('and-hidden-variable', "PGM\nDCL VAR(&A) TYPE(*CHAR) VALUE('1')\nIF COND(1 *EQ 0 *AND &A *EQ 1) THEN(RETURN)\nENDPGM\n"),
            ('or-hidden-variable', "PGM\nDCL VAR(&A) TYPE(*CHAR) VALUE('1')\nIF COND(1 *EQ 1 *OR &A *EQ 1) THEN(RETURN)\nENDPGM\n"),
            ('and-hidden-wide', "PGM\nIF COND(1 *EQ 0 *AND 1000000000000000 *EQ 1) THEN(RETURN)\nENDPGM\n"),
            ('or-hidden-decimal', "PGM\nIF COND(1 *EQ 1 *OR 1.0 *EQ 1) THEN(RETURN)\nENDPGM\n"),
            ('false-hidden-call', "PGM\nIF COND(1 *EQ 0 *AND 1 *EQ 1) THEN(CALL PGM(QGPL/NEVER))\nENDPGM\n"),
            ('unary33', 'PGM\nIF COND(' + '*NOT ' * 33 + '1 *EQ 1) THEN(RETURN)\nENDPGM\n'),
            ('leaves65', 'PGM\nIF COND(' + ' *AND '.join(['1 *EQ 1'] * 65) + ') THEN(RETURN)\nENDPGM\n'),
            ('bare-logical', "PGM\nDCL VAR(&A) TYPE(*LGL) VALUE(1)\nIF COND(&A *OR 1 *EQ 1) THEN(RETURN)\nENDPGM\n"),
            ('invalid-return', "PGM\nIF COND(1 *EQ 1 *OR 0 *EQ 1) THEN(RETURN 0)\nENDPGM\n"),
            ('unknown-keyword', "PGM\nIF COND(1 *EQ 1 *OR 0 *EQ 1) THEN(RETURN) OTHER(1)\nENDPGM\n"),
            ('hidden-after-return', "PGM\nRETURN\nIF COND(1 *EQ 0 *AND 1 *EQ 1) THEN(CALL PGM(QGPL/NEVER))\nENDPGM\n"),
        ]
    for label, source in negative_sources:
        compile_case('llvm-reject-' + label, llvm, source, False)
    if args.suite in ['return', 'if', 'handler', 'nested', 'block', 'logical']:
        compile_case('llvm-reject-return-module', llvm, (catalog_dir / ({'return': 'R01.clp', 'if': 'I01.clp', 'handler': 'H01.clp', 'nested': 'N01.clp', 'block': 'B01.clp', 'logical': 'G01.clp'}[args.suite])).read_text(), False,
                     ('--module', '--entry', 'L400CL_RETURN_EXCLUDED'))
    sentinel = fixture / 'keep-existing'
    sentinel.write_bytes(b'existing-output-preserved')
    attempted = subprocess.run([str(llvm), '--input', str(catalog_dir / ({'cpf': 'CM02.clp', 'return': 'R04.clp', 'if': 'I04.clp', 'handler': 'H04.clp', 'nested': 'N02.clp', 'block': 'B02.clp', 'logical': 'G02.clp'}[args.suite])), '--output', str(sentinel)],
                               env=env, capture_output=True, timeout=10)
    assert attempted.returncode != 0 and b'Output already exists' in attempted.stderr
    assert sentinel.read_bytes() == b'existing-output-preserved'
    assert not list(fixture.glob('.clc-*'))
    results.append(dict(case='existing-output-policy', compile_exit=attempted.returncode,
                        existing_output_preserved=True, stderr_sha256=hashlib.sha256(attempted.stderr).hexdigest()))
    assert sha(runtime) == runtime_hash
    report = dict(result={'cpf': 'PASS_BOUNDED_CLOSED_CHAR_CPF_MONMSG_C_PARITY', 'return': 'PASS_CLOSED_PGM_RETURN_C_PARITY', 'if': 'PASS_CLOSED_INLINE_INTEGER_IF_C_PARITY', 'handler': 'PASS_CLOSED_CONDITIONAL_MONMSG_C_PARITY', 'nested': 'PASS_CLOSED_NESTED_IF_C_PARITY', 'block': 'PASS_CLOSED_BLOCK_ELSE_C_PARITY', 'logical': 'PASS_CLOSED_INTEGER_LOGICAL_C_PARITY'}[args.suite], identity=identity,
                  native_executions=sum('elf_exit' in case for case in results),
                  negative_cli_cases=sum('elf_exit' not in case for case in results),
                  reused_c_compilations=sum(case.get('compile_reused', False) for case in results),
                  expected_source_cases=10 if args.suite == 'cpf' else len(catalog), groups=len(groups), cases=results,
                  catalog_publication=False, installed_CALL=False)
    (evidence / ({'cpf': 'cpf-consumer.json', 'return': 'return-consumer.json', 'if': 'if-consumer.json', 'handler': 'handler-consumer.json', 'nested': 'nested-consumer.json', 'block': 'block-consumer.json', 'logical': 'logical-consumer.json'}[args.suite])).write_text(json.dumps(report, ensure_ascii=False, indent=2) + '\n')
    print(f"PASS:{report['expected_source_cases']} source cases in{len(groups)} bounded programs,{report['native_executions']} fresh native executions,{report['negative_cli_cases']} CLI exclusions; C artifacts replayed by exact identity.")
    raise SystemExit(0)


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
    compare_messages(form, source, messages)
closed_source = "PGM\nSNDPGMMSG MSG(&LATER)\nDCL VAR(&A) TYPE(*CHAR) VALUE('first')\nSNDPGMMSG MSG(&A)\nDCL VAR(&LATER) TYPE(*CHAR) VALUE('late')\nSNDPGMMSG &LATER\nDCL VAR(&EMPTY) TYPE(*CHAR)\nSNDPGMMSG MSG(&EMPTY)\nENDPGM\n"
compare_messages('closed-char', closed_source, ['', 'first', 'late', ''])
edge = 'é' * 511 + 'X'
edge_source = "PGM\nDCL VAR(&EDGE) TYPE(*CHAR) VALUE('" + edge + "')\nSNDPGMMSG MSG(&EDGE)\nDCL VAR(&SPACES) TYPE(*CHAR) VALUE(' A ')\nSNDPGMMSG &SPACES\nENDPGM\n"
compare_messages('closed-char-edge', edge_source, [edge, ' A '])
change_source = "PGM\nCHGVAR VAR(&CHANGED) VALUE('before')\nSNDPGMMSG MSG(&CHANGED)\nDCL VAR(&CHANGED) TYPE(*CHAR) VALUE('init')\nSNDPGMMSG &CHANGED\nCHGVAR VAL(' after ') VAR(&CHANGED)\nSNDPGMMSG MSG(&CHANGED)\nCHGVAR VAR(&CHANGED)\nSNDPGMMSG &CHANGED\nCHGVAR VAR(&CHANGED) VALUE('')\nSNDPGMMSG MSG(&CHANGED)\nENDPGM\n"
compare_messages('literal-change', change_source, ['before', 'init', ' after ', '', ''])
change_edge_source = "PGM\nDCL VAR(&CHGEDGE) TYPE(*CHAR) VALUE('first')\nCHGVAR VAR(&CHGEDGE) VALUE('" + edge + "')\nSNDPGMMSG &CHGEDGE\nENDPGM\n"
compare_messages('literal-change-edge', change_edge_source, [edge])
copy_source = "PGM\nDCL VAR(&COPTO) TYPE(*CHAR) VALUE(&COPFROM)\nSNDPGMMSG &COPTO\nDCL VAR(&COPFROM) TYPE(*CHAR) VALUE('first')\nCHGVAR VAR(&COPTO) VAL(&COPFROM)\nCHGVAR VAR(&COPFROM) VALUE('second')\nSNDPGMMSG &COPTO\nDCL VAR(&COPSAVED) TYPE(*CHAR) VALUE(&COPFROM)\nSNDPGMMSG &COPSAVED\nCHGVAR VAR(&COPTO) VALUE(&COPTO)\nSNDPGMMSG &COPTO\nENDPGM\n"
compare_messages('known-char-copy', copy_source, ['', 'first', 'second', 'first'])
typed_text = 'é' * 1000
typed_source = "PGM\nDCL VAR(&TCWIDE) TYPE(*CHAR) LEN(2000) VALUE('AB')\nDCL VAR(&TCNAR) TYPE(*CHAR) LEN('02') VALUE(&TCWIDE)\nSNDPGMMSG &TCNAR\nCHGVAR VAR(&TCNAR) VALUE('é')\nSNDPGMMSG &TCNAR\nCHGVAR VAR(&TCWIDE) VALUE('" + typed_text + "')\nDCL VAR(&TCBIG) TYPE(*CHAR) LEN(2000) VALUE(&TCWIDE)\nSNDPGMMSG &TCBIG\nDCL VAR(&TCEMPTY) TYPE(*CHAR) LEN(1)\nSNDPGMMSG &TCEMPTY\nCHGVAR VAR(&TCNAR)\nSNDPGMMSG &TCNAR\nENDPGM\n"
compare_messages('known-char-length', typed_source, ['AB', 'é', typed_text, '', ''])
if args.compact_native:
    combined_lines, combined_messages = ['PGM'], []
    for source, expected in parity_programs:
        lines = source.splitlines()
        assert lines[0] == 'PGM' and lines[-1] == 'ENDPGM'
        combined_lines.extend(lines[1:-1])
        combined_messages.extend(expected)
    combined_lines.append('ENDPGM')
    check_messages('compact', '\n'.join(combined_lines) + '\n', combined_messages)
if args.prepare_c_oracle:
    prepared_oracle()
empty = compile_case('llvm-empty', llvm, 'PGM\nENDPGM\n', True)
assert empty['observed_stdout'] == ''
for label, unsupported in [
    ('call', "SNDPGMMSG MSG('first')\nCALL PGM(QGPL/NEVER)"),
    ('escape', "SNDPGMMSG MSG('text') MSGTYPE(*ESCAPE)"),
    ('inquiry', "SNDPGMMSG MSG('text') MSGTYPE(*INQ)"),
    ('message-file', "SNDPGMMSG MSG('text') MSGF(QGPL/NEVER) MSGID(CPF9898)"),
    ('operator-queue', "SNDPGMMSG MSG('text') TOMSGQ(QSYSOPR)"),
    ('variable', "DCL VAR(&TEXT)\nSNDPGMMSG MSG(&TEXT)"),
    ('composed-block-control', "IF COND(1 *EQ 1 *AND 1.0 *EQ 1) THEN(DO)\nSNDPGMMSG MSG('text')\nENDDO"),
    ('duplicate-message', "SNDPGMMSG MSG('first') MSG('second')"),
    ('duplicate-info', "SNDPGMMSG MSG('text') MSGTYPE(*INFO) MSGTYPE(*INFO)"),
    ('positional-mixed', "SNDPGMMSG 'text' MSGTYPE(*INFO)"),
    ('positional-many', "SNDPGMMSG 'first' 'second'"),
    ('positional-dynamic', "SNDPGMMSG &TEXT"),
    ('positional-unquoted', "SNDPGMMSG TEXT"),
    ('nul', "SNDPGMMSG MSG('a\0b')"),
    ('change-unknown-source', "DCL VAR(&A) TYPE(*CHAR) VALUE('first')\nCHGVAR VAR(&A) VALUE(&MISSING)"),
    ('change-expression', "DCL VAR(&A) TYPE(*CHAR)\nCHGVAR VAR(&A) VALUE(1 + 2)"),
    ('change-unquoted', "DCL VAR(&A) TYPE(*CHAR)\nCHGVAR VAR(&A) VALUE(TEXT)"),
    ('change-both-aliases', "DCL VAR(&A) TYPE(*CHAR)\nCHGVAR VAR(&A) VALUE('first') VAL('other')"),
    ('change-duplicate-value', "DCL VAR(&A) TYPE(*CHAR)\nCHGVAR VAR(&A) VALUE('first') VALUE('other')"),
    ('change-unknown-target', "DCL VAR(&A) TYPE(*CHAR)\nCHGVAR VAR(&MISSING) VALUE('other')"),
    ('closed-char-expression', "DCL VAR(&A) TYPE(*CHAR) VALUE(1 + 2)"),
    ('closed-char-numeric', "DCL VAR(&A) TYPE(*DEC) VALUE('1')\nSNDPGMMSG MSG(&A)"),
    ('char-length-zero', "DCL VAR(&A) TYPE(*CHAR) LEN(0)"),
    ('char-length-too-large', "DCL VAR(&A) TYPE(*CHAR) LEN(2001)"),
    ('char-length-dynamic', "DCL VAR(&SIZE) TYPE(*CHAR) VALUE('2')\nDCL VAR(&A) TYPE(*CHAR) LEN(&SIZE)"),
    ('char-length-duplicate', "DCL VAR(&A) TYPE(*CHAR) LEN(2) LEN(4)"),
    ('closed-char-dynamic-control', "DCL VAR(&A) TYPE(*CHAR) VALUE('first')\nIF COND(&A *EQ 'first') THEN(SNDPGMMSG MSG(&A))"),
]:
    compile_case('llvm-reject-' + label, llvm, 'PGM\n' + unsupported + '\nENDPGM\n', False)
compile_case('llvm-reject-module', llvm, source, False, ('--module', '--entry', 'L400CL_NO_MODULE'))
compile_case('llvm-reject-closed-char-input', llvm,
             'PGM PARM(&A)\nDCL VAR(&A) TYPE(*CHAR)\nSNDPGMMSG MSG(&A)\nENDPGM\n', False)
assert sha(runtime) == runtime_hash
report = dict(result='PASS_REAL_RUNTIME_LITERAL_INFO_USER_MESSAGES_C_PARITY_WITH_EXISTING_C_BANNER',
              compiler_sources='Operator-supplied qualified compiler binaries, identified by SHA256',
              runtime_archive_sha256=sha(runtime), runtime_archive_bytes=runtime.stat().st_size,
              positive_native_executions=sum('elf_exit' in case for case in results),
              negative_cli_cases=sum('elf_exit' not in case for case in results),
              compact_native=args.compact_native, parity_programs=8, messages=messages,
              identity=identity, reused_c_compilations=sum(case.get('compile_reused', False) for case in results),
              capacity_source_rejections_moved_to_runtime_cpf=['change-overflow', 'closed-char-bounds', 'closed-char-capacity', 'char-length-utf8-overflow', 'char-init-copy-overflow', 'char-change-copy-overflow', 'char-legacy-copy-overflow'],
              catalog_publication=False, installed_CALL=False, cases=results)
(evidence / 'literal-consumer.json').write_text(json.dumps(report, ensure_ascii=False, indent=2) + '\n')
print(f"PASS: real runtime, known-character C/LLVM user-message parity and byte boundaries; C banner checked separately; {report['negative_cli_cases']} unsupported cases rejected.")
