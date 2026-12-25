#!/usr/bin/env python3
"""Real own-UID CRTCMOD and explicit catalog static binding, not full ILE/installed QA."""
import argparse
from concurrent.futures import ThreadPoolExecutor
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile
import time
from command_schema import command_schema, stale_command_schema
from local_runtime_fixture import PrivateRuntime


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def attributes(path):
    return {k: os.getxattr(path, k) for k in os.listxattr(path)}


def manifest(path):
    return dict(line.split('=', 1) for line in os.getxattr(path, 'user.l400.toolchain.manifest').decode().splitlines())


MAIN = '#include <stdio.h>\nextern int answer(void),other(void);int main(void){printf("MODULE-VALUE=%d\\n",answer()+other());return 0;}\n'


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--bin-dir', required=True, type=Path)
    parser.add_argument('--evidence', required=True, type=Path)
    args = parser.parse_args()
    if args.evidence.exists():
        parser.error('Preserve existing evidence')
    binaries = args.bin_dir.resolve()
    report = {'result': 'FAIL', 'scope': 'Actual own-UID source/C compiler/worker/runtime/CLI/CL/C callers, catalog modules/static program binding/replacement/restart/listing. Own-UID private synthetic metadata mutations and deterministic actual compiler pauses explicitly labelled; no foreignUID/current PG/installed kernel/ARM64/full/ISO/Oracle/powerloss/ILE closure, new infrastructure/install/host/security/credential/container/network effects.', 'checks': [], 'commands': [], 'binaries_sha256': {n: digest(binaries / n) for n in ['l400-runtime', 'l400cmd', 'c400c', 'clc', 'libl400.a']}}
    runtime = None

    def check(label, good):
        report['checks'].append({'label': label, 'status': 'PASS' if good else 'FAIL'})
        print(('PASS ' if good else 'FAIL ') + label, flush=True)
        if not good:
            raise AssertionError(label)

    try:
        with PrivateRuntime(binaries) as runtime:
            call = runtime.call
            call('CRTSRCPF', 'FILE(QGPL/MSRC)')
            members = set()

            def source(name, content):
                if name not in members:
                    call('ADDPFM', 'FILE(QGPL/MSRC)', f'MBR({name})', 'SRCTYPE(C)')
                    members.add(name)
                version = call('L400SRC', 'OP(READ)', 'FILE(QGPL/MSRC)', f'MBR({name})')['tables'][0]['rows'][0][1]
                quoted = "'" + content.replace("'", "''") + "'"
                call('L400SRC', 'OP(WRITE)', 'FILE(QGPL/MSRC)', f'MBR({name})', f'CONTENT({quoted})', f'REVISION({version})')

            def module(name, member, *extra, success=True):
                return call('CRTCMOD', f'MODULE(QGPL/{name})', 'SRCFILE(QGPL/MSRC)', f'SRCMBR({member})', *extra, success=success)

            def program(name, *extra, success=True, member='MAIN', modules='QGPL/ANSWER QGPL/OTHER'):
                return call('CRTPGM', f'PGM(QGPL/{name})', 'SRCFILE(QGPL/MSRC)', f'SRCMBR({member})', f'MODULE({modules})', *extra, success=success)

            def value(name, expected):
                return f'MODULE-VALUE={expected}' in call('CALL', f'PGM(QGPL/{name})')['message']

            params = runtime.metadata('CRTCMOD'); pgm_params = runtime.metadata('CRTPGM')
            check('current schema catalogs CRTCMOD required MODULE and optional CRTPGM dependencies', os.getxattr(runtime.root / 'QSYS/CRTCMOD', 'user.l400.cmd.schema') == command_schema() and [p['PARAMETER'] for p in params][:3] == ['MODULE', 'SRCFILE', 'SRCMBR'] and not any(p['PARAMETER'] == 'PGM' for p in params) and any(p['PARAMETER'] == 'MODULE' and p['REQUIRED'] == 'false' and p['DEFAULT'] == '' for p in pgm_params))
            source('VALUE', '#define VALUE 40\n'); source('ANSWER', '#include "VALUE"\nint answer(void){return VALUE;}\n'); source('OTHER', 'int other(void){return 2;}\n'); source('MAIN', MAIN)
            prompted = runtime.prompted('CRTCMOD', MODULE='QGPL/ANSWER', SRCFILE='QGPL/MSRC', SRCMBR='ANSWER', INCSRCFILE='QGPL/MSRC', INCSRCMBR='VALUE')
            call('CRTCMOD', *prompted); module('OTHER', 'OTHER')
            a = runtime.root / 'QGPL/ANSWER'; b = runtime.root / 'QGPL/OTHER'; am = manifest(a)
            check('actual prompted C module/header compile catalogs nonexec bytes/source fingerprints', os.getxattr(a, 'user.l400.objtype') == b'*MODULE' and os.getxattr(a, 'user.l400.objattr') == b'C' and a.stat().st_mode & 0o777 == 0o600 and am.get('checksum') == digest(a) and am.get('input_count') == '2' and am.get('input_0_sha256') == hashlib.sha256('#include "VALUE"\nint answer(void){return VALUE;}\n'.encode()).hexdigest() and am.get('input_1_sha256') == hashlib.sha256(b'#define VALUE 40\n').hexdigest())
            pgm_arguments = runtime.prompted('CRTPGM', PGM='QGPL/BOUND', SRCFILE='QGPL/MSRC', SRCMBR='MAIN', MODULE='QGPL/ANSWER QGPL/OTHER')
            call('CRTPGM', *pgm_arguments); program('ORIGINAL')
            p = runtime.root / 'QGPL/BOUND'; pm = manifest(p)
            check('actual prompted static C program executes both modules and records logical IDs/bytes/main', value('BOUND', 42) and pm.get('module_count') == '2' and pm.get('binding_mode') == 'static' and pm.get('module_0_object') == 'QGPL/ANSWER' and pm.get('module_0_id') == os.getxattr(a, 'user.l400.id').decode() and pm.get('module_0_sha256') == digest(a) and pm.get('module_1_id') == os.getxattr(b, 'user.l400.id').decode() and pm.get('module_1_sha256') == digest(b) and pm.get('input_count') == '1' and pm.get('input_0_sha256') == hashlib.sha256(MAIN.encode()).hexdigest() and '/tmp/' not in str(pm))
            rejected = call('CALL', 'PGM(QGPL/ANSWER)', success=False)
            check('catalog module cannot be called as a program', rejected['code'] == 'CPF0001' and rejected['message'] == 'Not Found: QGPL/ANSWER *PGM' and a.stat().st_mode & 0o111 == 0)
            source('BROKEN', 'int invalid( {\n'); before = a.read_bytes(); old_attrs = attributes(a)
            module('ANSWER', 'BROKEN', 'REPLACE(*YES)', success=False)
            check('actual failed module rebuild preserves old ELF identity owner grants manifest', a.read_bytes() == before and attributes(a) == old_attrs and value('BOUND', 42))
            source('VALUE', '#define VALUE 50\n')
            module('ANSWER', 'ANSWER', 'REPLACE(*YES)', 'INCSRCFILE(QGPL/MSRC)', 'INCSRCMBR(VALUE)')
            check('actual successful module replacement preserves identity grants and old static behavior', a.read_bytes() != before and all(os.getxattr(a, k) == old_attrs[k] for k in ['user.l400.id', 'user.l400.owner', 'user.l400.owner_uid', 'user.l400.auth', 'user.l400.auth.manifest']) and value('BOUND', 42) and value('ORIGINAL', 42))
            old_program = p.read_bytes(); old_program_attrs = attributes(p)
            source('UNRESOLVED', 'extern int missing(void);int main(void){return missing();}\n')
            program('BOUND', 'REPLACE(*YES)', member='UNRESOLVED', success=False)
            check('actual bound program link failure preserves usable previous program and metadata', p.read_bytes() == old_program and attributes(p) == old_program_attrs and value('BOUND', 42))
            program('BOUND', 'REPLACE(*YES)')
            check('explicit bound rebuild captures new module bytes while earlier generation remains usable', value('BOUND', 52) and value('ORIGINAL', 42) and manifest(p)['module_0_sha256'] == digest(a) and os.getxattr(p, 'user.l400.id') == old_program_attrs['user.l400.id'])
            for label, fields in [('unqualified', 'ANSWER'), ('wildcard', 'QGPL/*'), ('duplicate', 'QGPL/ANSWER qgpl/answer'), ('missing', 'QGPL/ABSENT'), ('program-type', 'QGPL/BOUND'), ('count', ' '.join(['QGPL/ANSWER'] * 9))]:
                target = runtime.root / 'QGPL/REJECTED'; result = program('REJECTED', modules=fields, success=False)
                check('invalid catalog dependency ' + label + ' rejected before publication', result['code'] != 'CPF0000' and not target.exists())
            before = a.read_bytes(); original_attrs = attributes(a)
            for label, key, changed in [('checksum', 'user.l400.toolchain.manifest', b'manifest_version=1\ntoolchain=c400c\nchecksum=wrong\n'), ('missing-id', 'user.l400.id', b''), ('authority-metadata', 'user.l400.owner_uid', b'4294967294')]:
                os.setxattr(a, key, changed)
                if label == 'authority-metadata':
                    os.setxattr(a, 'user.l400.owner', b'SYNTHETICOWNER')
                try:
                    result = program('REJECTED', success=False)
                    check('own-UID synthetic catalog ' + label + ' denied before publication', result['code'] != 'CPF0000' and not (runtime.root / 'QGPL/REJECTED').exists() and a.read_bytes() == before)
                finally:
                    for name, data in original_attrs.items():
                        os.setxattr(a, name, data)
            call('CPYOBJ', 'OBJ(QGPL/ANSWER)', 'TOOBJ(QGPL/COPYMOD)')
            copied = runtime.root / 'QGPL/COPYMOD'
            check('actual CPYOBJ module preserves constructor bytes and creates new identity without executable bits', copied.read_bytes() == a.read_bytes() and os.getxattr(copied, 'user.l400.objtype') == b'*MODULE' and os.getxattr(copied, 'user.l400.id') != os.getxattr(a, 'user.l400.id') and copied.stat().st_mode & 0o777 == 0o600 and manifest(copied)['checksum'] == digest(copied))
            call('RNMOBJ', 'OBJ(QGPL/ANSWER)', 'NEWNAME(RENAMED)')
            check('actual module rename does not adopt or invalidate already static programs', value('BOUND', 52) and value('ORIGINAL', 42) and not a.exists())
            old_bytes = p.read_bytes(); old_attrs = attributes(p)
            program('BOUND', 'REPLACE(*YES)', success=False)
            check('stale logical module name blocks rebuild while preserving existing program', p.read_bytes() == old_bytes and attributes(p) == old_attrs and value('BOUND', 52))
            call('RNMOBJ', 'OBJ(QGPL/RENAMED)', 'NEWNAME(ANSWER)')
            mismatch = call('CRTCLPGM', 'PGM(QGPL/WRONG)', 'SRCFILE(QGPL/MSRC)', 'SRCMBR(MAIN)', 'MODULE(QGPL/ANSWER)', success=False)
            check('CL compiler rejects C module keyword rather than silently ignoring it', 'only to CRTPGM or CRTCBLPGM' in mismatch['message'] and not (runtime.root / 'QGPL/WRONG').exists())
            call('CRTCMOD', 'MODULE(QGPL/WRONG)', 'PGM(QGPL/IGNORED)', 'SRCFILE(QGPL/MSRC)', 'SRCMBR(OTHER)', success=False)
            check('CRTCMOD rejects ambiguous PGM destination', not (runtime.root / 'QGPL/WRONG').exists() and not (runtime.root / 'QGPL/IGNORED').exists())
            cmd = runtime.root / 'QSYS/CRTCMOD'
            with stale_command_schema(cmd, b'75'):
                result = module('WRONG', 'OTHER', success=False)
                check('stale compiled command schema denies new module without repairing metadata', result['code'] != 'CPF0000' and os.getxattr(cmd, 'user.l400.cmd.schema') == b'75' and not (runtime.root / 'QGPL/WRONG').exists())
            listing = module('LISTMOD', 'OTHER', 'OUTPUT(*PRINT)', 'OUTQ(QUSRSYS/QPRINT)')
            match = re.search(r'Compiler listing: SPLF\((\d+)\)', listing['message'])
            row = call('DSPSPLF', f'SPLF({match.group(1)})')['tables'][0]['rows'][0] if match else []
            text = '\n'.join(str(x) for x in row)
            check('actual module held compiler listing reports command source fingerprint and artifact', bool(match) and row[3] == 'Held' and hashlib.sha256(row[1].encode()).hexdigest() == row[2] and 'CRTCMOD' in text and 'ARTIFACT_READY' in text and 'input_0_sha256=' in text)
            runtime.compile_member('MODCL', 'PGM\nCRTCMOD MODULE(QGPL/FROMCL) SRCFILE(QGPL/MSRC) SRCMBR(OTHER)\nENDPGM\n')
            call('CALL', 'PGM(QGPL/MODCL)')
            check('actual compiled CL forwards CRTCMOD through existing shared job service', (runtime.root / 'QGPL/FROMCL').exists() and os.getxattr(runtime.root / 'QGPL/FROMCL', 'user.l400.objtype') == b'*MODULE')
            command = 'CRTCMOD MODULE(QGPL/FROMC) SRCFILE(QGPL/MSRC) SRCMBR(OTHER)'
            csource = 'extern unsigned int l400_command_buffer(const char*,unsigned int);int main(void){const char c[]=' + json.dumps(command) + ';return l400_command_buffer(c,sizeof(c)-1)==0?0:1;}\n'
            runtime.compile_member('MODC', csource, 'C'); call('CALL', 'PGM(QGPL/MODC)')
            check('actual C ABI caller creates catalog module without ABI additions', (runtime.root / 'QGPL/FROMC').exists() and manifest(runtime.root / 'QGPL/FROMC')['toolchain'] == 'c400c')
            cli_env = dict(runtime.env, L400_RUNTIME_SOCKET=str(runtime.endpoint)); argv = [str(binaries / 'l400cmd'), 'CRTCMOD', 'MODULE(QGPL/FROMCLI)', 'SRCFILE(QGPL/MSRC)', 'SRCMBR(OTHER)']
            done = subprocess.run(argv, env=cli_env, text=True, capture_output=True, timeout=20); report['commands'].append({'argv': argv, 'exit': done.returncode, 'stdout': done.stdout, 'stderr': done.stderr})
            check('actual l400cmd forwards new module command and successful status', done.returncode == 0 and 'CPF0000' in done.stdout and (runtime.root / 'QGPL/FROMCLI').exists())
            # Deterministic pauses in real configured producer; only private own-UID
            # metadata is changed, never a host account/security policy or runtime retry.
            runtime.stop(); tools = runtime.directory / 'producer'; tools.mkdir(); wrapper = tools / 'c400-wrapper'; flag = tools / 'pause'; marker = tools / 'entered'; release = tools / 'release'
            wrapper.write_text(f'#!{sys.executable}\nimport os,sys,time\nfrom pathlib import Path\nif Path({str(flag)!r}).exists():\n Path({str(marker)!r}).touch()\n deadline=time.monotonic()+12\n while not Path({str(release)!r}).exists():\n  if time.monotonic()>deadline:raise SystemExit(92)\n  time.sleep(.01)\nos.execv({str(binaries / "c400c")!r},[{str(binaries / "c400c")!r},*sys.argv[1:]])\n'); wrapper.chmod(0o700)
            config = json.loads(runtime.config.read_text()); config['c'] = str(wrapper); runtime.config.write_text(json.dumps(config)); runtime.start()
            program('RECHECK')
            target = runtime.root / 'QGPL/RECHECK'
            alternative_source = tools / 'alternative.c'; alternative_source.write_text('int answer(void){return 60;}\n')
            alternative = tools / 'alternative.o'
            argv = [str(binaries / 'c400c'), '--module', '--input', str(alternative_source), '--output', str(alternative)]
            done = subprocess.run(argv, env=dict(runtime.env, L400_TOOLCHAIN_ARTIFACT_ONLY='1'), text=True, capture_output=True, timeout=20)
            report['commands'].append({'argv': argv, 'exit': done.returncode, 'stdout': done.stdout, 'stderr': done.stderr})
            if done.returncode != 0:
                raise AssertionError('Actual alternative module preparation failed')
            with ThreadPoolExecutor(max_workers=1) as executor:
                for scenario in ['module-id', 'module-bytes', 'module-integrity', 'module-authority', 'target-id']:
                    original_a = attributes(a); original_a_bytes = a.read_bytes(); original_target = attributes(target); target_bytes = target.read_bytes()
                    marker.unlink(missing_ok=True); release.unlink(missing_ok=True); flag.touch()
                    future = executor.submit(program, 'RECHECK', 'REPLACE(*YES)', success=False)
                    try:
                        deadline = time.monotonic() + 12
                        while not marker.exists() and not future.done() and time.monotonic() < deadline:
                            time.sleep(.01)
                        if not marker.exists():
                            raise AssertionError('Compiler did not reach synchronized pause: ' + scenario)
                        if scenario == 'module-id':
                            os.setxattr(a, 'user.l400.id', b'synthetic-changed-id')
                        elif scenario == 'module-bytes':
                            a.write_bytes(alternative.read_bytes())
                            current = manifest(a); current['checksum'] = digest(a); current['size'] = str(a.stat().st_size)
                            os.setxattr(a, 'user.l400.toolchain.manifest', ''.join(k+'='+v+'\n' for k,v in current.items()).encode())
                        elif scenario == 'module-integrity':
                            os.setxattr(a, 'user.l400.toolchain.manifest', b'manifest_version=1\ntoolchain=c400c\nchecksum=wrong\n')
                        elif scenario == 'module-authority':
                            os.setxattr(a, 'user.l400.owner_uid', b'4294967294'); os.setxattr(a, 'user.l400.owner', b'SYNTHETICOWNER')
                        else:
                            os.setxattr(target, 'user.l400.id', b'synthetic-target-id')
                    finally:
                        release.touch(); flag.unlink(missing_ok=True)
                    try:
                        denied = future.result(timeout=25)
                        expected = dict(original_target)
                        if scenario == 'target-id':
                            expected['user.l400.id'] = b'synthetic-target-id'
                        check('actual paused compiler revalidates synthetic ' + scenario + ' before replacing target', denied['code'] != 'CPF0000' and target.read_bytes() == target_bytes and attributes(target) == expected)
                    finally:
                        if a.read_bytes() != original_a_bytes:
                            a.write_bytes(original_a_bytes)
                        for name, data in original_a.items():
                            os.setxattr(a, name, data)
                        for name, data in original_target.items():
                            os.setxattr(target, name, data)
            call('DLTOBJ', 'OBJ(QGPL/ANSWER)', 'CONFIRM(*YES)'); call('DLTOBJ', 'OBJ(QGPL/OTHER)', 'CONFIRM(*YES)')
            check('actual module deletion leaves linked old/new programs usable without dependency adoption', not a.exists() and not b.exists() and value('ORIGINAL', 42) and value('BOUND', 52) and value('RECHECK', 52))
            runtime.stop(); runtime.start()
            check('service restart preserves module type and static program generations without replay', value('ORIGINAL', 42) and value('BOUND', 52) and value('RECHECK', 52) and os.getxattr(copied, 'user.l400.objtype') == b'*MODULE' and copied.stat().st_mode & 0o111 == 0)
            report['result'] = 'PASS'
    finally:
        if runtime:
            report['operations'] = runtime.calls
            report['runtime_log'] = runtime.runtime_log
        args.evidence.parent.mkdir(parents=True, exist_ok=True)
        args.evidence.write_text(json.dumps(report, indent=2) + '\n')


if __name__ == '__main__':
    main()
