#!/usr/bin/env python3
"""Real authenticated static PGM build records, bounded schemas and own-UID negatives."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
import tempfile
import tomllib
from command_schema import command_schema, stale_command_schema
from local_runtime_fixture import PrivateRuntime


COMPILER_VERSION = tomllib.loads((Path(__file__).resolve().parents[2] / "c400_compiler/Cargo.toml").read_text())["package"]["version"]


CL = "PGM\nSNDPGMMSG MSG('CL-PAYLOAD-CANARY')\nENDPGM\n"
HEADER = 'extern unsigned int L400CL_VIEW(unsigned int,const char*const*);extern int answer(void);\n'
MAIN = '#include <stdio.h>\n#include "APIDEF"\n/* SOURCE-PAYLOAD-CANARY */\nint main(void){if(L400CL_VIEW(0,0))return 1;printf("VIEW-VALUE=%d\\n",answer());return 0;}\n'


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def attrs(path):
    return {k: os.getxattr(path, k) for k in os.listxattr(path)}


def manifest(path):
    return dict(line.split('=', 1) for line in os.getxattr(path, 'user.l400.toolchain.manifest').decode().splitlines())


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--bin-dir', required=True, type=Path)
    parser.add_argument('--evidence', required=True, type=Path)
    args = parser.parse_args()
    if args.evidence.exists():parser.error('Preserve existing evidence')
    binaries = args.bin_dir.resolve(); runtime = None
    report = {'result': 'FAIL', 'scope': 'Actual own-UID cached C/CL compilation, authenticated DSPPGM/static records/structured/text/CL/C/CLI alias, real capture and service restart. Synthetic private xattr/owner/type/path/corruption/sparse-size negatives explicitly labelled. No live dependency validity/signature/authority attestation, foreignUID/root0/full/ARM64/PG/ISO/Oracle/LLVM/container/install/host/security/access changes.', 'checks': [], 'commands': [], 'binaries_sha256': {n: digest(binaries / n) for n in ['l400-runtime', 'l400cmd', 'clc', 'c400c', 'libl400.a']}}

    def check(label, passed):
        report['checks'].append({'label': label, 'status': 'PASS' if passed else 'FAIL'}); print(('PASS ' if passed else 'FAIL ') + label, flush=True)
        if not passed:raise AssertionError(label)

    def run(argv, env):
        result = subprocess.run(list(map(str, argv)), env=env, text=True, capture_output=True, timeout=30)
        report['commands'].append({'argv': list(map(str, argv)), 'exit': result.returncode, 'stdout': result.stdout, 'stderr': result.stderr}); return result

    def rows(response, table):
        t = response['tables'][table]; return [dict(zip(t['columns'], r)) for r in t['rows']]

    try:
        with PrivateRuntime(binaries) as runtime:
            call = runtime.call; call('CRTSRCPF', 'FILE(QGPL/VSRC)'); members = set()

            def source(name, text, kind='C'):
                if name not in members:
                    call('ADDPFM', 'FILE(QGPL/VSRC)', f'MBR({name})', f'SRCTYPE({kind})'); members.add(name)
                revision = call('L400SRC', 'OP(READ)', 'FILE(QGPL/VSRC)', f'MBR({name})')['tables'][0]['rows'][0][1]
                quoted = "'" + text.replace("'", "''") + "'"; call('L400SRC', 'OP(WRITE)', 'FILE(QGPL/VSRC)', f'MBR({name})', f'CONTENT({quoted})', f'REVISION({revision})')

            def view(name='BOUND', *extra, success=True):return call('DSPPGM', f'PGM(QGPL/{name})', *extra, success=success)

            params = runtime.metadata('DSPPGM'); cmd = runtime.root / 'QSYS/DSPPGM'
            check('current schema prompt exposes explicit PGM and captured-only DETAIL default', os.getxattr(cmd, 'user.l400.cmd.schema') == command_schema() and [p['PARAMETER'] for p in params] == ['PGM', 'DETAIL'] and params[1]['DEFAULT'] == '*BINDING')
            source('CLMOD', CL, 'CLP'); source('APIDEF', HEADER); source('MAIN', MAIN); source('VALUE', '#define VALUE 42\n'); source('CMOD', '#include "VALUE"\nint answer(void){return VALUE;}\n')
            call('CRTCLMOD', 'MODULE(QGPL/CLMOD)', 'SRCFILE(QGPL/VSRC)', 'SRCMBR(CLMOD)', 'ENTRY(L400CL_VIEW)')
            call('CRTCMOD', 'MODULE(QGPL/CMOD)', 'SRCFILE(QGPL/VSRC)', 'SRCMBR(CMOD)', 'INCSRCFILE(QGPL/VSRC)', 'INCSRCMBR(VALUE)')
            call('CRTPGM', 'PGM(QGPL/BOUND)', 'SRCFILE(QGPL/VSRC)', 'SRCMBR(MAIN)', 'INCSRCFILE(QGPL/VSRC)', 'INCSRCMBR(APIDEF)', 'MODULE(QGPL/CLMOD QGPL/CMOD)')
            program = runtime.root / 'QGPL/BOUND'; saved_bytes = program.read_bytes(); saved_attrs = attrs(program); saved_cmd = attrs(cmd)
            captured = call('DSPPGM', *runtime.prompted('DSPPGM', PGM='QGPL/BOUND')); basic = rows(captured, 0)[0]; inputs = rows(captured, 1); modules = rows(captured, 2)
            check('actual mixed PGM reports current checksum/version/identity and explicitly captured scope', basic['CURRENT_SHA256'] == digest(program) and basic['OBJECT_ID'] == os.getxattr(program, 'user.l400.id').decode() and basic['TOOLCHAIN'] == 'c400c' and basic['TOOLCHAIN_VERSION'] == COMPILER_VERSION and basic['RECORD_SCOPE'] == 'STATIC_CAPTURED_NOT_RESOLVED' and basic['INPUT_COUNT'] == '2' and basic['MODULE_COUNT'] == '2')
            check('captured main and declared header show ordered logical refs IDs and exact SHA without source payload', [r['SOURCE'] for r in inputs] == ['QGPL/VSRC(MAIN)', 'QGPL/VSRC(APIDEF)'] and inputs[0]['SOURCE_SHA256'] == hashlib.sha256(MAIN.encode()).hexdigest() and inputs[1]['SOURCE_SHA256'] == hashlib.sha256(HEADER.encode()).hexdigest() and all(r['FILE_ID'] == os.getxattr(runtime.root / 'QGPL/VSRC', 'user.l400.id').decode() for r in inputs) and 'SOURCE-PAYLOAD-CANARY' not in json.dumps(captured) and 'CL-PAYLOAD-CANARY' not in json.dumps(captured))
            check('captured C/CL module rows preserve order IDs bytes and CL entry descriptor SHA', [r['OBJECT'] for r in modules] == ['QGPL/CLMOD', 'QGPL/CMOD'] and all(r['SCOPE'] == 'CATALOG_CAPTURED' for r in modules) and modules[0]['ABI'] == 'l400-cl-text-v1' and modules[0]['ENTRY'] == 'L400CL_VIEW' and modules[0]['DESCRIPTOR_SHA256'] == hashlib.sha256(os.getxattr(runtime.root / 'QGPL/CLMOD', 'user.l400.toolchain.manifest')).hexdigest() and modules[0]['SHA256'] == digest(runtime.root / 'QGPL/CLMOD') and modules[1]['ABI'] is None)
            check('read-only query leaves PGM bytes attrs and compiled command definition unchanged', program.read_bytes() == saved_bytes and attrs(program) == saved_attrs and attrs(cmd) == saved_cmd)
            cli_env = dict(runtime.env, L400_RUNTIME_SOCKET=str(runtime.endpoint)); result = run([binaries / 'l400cmd', 'DSPPGM', 'PGM(QGPL/BOUND)'], cli_env)
            check('l400cmd text renders same captured CL entry without payload', result.returncode == 0 and 'L400CL_VIEW' in result.stdout and 'STATIC_CAPTURED_NOT_RESOLVED' in result.stdout and 'SOURCE-PAYLOAD-CANARY' not in result.stdout)
            alias = runtime.directory / 'DSPPGM'; alias.symlink_to(binaries / 'l400cmd'); result = run([alias, 'PGM(QGPL/BOUND)'], cli_env)
            check('actual private packaged-style DSPPGM symlink dispatches authenticated alias', result.returncode == 0 and 'L400CL_VIEW' in result.stdout)
            runtime.compile_member('VIEWCL', 'PGM\nDSPPGM PGM(QGPL/BOUND)\nENDPGM\n'); response = call('CALL', 'PGM(QGPL/VIEWCL)')
            check('actual compiled CL reaches shared read-only DSPPGM grammar', 'STATIC_CAPTURED_NOT_RESOLVED' in response['message'] and 'L400CL_VIEW' in response['message'])
            c = r'''#include <stdio.h>
#include <string.h>
extern unsigned int l400_command_buffer(const unsigned char*,unsigned int);
extern unsigned int l400_result_cstring(unsigned int,unsigned int,unsigned int,unsigned char*,unsigned int,unsigned int*);
int main(void){const unsigned char cmd[]="DSPPGM PGM(QGPL/BOUND)";unsigned char value[128];unsigned int length=0;if(l400_command_buffer(cmd,sizeof(cmd)-1))return 1;if(l400_result_cstring(2,0,7,value,sizeof(value),&length)||strcmp((char*)value,"L400CL_VIEW"))return 2;puts("STRUCTURED-BINDING-OK");return 0;}
'''
            runtime.compile_member('VIEWC', c, 'C'); response = call('CALL', 'PGM(QGPL/VIEWC)')
            check('actual C result ABI reads captured entry from structured module table', 'STRUCTURED-BINDING-OK' in response['message'])
            runtime.compile_member('PLAIN', 'int main(void){return 0;}\n', 'C'); plain = rows(view('PLAIN'), 0)[0]
            check('authenticated plain constructor captures main without inventing modules', plain['INPUT_COUNT'] == '1' and plain['MODULE_COUNT'] == '0' and plain['RECORD_SCOPE'] == 'STATIC_CAPTURED_NOT_RESOLVED' and rows(view('PLAIN'), 1)[0]['SOURCE'] == 'QGPL/CTXSRC(PLAIN)')
            with tempfile.TemporaryDirectory(prefix='l400-raw-view-') as d:
                source_path = Path(d) / 'raw.c'; source_path.write_text(MAIN); raw = runtime.root / 'QGPL/RAWPGM'; env = dict(runtime.env, L400_LIB_PATH=str(binaries)); env.pop('L400_TOOLCHAIN_ARTIFACT_ONLY', None)
                result = run([binaries / 'c400c', '--input', source_path, '--output', raw, '--include', runtime.root / 'QGPL/VSRC', '--link', runtime.root / 'QGPL/CLMOD', '--link', runtime.root / 'QGPL/CMOD'], env)
                response = view('RAWPGM'); raw_modules = rows(response, 2)
                check('genuine raw CLI constructor preserves zero input snapshots without inferring source identity', rows(response, 0)[0]['INPUT_COUNT'] == '0' and rows(response, 1) == [])
                check('raw CLI static records show hashes and sizes without inventing catalog identities or CL ABI', result.returncode == 0 and len(raw_modules) == 2 and all(r['SCOPE'] == 'RAW_CAPTURED' and r['OBJECT'] == '' and r['OBJECT_ID'] == '' and r['ABI'] is None for r in raw_modules) and str(source_path) not in json.dumps(response))
            for fields in [['PGM(BOUND)'], ['PGM(QGPL/*)'], ['PGM(QGPL/BOUND)', 'DETAIL(*BASIC)'], ['PGM(QGPL/BOUND)', 'REPAIR(*YES)'], ['PGM(QGPL/BOUND)', 'DETAIL(*BINDING)', 'DETAIL(*BINDING)']]:
                rejected = call('DSPPGM', *fields, success=False)
                check('unsupported/ambiguous view selector denied without mutation: ' + ' '.join(fields), not rejected.get('tables') and attrs(program) == saved_attrs and program.read_bytes() == saved_bytes)
            check('actual non-executable CL module cannot be inspected as a PGM', not view('CLMOD', success=False).get('tables'))
            before_manifest = os.getxattr(program, 'user.l400.toolchain.manifest')
            for label, body in [('duplicate-field', before_manifest + b'module_count=2\n'), ('unknown-field', before_manifest + b'PAYLOAD=SOURCE-PAYLOAD-CANARY\n'), ('incomplete-module', before_manifest.replace(b'module_0_id=', b'missing_0_id=')), ('wrong-size', before_manifest.replace(('size='+str(len(saved_bytes))).encode(), b'size=64', 1)), ('unsupported-abi', before_manifest.replace(b'module_0_abi=l400-cl-text-v1', b'module_0_abi=future')), ('oversized-record', b'X' * 8193)]:
                os.setxattr(program, 'user.l400.toolchain.manifest', body)
                try:
                    rejected = view(success=False)
                    check('synthetic ' + label + ' constructor denied with no repair or payload echo', not rejected.get('tables') and os.getxattr(program, 'user.l400.toolchain.manifest') == body and 'SOURCE-PAYLOAD-CANARY' not in rejected['message'])
                finally:os.setxattr(program, 'user.l400.toolchain.manifest', before_manifest)
            os.removexattr(program, 'user.l400.toolchain.manifest')
            try:
                check('missing constructor is an error and is not synthesized as no dependencies', not view(success=False).get('tables') and 'user.l400.toolchain.manifest' not in os.listxattr(program))
            finally:os.setxattr(program, 'user.l400.toolchain.manifest', before_manifest)
            program.write_bytes(saved_bytes+b'X')
            try:check('actual byte corruption fails current checksum without replacing program', not view(success=False).get('tables') and program.read_bytes() == saved_bytes+b'X')
            finally:program.write_bytes(saved_bytes)
            os.setxattr(program, 'user.l400.objattr', b'CL')
            try:check('synthetic constructor/attribute mismatch fails without retagging', not view(success=False).get('tables') and os.getxattr(program, 'user.l400.objattr') == b'CL')
            finally:os.setxattr(program, 'user.l400.objattr', saved_attrs['user.l400.objattr'])
            wrong_header = bytearray(saved_bytes); wrong_header[16:18] = b'\x01\x00'; program.write_bytes(wrong_header)
            fields = manifest(program); fields['checksum'] = digest(program); os.setxattr(program, 'user.l400.toolchain.manifest', ''.join(k+'='+v+'\n' for k,v in fields.items()).encode())
            try:check('synthetic ET_REL retagged PGM fails header despite matching checksum', not view(success=False).get('tables'))
            finally:program.write_bytes(saved_bytes); os.setxattr(program, 'user.l400.toolchain.manifest', before_manifest)
            os.removexattr(program, 'user.l400.id')
            try:check('missing catalog identity is not generated by query', not view(success=False).get('tables') and 'user.l400.id' not in os.listxattr(program))
            finally:os.setxattr(program, 'user.l400.id', saved_attrs['user.l400.id'])
            # A private PUBLIC grant is valid; an owner's own authority is immutable.
            call('GRTOBJAUT', 'OBJ(QGPL/BOUND)', 'OBJTYPE(*PGM)', 'USER(*PUBLIC)', 'AUT(*USE)')
            os.setxattr(program, 'user.l400.owner', b'SYNTHETICOWNER'); os.setxattr(program, 'user.l400.owner_uid', b'4294967294')
            try:
                check('private PUBLIC USE still permits actual CALL under synthetic non-owner context', 'VIEW-VALUE=42' in call('CALL', 'PGM(QGPL/BOUND)')['message'])
                check('current USE does not authorize disclosure of build records requiring ALL', not view(success=False).get('tables'))
            finally:
                for key, value in saved_attrs.items():os.setxattr(program, key, value)
            library = runtime.root / 'QGPL'; library_attrs = attrs(library)
            call('GRTOBJAUT', 'OBJ(QSYS/QGPL)', 'OBJTYPE(*LIB)', 'USER(*PUBLIC)', 'AUT(*EXCLUDE)')
            os.setxattr(library, 'user.l400.owner', b'SYNTHETICOWNER'); os.setxattr(library, 'user.l400.owner_uid', b'4294967294')
            try:check('current library USE is required independently of program ownership', not view(success=False).get('tables'))
            finally:
                for key in set(os.listxattr(library)) - set(library_attrs):os.removexattr(library, key)
                for key, value in library_attrs.items():os.setxattr(library, key, value)
            with stale_command_schema(cmd, b'77'):
                check('stale compiled command metadata denies without auto-bootstrap or repair', not view(success=False).get('tables') and os.getxattr(cmd, 'user.l400.cmd.schema') == b'77')
            for name, kind in [('SYM', 'symlink'), ('HARD', 'hardlink'), ('PIPE', 'fifo'), ('BIG', 'sparse')]:
                path = runtime.root / 'QGPL' / name
                if kind == 'symlink':path.symlink_to(program)
                elif kind == 'hardlink':os.link(program, path)
                elif kind == 'fifo':os.mkfifo(path)
                else:
                    path.write_bytes(saved_bytes[:64])
                    with path.open('r+b') as f:f.truncate(128*1024**2+1)
                try:check('synthetic ' + kind + ' program path refused before unbounded read or metadata import', not view(name, success=False).get('tables'))
                finally:path.unlink()
            source('CLMOD', CL.replace('CL-PAYLOAD-CANARY', 'NEW-CL-PAYLOAD')); call('CRTCLMOD', 'MODULE(QGPL/CLMOD)', 'SRCFILE(QGPL/VSRC)', 'SRCMBR(CLMOD)', 'ENTRY(L400CL_VIEW)', 'REPLACE(*YES)')
            check('module replacement does not rewrite historical PGM captures', view()['tables'] == captured['tables'])
            call('RNMOBJ', 'OBJ(QGPL/CMOD)', 'NEWNAME(RENAMED)'); call('DLTOBJ', 'OBJ(QGPL/CLMOD)', 'CONFIRM(*YES)'); os.mkfifo(runtime.root / 'QGPL/CLMOD')
            (runtime.root / 'QGPL/VSRC').rename(runtime.root / 'QGPL/OLDVSRC')
            check('query never opens missing or FIFO dependency/source paths and retains exact captured rows', view()['tables'] == captured['tables'])
            response = call('CALL', 'PGM(QGPL/BOUND)')
            check('already linked PGM executes captured original code despite unavailable current dependencies', 'VIEW-VALUE=42' in response['message'] and 'CL-PAYLOAD-CANARY' in response['message'] and 'NEW-CL-PAYLOAD' not in response['message'])
            runtime.stop(); runtime.start()
            check('service restart preserves read-only captured bindings without adoption', view()['tables'] == captured['tables'] and attrs(program) == saved_attrs and program.read_bytes() == saved_bytes)
            env = dict(runtime.env); env.pop('L400_RUNTIME_SOCKET', None); env.pop('L400_RUNTIME_FD', None); result = run([alias, 'PGM(QGPL/BOUND)'], env)
            check('missing authenticated transport fails with no ambient CLI/catalog fallback', result.returncode != 0)
            report['result'] = 'PASS'
    finally:
        if runtime:report['operations'] = runtime.calls; report['runtime_log'] = runtime.runtime_log
        args.evidence.parent.mkdir(parents=True, exist_ok=True); args.evidence.write_text(json.dumps(report, indent=2)+'\n')


if __name__ == '__main__':main()
