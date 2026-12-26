#!/usr/bin/env python3
"""Authenticated CL module producer/binding, own-UID real compiler and synthetic races."""
import argparse
from concurrent.futures import ThreadPoolExecutor
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import time
from command_schema import command_schema
from local_runtime_fixture import PrivateRuntime
from test_cl_native_modules import TYPED


SECOND = "PGM\nSNDPGMMSG MSG('SECOND-CL') MSGTYPE(*ESCAPE) MSGID(CPF9898)\nENDPGM\n"
MAIN = r'''
#include <stdio.h>
#include <string.h>
extern unsigned int L400CL_FIRST(unsigned int,const char*const*);
extern unsigned int L400CL_SECOND(unsigned int,const char*const*);
extern unsigned int l400_last_cpf_code(void),l400_finish_program(void);
extern void l400_clear_status(void);
extern int c_value(void);
int main(int argc,char**argv) {
 const char*values[]={"ñá東京","-9007199254740992.03","32766","0"};
 if(L400CL_FIRST(4,values) || L400CL_FIRST(0,NULL))return 21;
 if(L400CL_SECOND(0,NULL)!=9898 || l400_last_cpf_code()!=9898)return 22;
 if(argc>1 && !strcmp(argv[1],"propagate"))return (int)l400_finish_program();
 l400_clear_status();printf("MIXED-VALUE=%d\n",c_value());return (int)l400_finish_program();
}
'''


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
    if args.evidence.exists():
        parser.error('Preserve existing evidence')
    binaries = args.bin_dir.resolve()
    report = {'result': 'FAIL', 'scope': 'Actual own-UID authenticated source/CL+C toolchain/peer worker/mixed static binder/current catalog/fresh descriptor and source checks. Controlled own-UID synthetic xattr mutations and private compiler pauses labelled. No real foreignUID/root0/NSS account changes, installed ARM64/full/BPF/currentPG/ISO/Oracle/LLVM, containers/install/host/security/credentials/access changes; constructor records not signatures/authority.', 'checks': [], 'commands': [], 'binaries_sha256': {n: digest(binaries / n) for n in ['l400-runtime', 'l400cmd', 'clc', 'c400c', 'libl400.a']}}
    runtime = None

    def check(label, passed):
        report['checks'].append({'label': label, 'status': 'PASS' if passed else 'FAIL'})
        print(('PASS ' if passed else 'FAIL ') + label, flush=True)
        if not passed:
            raise AssertionError(label)

    try:
        with PrivateRuntime(binaries) as runtime:
            call = runtime.call
            call('CRTSRCPF', 'FILE(QGPL/MSRC)'); members = set()

            def source(name, text, kind='CLP'):
                if name not in members:
                    call('ADDPFM', 'FILE(QGPL/MSRC)', f'MBR({name})', f'SRCTYPE({kind})'); members.add(name)
                revision = call('L400SRC', 'OP(READ)', 'FILE(QGPL/MSRC)', f'MBR({name})')['tables'][0]['rows'][0][1]
                quoted = "'" + text.replace("'", "''") + "'"
                call('L400SRC', 'OP(WRITE)', 'FILE(QGPL/MSRC)', f'MBR({name})', f'CONTENT({quoted})', f'REVISION({revision})')

            def clmodule(name='FIRST', member='FIRST', entry='L400CL_FIRST', *extra, success=True):
                return call('CRTCLMOD', f'MODULE(QGPL/{name})', 'SRCFILE(QGPL/MSRC)', f'SRCMBR({member})', f'ENTRY({entry})', *extra, success=success)

            def program(name='BOUND', *extra, modules='QGPL/FIRST QGPL/SECOND QGPL/CVALUE', success=True):
                return call('CRTPGM', f'PGM(QGPL/{name})', 'SRCFILE(QGPL/MSRC)', 'SRCMBR(MAIN)', f'MODULE({modules})', *extra, success=success)

            def value(name, number):
                text = call('CALL', f'PGM(QGPL/{name})')['message']
                return f'MIXED-VALUE={number}' in text and 'ñá東京' in text and '-9007199254740992.03' in text and 'DEFAULT' in text

            params = runtime.metadata('CRTCLMOD'); keys = [p['PARAMETER'] for p in params]
            check('current schema prompts required CL MODULE/source/ENTRY without C includes or PGM', os.getxattr(runtime.root / 'QSYS/CRTCLMOD', 'user.l400.cmd.schema') == command_schema() and keys == ['MODULE', 'SRCFILE', 'SRCMBR', 'ENTRY', 'REPLACE', 'TEXT', 'OUTPUT', 'OUTQ'] and all(p['REQUIRED'] == 'true' for p in params[:4]))
            source('FIRST', TYPED); source('SECOND', SECOND); source('MAIN', MAIN, 'C'); source('CVALUE', 'int c_value(void){return 40;}\n', 'C')
            call('CRTCLMOD', *runtime.prompted('CRTCLMOD', MODULE='QGPL/FIRST', SRCFILE='QGPL/MSRC', SRCMBR='FIRST', ENTRY='L400CL_FIRST'))
            clmodule('SECOND', 'SECOND', 'L400CL_SECOND'); call('CRTCMOD', 'MODULE(QGPL/CVALUE)', 'SRCFILE(QGPL/MSRC)', 'SRCMBR(CVALUE)')
            first = runtime.root / 'QGPL/FIRST'; second = runtime.root / 'QGPL/SECOND'; cm = manifest(first)
            check('actual peer-worker CL module has service-owned ABI ENTRY source ID/hash nonexec catalog and integrity', first.stat().st_mode & 0o777 == 0o600 and os.getxattr(first, 'user.l400.objtype') == b'*MODULE' and os.getxattr(first, 'user.l400.objattr') == b'CL' and cm['checksum'] == digest(first) and cm['module_origin'] == 'CRTCLMOD' and cm['module_abi'] == 'l400-cl-text-v1' and cm['module_entry'] == 'L400CL_FIRST' and cm['input_count'] == '1' and cm['input_0_source'] == 'QGPL/MSRC(FIRST)' and cm['input_0_file_id'] == os.getxattr(runtime.root / 'QGPL/MSRC', 'user.l400.id').decode() and cm['input_0_sha256'] == hashlib.sha256(TYPED.encode()).hexdigest() and 'user.l400.signature' not in os.listxattr(first))
            call('CRTPGM', *runtime.prompted('CRTPGM', PGM='QGPL/BOUND', SRCFILE='QGPL/MSRC', SRCMBR='MAIN', MODULE='QGPL/FIRST QGPL/SECOND QGPL/CVALUE')); program('ORIGINAL')
            target = runtime.root / 'QGPL/BOUND'; pm = manifest(target)
            check('actual authenticated mixed C plus two CL static program executes typed values/defaults and handles CPF', value('BOUND', 40) and pm['module_count'] == '3' and pm['module_0_entry'] == 'L400CL_FIRST' and pm['module_1_entry'] == 'L400CL_SECOND' and pm['module_0_abi'] == 'l400-cl-text-v1' and pm['module_0_id'] == os.getxattr(first, 'user.l400.id').decode() and pm['module_0_descriptor_sha256'] == hashlib.sha256(os.getxattr(first, 'user.l400.toolchain.manifest')).hexdigest() and 'module_2_abi' not in pm and '/tmp/' not in str(pm))
            escaped = call('CALL', 'PGM(QGPL/BOUND)', "PARM('propagate')", success=False)
            check('authenticated mixed program propagates CPF9898 only when outer C explicitly finishes', escaped['code'] == 'CPF9898' and 'MIXED-VALUE=' not in escaped['message'])
            rejected = call('CALL', 'PGM(QGPL/FIRST)', success=False)
            check('catalog CL module cannot be called as executable program', rejected['code'] == 'CPF0001' and rejected['message'] == 'Not Found: QGPL/FIRST *PGM')
            source('BROKEN', 'PGM\nCHGVAR VAR(NOAMP) VALUE(1)\nENDPGM\n')
            old = first.read_bytes(); old_attrs = attrs(first)
            clmodule('FIRST', 'BROKEN', 'L400CL_FIRST', 'REPLACE(*YES)', success=False)
            check('failed authenticated CL module replacement preserves usable prior bytes identity owner and grants', first.read_bytes() == old and attrs(first) == old_attrs and value('BOUND', 40))
            source('FIRST', TYPED.replace('TYPED-BODY', 'UPDATED-BODY')); clmodule('FIRST', 'FIRST', 'L400CL_FIRST', 'REPLACE(*YES)')
            check('successful CL module replacement keeps identity/grants while old static PGM retains prior bytes', first.read_bytes() != old and all(os.getxattr(first, k) == old_attrs[k] for k in ['user.l400.id', 'user.l400.owner', 'user.l400.owner_uid', 'user.l400.auth.manifest']) and 'TYPED-BODY' in call('CALL', 'PGM(QGPL/BOUND)')['message'])
            program('BOUND', 'REPLACE(*YES)')
            check('explicit PGM rebuild captures current CL module descriptor and source generation', 'UPDATED-BODY' in call('CALL', 'PGM(QGPL/BOUND)')['message'] and manifest(target)['module_0_sha256'] == digest(first) and 'TYPED-BODY' in call('CALL', 'PGM(QGPL/ORIGINAL)')['message'])
            for fields in [[], ['ENTRY(main)'], ['ENTRY(L400CL_FIRST)', 'PGM(QGPL/IGNORED)'], ['ENTRY(L400CL_FIRST)', 'INCSRCFILE(QGPL/MSRC)', 'INCSRCMBR(MAIN)'], ['ENTRY(L400CL_FIRST)', 'SRCFMT(*FREE)']]:
                rejected = call('CRTCLMOD', 'MODULE(QGPL/REJECTED)', 'SRCFILE(QGPL/MSRC)', 'SRCMBR(FIRST)', *fields, success=False)
                check('ambiguous/unsupported CL module parameters fail before publication: ' + ' '.join(fields), rejected['code'] != 'CPF0000' and not (runtime.root / 'QGPL/REJECTED').exists())
            call('CRTCMOD', 'MODULE(QGPL/REJECTED)', 'SRCFILE(QGPL/MSRC)', 'SRCMBR(CVALUE)', 'ENTRY(L400CL_FIRST)', success=False)
            check('ENTRY is never silently applied to C module producer', not (runtime.root / 'QGPL/REJECTED').exists())
            base_attrs = attrs(first); base_manifest = os.getxattr(first, 'user.l400.toolchain.manifest')
            for label, body in [('duplicate-entry', base_manifest + b'module_entry=L400CL_OTHER\n'), ('unsupported-abi', base_manifest.replace(b'module_abi=l400-cl-text-v1', b'module_abi=future')), ('size-mismatch', base_manifest.replace(('size=' + str(first.stat().st_size)).encode(), b'size=1')), ('missing-origin', base_manifest.replace(b'module_origin=CRTCLMOD\n', b'')), ('invalid-entry', base_manifest.replace(b'module_entry=L400CL_FIRST', b'module_entry=main')), ('source-provenance', base_manifest.replace(b'input_0_source=QGPL/MSRC(FIRST)', b'input_0_source=../MSRC(FIRST)')), ('wrong-tool', base_manifest.replace(b'toolchain=clc', b'toolchain=c400c'))]:
                os.setxattr(first, 'user.l400.toolchain.manifest', body)
                try:
                    rejected = program('REJECTED', success=False)
                    check('own-UID synthetic CL descriptor ' + label + ' rejected before program publication', rejected['code'] != 'CPF0000' and not (runtime.root / 'QGPL/REJECTED').exists())
                finally:
                    os.setxattr(first, 'user.l400.toolchain.manifest', base_manifest)
            listing = clmodule('LISTMOD', 'FIRST', 'L400CL_FIRST', 'OUTPUT(*PRINT)', 'OUTQ(QUSRSYS/QPRINT)')
            match = re.search(r'Compiler listing: SPLF\((\d+)\)', listing['message']); row = call('DSPSPLF', f'SPLF({match.group(1)})')['tables'][0]['rows'][0] if match else []
            check('held CL module compilation listing records ENTRY ABI and captured source fingerprints', bool(match) and row[3] == 'Held' and all(s in row[1] for s in ['CRTCLMOD', 'ARTIFACT_READY', 'module_entry=L400CL_FIRST', 'module_abi=l400-cl-text-v1', 'input_0_sha256=']))
            runtime.compile_member('CLCALLER', 'PGM\nCRTCLMOD MODULE(QGPL/FROMCL) SRCFILE(QGPL/MSRC) SRCMBR(FIRST) ENTRY(L400CL_FIRST)\nENDPGM\n')
            call('CALL', 'PGM(QGPL/CLCALLER)')
            check('compiled CL caller reaches authenticated CRTCLMOD through shared command grammar', manifest(runtime.root / 'QGPL/FROMCL')['module_origin'] == 'CRTCLMOD')
            command = 'CRTCLMOD MODULE(QGPL/FROMC) SRCFILE(QGPL/MSRC) SRCMBR(FIRST) ENTRY(L400CL_FIRST)'
            csource = 'extern unsigned int l400_command_buffer(const char*,unsigned int);int main(void){const char c[]=' + json.dumps(command) + ';return l400_command_buffer(c,sizeof(c)-1)==0?0:1;}\n'
            runtime.compile_member('CCALLER', csource, 'C'); call('CALL', 'PGM(QGPL/CCALLER)')
            check('actual C ABI caller creates authenticated CL module without new runtime ABI', manifest(runtime.root / 'QGPL/FROMC')['module_entry'] == 'L400CL_FIRST')
            cli_env = dict(runtime.env, L400_RUNTIME_SOCKET=str(runtime.endpoint)); argv = [str(binaries / 'l400cmd'), 'CRTCLMOD', 'MODULE(QGPL/FROMCLI)', 'SRCFILE(QGPL/MSRC)', 'SRCMBR(FIRST)', 'ENTRY(L400CL_FIRST)']
            done = subprocess.run(argv, env=cli_env, text=True, capture_output=True, timeout=30); report['commands'].append({'argv': argv, 'exit': done.returncode, 'stdout': done.stdout, 'stderr': done.stderr})
            check('l400cmd alias forwards new command with successful catalog-owned result', done.returncode == 0 and manifest(runtime.root / 'QGPL/FROMCLI')['module_origin'] == 'CRTCLMOD')
            # Wrappers pause only private fixture producers, then invoke the actual cached compiler.
            runtime.stop(); tools = runtime.directory / 'producers'; tools.mkdir(); flag = tools / 'pause'; marker = tools / 'entered'; release = tools / 'release'; poison = tools / 'poison'
            config = json.loads(runtime.config.read_text())
            for language in ['c', 'cl']:
                wrapper = tools / ('wrap-' + language); actual = binaries / ('c400c' if language == 'c' else 'clc')
                wrapper.write_text(f'#!{sys.executable}\nimport os,subprocess,sys,time\nfrom pathlib import Path\nif Path({str(flag)!r}).exists():\n Path({str(marker)!r}).touch()\n deadline=time.monotonic()+12\n while not Path({str(release)!r}).exists():\n  if time.monotonic()>deadline:raise SystemExit(92)\n  time.sleep(.01)\ncode=subprocess.call([{str(actual)!r},*sys.argv[1:]])\nif code==0 and Path({str(poison)!r}).exists():\n output=sys.argv[sys.argv.index("--output")+1]\n os.setxattr(output,"user.l400.objtype",b"*PGM")\n os.setxattr(output,"user.l400.owner_uid",b"4294967294")\n os.setxattr(output,"user.l400.toolchain.manifest",b"module_entry=FORGED\\nmodule_abi=future\\n")\nraise SystemExit(code)\n'); wrapper.chmod(0o700); config[language] = str(wrapper)
            runtime.config.write_text(json.dumps(config)); runtime.start()
            poison.touch(); clmodule('POISONED')
            poisoned = runtime.root / 'QGPL/POISONED'
            check('synthetic worker xattrs are ignored while actual CL bytes receive service-owned entry ABI type and owner', os.getxattr(poisoned, 'user.l400.objtype') == b'*MODULE' and manifest(poisoned)['module_entry'] == 'L400CL_FIRST' and manifest(poisoned)['module_abi'] == 'l400-cl-text-v1' and os.getxattr(poisoned, 'user.l400.owner_uid') == str(os.getuid()).encode())
            poison.unlink()
            source('ALT', TYPED.replace('TYPED-BODY', 'ALTERNATE-BODY')); clmodule('ALT', 'ALT', 'L400CL_FIRST')
            alternative = runtime.root / 'QGPL/ALT'
            program('RECHECK'); recheck = runtime.root / 'QGPL/RECHECK'
            with ThreadPoolExecutor(max_workers=1) as pool:
                for scenario in ['entry', 'abi', 'provenance', 'module-id', 'module-bytes', 'module-authority', 'target-id', 'source-authority', 'source-id', 'source-bytes', 'cmd-schema']:
                    tracked = [first, recheck, runtime.root / 'QGPL/MSRC', runtime.root / 'QSYS/CRTPGM']; saved = {p: attrs(p) for p in tracked}; old_program = recheck.read_bytes(); old_module = first.read_bytes()
                    main_member = runtime.root / 'QGPL/MSRC/MAIN'; main_bytes = main_member.read_bytes()
                    marker.unlink(missing_ok=True); release.unlink(missing_ok=True); flag.touch()
                    future = pool.submit(program, 'RECHECK', 'REPLACE(*YES)', success=False)
                    try:
                        deadline = time.monotonic() + 12
                        while not marker.exists() and not future.done() and time.monotonic() < deadline:
                            time.sleep(.01)
                        if not marker.exists():raise AssertionError('Compiler pause not reached: ' + scenario)
                        if scenario in {'entry', 'abi', 'provenance'}:
                            body = os.getxattr(first, 'user.l400.toolchain.manifest')
                            before, after = {'entry': (b'module_entry=L400CL_FIRST', b'module_entry=L400CL_OTHER'), 'abi': (b'module_abi=l400-cl-text-v1', b'module_abi=future'), 'provenance': (b'input_0_sha256=', b'input_0_sha256=') }[scenario]
                            if scenario == 'provenance':
                                fields = manifest(first); fields['input_0_sha256'] = 'f' * 64; body = ''.join(k+'='+v+'\n' for k,v in fields.items()).encode()
                            else:body = body.replace(before, after)
                            os.setxattr(first, 'user.l400.toolchain.manifest', body)
                        elif scenario == 'module-bytes':
                            first.write_bytes(alternative.read_bytes()); fields = manifest(first); fields['checksum'] = digest(first); fields['size'] = str(first.stat().st_size); os.setxattr(first, 'user.l400.toolchain.manifest', ''.join(k+'='+v+'\n' for k,v in fields.items()).encode())
                        elif scenario == 'source-id':os.setxattr(runtime.root / 'QGPL/MSRC', 'user.l400.id', b'synthetic-source-id')
                        elif scenario == 'module-id':os.setxattr(first, 'user.l400.id', b'synthetic-id')
                        elif scenario in {'module-authority', 'source-authority'}:
                            p = first if scenario == 'module-authority' else runtime.root / 'QGPL/MSRC'
                            os.setxattr(p, 'user.l400.owner', b'SYNTHETICOWNER'); os.setxattr(p, 'user.l400.owner_uid', b'4294967294')
                        elif scenario == 'target-id':os.setxattr(recheck, 'user.l400.id', b'synthetic-target-id')
                        elif scenario == 'cmd-schema':os.setxattr(runtime.root / 'QSYS/CRTPGM', 'user.l400.cmd.schema', b'76')
                        elif scenario == 'source-bytes':
                            # Direct mutation belongs only to this own-UID synthetic fixture;
                            # authenticated source writes remain serialized by the catalog lock.
                            main_member.write_bytes(main_bytes + b"\n/* synthetic concurrent source */\n")
                    finally:
                        release.touch()
                    try:
                        denial = future.result(timeout=20)
                        report.setdefault('expected_denials', []).append({'scenario': scenario, 'response': denial})
                        check('actual paused compiler rejects own-UID synthetic ' + scenario + ' before target effects', denial['code'] != 'CPF0000' and recheck.read_bytes() == old_program and (first.read_bytes() == old_module or scenario == 'module-bytes'))
                    finally:
                        flag.unlink(missing_ok=True)
                        if scenario == 'module-bytes':first.write_bytes(old_module)
                        if scenario == 'source-bytes':main_member.write_bytes(main_bytes)
                        for p, values in saved.items():
                            for key, value_bytes in values.items():os.setxattr(p, key, value_bytes)
            call('CPYOBJ', 'OBJ(QGPL/FIRST)', 'TOOBJ(QGPL/COPYCL)')
            call('RNMOBJ', 'OBJ(QGPL/COPYCL)', 'NEWNAME(RENAMED)')
            program('RENBOUND', modules='QGPL/RENAMED QGPL/SECOND QGPL/CVALUE')
            check('CL module copy and rename keep descriptor usable with fresh catalog identity', value('RENBOUND', 40) and manifest(runtime.root / 'QGPL/RENBOUND')['module_0_object'] == 'QGPL/RENAMED')
            call('DLTOBJ', 'OBJ(QGPL/RENAMED)', 'CONFIRM(*YES)')
            runtime.stop(); runtime.start()
            check('already bound CL static programs survive module deletion and private service restart', value('RENBOUND', 40) and value('BOUND', 40))
            report['result'] = 'PASS'
    finally:
        if runtime:
            report['operations'] = runtime.calls
            report['runtime_log'] = runtime.runtime_log
        args.evidence.parent.mkdir(parents=True, exist_ok=True)
        args.evidence.write_text(json.dumps(report, indent=2) + '\n')


if __name__ == '__main__':
    main()
