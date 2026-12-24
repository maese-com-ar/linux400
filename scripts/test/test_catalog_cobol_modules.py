#!/usr/bin/env python3
"""Authenticated COBOL creation/static binding with real compilers and labelled races."""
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
from test_cobol_native_modules import ADJUST, ESCAPE, BRIDGE, MAIN, PROPAGATE
from test_cobol_output_validation import MISSING


PACKED = '01 LK-AMOUNT pic s9(18)v99 comp-3.\n'
MODULE = ADJUST.replace(PACKED, 'copy "PACKED".\n')
CBRIDGE = BRIDGE.replace('#include "l400_runtime.h"', '#include <stdint.h>\nextern uint32_t l400_last_cpf_code(void),l400_finish_program(void);\nextern void l400_clear_status(void);\nextern uint32_t L400CL_AUTH(uint32_t,const char*const*);').replace(' int code=CBADJUST(number,packed);', ' if(L400CL_AUTH(0,0))return 16;\n int code=CBADJUST(number,packed);')
FIXED = '       identification division.\n       program-id. FIXEDMOD.\n       procedure division.\n           goback.\n'


def digest(path):return hashlib.sha256(path.read_bytes()).hexdigest()


def attrs(path):return {k: os.getxattr(path, k) for k in os.listxattr(path)}


def manifest(path):return dict(line.split('=', 1) for line in os.getxattr(path, 'user.l400.toolchain.manifest').decode().splitlines())


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--bin-dir', type=Path, required=True)
    parser.add_argument('--cobol-toolchain-root', type=Path, required=True)
    parser.add_argument('--evidence', type=Path, required=True)
    args = parser.parse_args()
    if args.evidence.exists():parser.error('Preserve existing evidence')
    b = args.bin_dir.resolve(); cob = args.cobol_toolchain_root.resolve(); lib = cob / 'usr/lib/x86_64-linux-gnu'
    cobenv = {'COBC': str(cob / 'usr/bin/cobc'), 'COB_CONFIG_DIR': str(cob / 'usr/share/gnucobol/config'), 'COB_COPY_DIR': str(cob / 'usr/share/gnucobol/copy'), 'COB_CFLAGS': f'-std=gnu17 -I{cob / "usr/include"}', 'COB_LIBS': f'-L{lib} -Wl,-rpath,{lib} -lcob', 'LD_LIBRARY_PATH': str(lib)}
    runtime = None
    report = {'result': 'FAIL', 'scope': 'Own-UID actual authenticated CRTCBLMOD/COPY/native mixed C-CL-COBOL CRTCBLPGM and peer collector, native GnuCOBOL3.2 glibc x86_64 storage/CPF/runtime only. Private cached libcob RPATH fixture, not installed rootfs or general ABI/ILE/SRVPGM/activation. Synthetic managed-catalog mutations/producer attrs/private compiler pauses labelled; unsigned construction records not signatures/backend attestation or authority. No host/security/credentials/access/install/container/foreignUID/root0/ARM64/full/PG/ISO/Oracle/LLVM changes or qualification.', 'checks': [], 'commands': [], 'binaries_sha256': {n: digest(b / n) for n in ['l400-runtime', 'l400cmd', 'cob400c', 'c400c', 'clc', 'libl400.a']}}

    def check(label, valid):
        report['checks'].append({'label': label, 'status': 'PASS' if valid else 'FAIL'}); print(('PASS ' if valid else 'FAIL ') + label, flush=True)
        if not valid:raise AssertionError(label)

    def run(argv, env):
        x = subprocess.run(list(map(str, argv)), env=env, text=True, capture_output=True, timeout=30); report['commands'].append({'argv': list(map(str, argv)), 'exit': x.returncode, 'stdout': x.stdout, 'stderr': x.stderr}); return x

    try:
        with PrivateRuntime(b) as runtime:
            runtime.stop(); tools = runtime.directory / 'producer'; tools.mkdir(); flag = tools / 'pause'; marker = tools / 'entered'; release = tools / 'release'; poison = tools / 'poison'
            wrapper = tools / 'cobol'
            wrapper.write_text(f'#!{sys.executable}\nimport os,subprocess,sys,time\nfrom pathlib import Path\nos.environ.update({cobenv!r})\nif Path({str(flag)!r}).exists():\n Path({str(marker)!r}).touch()\n deadline=time.monotonic()+12\n while not Path({str(release)!r}).exists():\n  if time.monotonic()>deadline:raise SystemExit(92)\n  time.sleep(.01)\ncode=subprocess.call([{str(b / "cob400c")!r},*sys.argv[1:]])\nif code==0 and Path({str(poison)!r}).exists():\n p=sys.argv[sys.argv.index("--output")+1]\n os.setxattr(p,"user.l400.objtype",b"*PGM")\n os.setxattr(p,"user.l400.owner_uid",b"4294967294")\n os.setxattr(p,"user.l400.toolchain.manifest",b"module_origin=FORGED\\nmodule_abi=future\\n")\nraise SystemExit(code)\n'); wrapper.chmod(0o700)
            config = json.loads(runtime.config.read_text()); config['cobol'] = str(wrapper); runtime.config.write_text(json.dumps(config)); runtime.start()
            call = runtime.call; call('CRTSRCPF', 'FILE(QGPL/MSRC)'); members = set()

            def source(name, text, kind='CBL'):
                if name not in members:
                    call('ADDPFM', 'FILE(QGPL/MSRC)', f'MBR({name})', f'SRCTYPE({kind})'); members.add(name)
                revision = call('L400SRC', 'OP(READ)', 'FILE(QGPL/MSRC)', f'MBR({name})')['tables'][0]['rows'][0][1]
                quoted = "'" + text.replace("'", "''") + "'"; call('L400SRC', 'OP(WRITE)', 'FILE(QGPL/MSRC)', f'MBR({name})', f'CONTENT({quoted})', f'REVISION({revision})')

            def module(name='ADJUST', member='ADJUST', *options, success=True):
                include = ['INCSRCFILE(QGPL/MSRC)', 'INCSRCMBR(PACKED)'] if member in ['ADJUST', 'ALT'] else []
                return call('CRTCBLMOD', f'MODULE(QGPL/{name})', 'SRCFILE(QGPL/MSRC)', f'SRCMBR({member})', *include, *options, success=success)

            default_modules = 'QGPL/BRIDGE QGPL/ADJUST QGPL/ESCAPE QGPL/CLMOD'

            def program(name='BOUND', *options, main='MAIN', modules=default_modules, success=True):
                return call('CRTCBLPGM', f'PGM(QGPL/{name})', 'SRCFILE(QGPL/MSRC)', f'SRCMBR({main})', 'INCSRCFILE(QGPL/MSRC)', 'INCSRCMBR(PACKED)', f'MODULE({modules})', *options, success=success)

            def usable(name='BOUND', updated=False):
                response = call('CALL', f'PGM(QGPL/{name})')
                return 'NATIVE-CBL-PACKED-REFERENCE-EXACT' in response['message'] and 'NATIVE-CBL-CPF-HANDLED' in response['message'] and 'AUTH-CL-MODULE' in response['message'] and ('UPDATED-COUNTERS' if updated else 'NATIVE-COUNTERS') in response['message'] and response['session']['job_id'] == runtime.session.info['job_id']

            keys = [p['PARAMETER'] for p in runtime.metadata('CRTCBLMOD')]
            check('current schema shared prompt declares COBOL MODULE/source/includes/format without invented ENTRY', os.getxattr(runtime.root / 'QSYS/CRTCBLMOD', 'user.l400.cmd.schema') == command_schema() and keys[:3] == ['MODULE', 'SRCFILE', 'SRCMBR'] and all(k in keys for k in ['INCSRCFILE', 'INCSRCMBR', 'SRCFMT']) and 'ENTRY' not in keys and 'PGM' not in keys and any(p['PARAMETER'] == 'MODULE' and p['REQUIRED'] == 'false' for p in runtime.metadata('CRTCBLPGM')))
            for name, text in [('PACKED', PACKED), ('ADJUST', MODULE), ('ESCAPE', ESCAPE), ('MAIN', MAIN), ('PROPAGATE', PROPAGATE), ('FIXED', FIXED)]:source(name, text)
            source('BRIDGE', CBRIDGE, 'C'); source('CLMOD', "PGM\nSNDPGMMSG MSG('AUTH-CL-MODULE')\nENDPGM\n", 'CLP')
            call('CRTDTAARA', 'DTAARA(QGPL/MODFLAG)', 'TYPE(*CHAR)', 'LEN(1)', 'VALUE(0)')
            prompted = runtime.prompted('CRTCBLMOD', MODULE='QGPL/ADJUST', SRCFILE='QGPL/MSRC', SRCMBR='ADJUST', INCSRCFILE='QGPL/MSRC', INCSRCMBR='PACKED'); call('CRTCBLMOD', *prompted)
            module('ESCAPE', 'ESCAPE'); module('FIXED', 'FIXED', 'SRCFMT(*FIXED)')
            first = runtime.root / 'QGPL/ADJUST'; initial = manifest(first)
            check('actual authenticated free/COPY module is native MODULE/CBL0600 with collector-owned source descriptor', os.getxattr(first, 'user.l400.objtype') == b'*MODULE' and os.getxattr(first, 'user.l400.objattr') == b'CBL' and first.stat().st_mode & 0o7777 == 0o600 and first.stat().st_nlink == 1 and int.from_bytes(first.read_bytes()[16:18], 'little') == 1 and initial['module_origin'] == 'CRTCBLMOD' and initial['module_abi'] == 'gnucobol-native' and initial['module_format'] == '*FREE' and initial['checksum'] == digest(first) and initial['input_count'] == '2' and initial['input_0_source'] == 'QGPL/MSRC(ADJUST)' and initial['input_1_sha256'] == hashlib.sha256(PACKED.encode()).hexdigest() and os.getxattr(first, 'user.l400.owner_uid') == str(os.getuid()).encode() and 'module_entry' not in initial)
            check('actual fixed module construction format retained without changing native ABI claim', manifest(runtime.root / 'QGPL/FIXED')['module_format'] == '*FIXED')
            call('CRTCMOD', 'MODULE(QGPL/BRIDGE)', 'SRCFILE(QGPL/MSRC)', 'SRCMBR(BRIDGE)'); call('CRTCLMOD', 'MODULE(QGPL/CLMOD)', 'SRCFILE(QGPL/MSRC)', 'SRCMBR(CLMOD)', 'ENTRY(L400CL_AUTH)')
            program(); bound = runtime.root / 'QGPL/BOUND'; fields = manifest(bound)
            check('actual mixed catalog C/CL/CBL binding executes exact references runtime and handled CPF in caller job', usable() and call('RTVDTAARA', 'DTAARA(QGPL/MODFLAG)')['message'] == '7')
            call('CRTCBLMOD', 'MODULE(QGPL/CASEMOD)', 'SRCFILE(qgpl/msrc)', 'SRCMBR(escape)')
            case_record = manifest(runtime.root / 'QGPL/CASEMOD')
            check('lowercase source lookup records the resolved canonical source exactly like its input snapshot', case_record['source'] == case_record['input_0_source'] == 'QGPL/MSRC(ESCAPE)')
            call('CRTCBLPGM', 'PGM(QGPL/CASEBOUND)', 'SRCFILE(qgpl/msrc)', 'SRCMBR(main)', 'INCSRCFILE(qgpl/msrc)', 'INCSRCMBR(packed)', 'MODULE(' + default_modules.replace('QGPL/ESCAPE', 'QGPL/CASEMOD') + ')')
            check('lowercase main/include and authenticated module refs bind and execute using canonical construction identity', manifest(runtime.root / 'QGPL/CASEBOUND')['source'] == 'QGPL/MSRC(MAIN)' and usable('CASEBOUND'))
            check('program captures ordered module identity bytes ABI and complete COBOL descriptor SHA without invented entry', fields['module_count'] == '4' and fields['module_1_object'] == 'QGPL/ADJUST' and fields['module_1_id'] == os.getxattr(first, 'user.l400.id').decode() and fields['module_1_sha256'] == digest(first) and fields['module_1_abi'] == 'gnucobol-native' and fields['module_1_descriptor_sha256'] == hashlib.sha256(os.getxattr(first, 'user.l400.toolchain.manifest')).hexdigest() and 'module_1_entry' not in fields and fields['module_3_entry'] == 'L400CL_AUTH')
            viewed = call('DSPPGM', 'PGM(QGPL/BOUND)'); rows = viewed['tables'][2]['rows']
            check('DSPPGM retains nine columns and shows CBL descriptor with empty entry and existing CL entry', len(viewed['tables'][2]['columns']) == 9 and rows[1][6] == 'gnucobol-native' and rows[1][7] is None and rows[1][8] == fields['module_1_descriptor_sha256'] and rows[3][7] == 'L400CL_AUTH')
            program('PROPAGATE', main='PROPAGATE'); error = call('CALL', 'PGM(QGPL/PROPAGATE)', success=False)
            check('authenticated COBOL-main binding preserves explicitly reported CPF9898', error['code'] == 'CPF9898')
            saved_bytes = first.read_bytes(); saved_attrs = attrs(first); old_program = bound.read_bytes(); old_bound_attrs = attrs(bound)
            source('MISSING', MISSING)
            failed = program('BOUND', 'REPLACE(*YES)', main='MISSING', success=False)
            check('actual COBOL bound-program link failure preserves previous executable and every catalog attribute', 'l400_missing_cobol_symbol' in failed['message'] and bound.read_bytes() == old_program and attrs(bound) == old_bound_attrs and usable())
            module(success=False)
            source('BAD', 'identification division.\nthis is not COBOL.\n'); module('ADJUST', 'BAD', 'REPLACE(*YES)', success=False)
            check('existing destination and real failed module replacement preserve usable old module/PGM and all attrs', first.read_bytes() == saved_bytes and attrs(first) == saved_attrs and bound.read_bytes() == old_program and attrs(bound) == old_bound_attrs and usable())
            source('ALT', MODULE.replace('NATIVE-COUNTERS', 'UPDATED-COUNTERS')); module('ALT', 'ALT'); alternative = runtime.root / 'QGPL/ALT'
            call('GRTOBJAUT', 'OBJ(QGPL/ADJUST)', 'OBJTYPE(*MODULE)', 'USER(*PUBLIC)', 'AUT(*USE)'); identities = {k: os.getxattr(first, k) for k in ['user.l400.id', 'user.l400.owner_uid', 'user.l400.owner', 'user.l400.auth', 'user.l400.auth.manifest']}
            module('ADJUST', 'ALT', 'REPLACE(*YES)')
            check('valid module replacement preserves catalog ID owner grants while old PGM keeps static generation', first.read_bytes() != saved_bytes and all(os.getxattr(first, k) == v for k, v in identities.items()) and usable())
            call('GRTOBJAUT', 'OBJ(QGPL/ADJUST)', 'OBJTYPE(*MODULE)', 'USER(*PUBLIC)', 'AUT(*EXCLUDE)')
            program('UPDATED')
            check('explicit COBOL program rebuild imports new authorized module generation', usable('UPDATED', updated=True))
            # Negative record mutations apply only to the disposable own-UID managed catalog.
            base_record = os.getxattr(first, 'user.l400.toolchain.manifest')
            for label, body in [('origin', base_record.replace(b'module_origin=CRTCBLMOD', b'module_origin=CLI')), ('ABI', base_record.replace(b'gnucobol-native', b'unknown-native')), ('format', base_record.replace(b'module_format=*FREE', b'module_format=free')), ('duplicate', base_record + b'module_abi=gnucobol-native\n'), ('size', base_record.replace(('size=' + str(first.stat().st_size)).encode(), b'size=64')), ('incomplete-copy', base_record.replace(b'input_count=2', b'input_count=1')), ('invented-entry', base_record + b'module_entry=INVENTED\n'), ('main-reference', base_record.replace(b'source=QGPL/MSRC(ALT)\n', b'source=QGPL/MSRC(OTHER)\n', 1)), ('oversized', base_record + b'X' * 4097)]:
                os.setxattr(first, 'user.l400.toolchain.manifest', body)
                try:
                    program('DENIED', success=False)
                    check('synthetic COBOL construction record ' + label + ' rejected before publication', not (runtime.root / 'QGPL/DENIED').exists())
                finally:os.setxattr(first, 'user.l400.toolchain.manifest', base_record)
            for options in [('PGM(QGPL/IGNORED)',), ('ENTRY(INVENTED)',), ('SRCFMT(INVALID)',)]:
                module('INVALID', 'ESCAPE', *options, success=False)
                check('invalid module parameters never publish or ignore input ' + repr(options), not (runtime.root / 'QGPL/INVALID').exists() and not (runtime.root / 'QGPL/IGNORED').exists())
            runtime.compile_member('CBASE', 'int main(void){return 0;}\n', 'C')
            denied = call('CRTPGM', 'PGM(QGPL/CANNOT)', 'SRCFILE(QGPL/CTXSRC)', 'SRCMBR(CBASE)', 'MODULE(QGPL/ADJUST)', success=False)
            check('C-main binder still refuses COBOL runtime dependency instead of claiming automatic ABI linkage', 'attribute C or CL' in denied['message'] and not (runtime.root / 'QGPL/CANNOT').exists())
            raw_source = runtime.directory / 'raw.cob'; raw_source.write_text('identification division.\nprogram-id. RAWMOD.\nprocedure division.\n goback.\n'); raw = runtime.root / 'QGPL/RAW'
            cli_env = dict(runtime.env, **cobenv, L400_LIB_PATH=str(b)); cli_env.pop('L400_TOOLCHAIN_ARTIFACT_ONLY', None)
            result = run([b / 'cob400c', '--input', raw_source, '--output', raw, '--module'], cli_env)
            program('RAWFAIL', modules='QGPL/RAW', success=False)
            check('real standalone MODULE constructor is not adopted as authenticated COBOL source record', result.returncode == 0 and not (runtime.root / 'QGPL/RAWFAIL').exists() and 'module_origin' not in manifest(raw))
            listing = module('LISTMOD', 'ESCAPE', 'OUTPUT(*PRINT)', 'OUTQ(QUSRSYS/QPRINT)'); match = re.search(r'Compiler listing: SPLF\((\d+)\)', listing['message']); row = call('DSPSPLF', f'SPLF({match.group(1)})')['tables'][0]['rows'][0] if match else []
            check('held authenticated COBOL module listing records construction intent and exact source hash', bool(match) and row[3] == 'Held' and all(x in row[1] for x in ['CRTCBLMOD', 'ARTIFACT_READY', 'module_abi=gnucobol-native', 'module_format=*FREE', 'input_0_sha256=']))
            runtime.compile_member('CLCALLER', "PGM\nCRTCBLMOD MODULE(QGPL/FROMCL) SRCFILE(QGPL/MSRC) SRCMBR(ESCAPE)\nCALL PGM(QGPL/PROPAGATE)\nMONMSG MSGID(CPF9898) EXEC(SNDPGMMSG MSG('AUTH-CBL-CPF-CAUGHT'))\nCALL PGM(QGPL/UPDATED)\nENDPGM\n")
            response = call('CALL', 'PGM(QGPL/CLCALLER)')
            check('actual CL creates COBOL module then handles exact CPF and continues mixed runtime work', manifest(runtime.root / 'QGPL/FROMCL')['module_origin'] == 'CRTCBLMOD' and 'AUTH-CBL-CPF-CAUGHT' in response['message'] and 'UPDATED-COUNTERS' in response['message'])
            command = 'CRTCBLMOD MODULE(QGPL/FROMC) SRCFILE(QGPL/MSRC) SRCMBR(ESCAPE)'; c_source = 'extern unsigned int l400_command_buffer(const char*,unsigned int);int main(void){const char c[]=' + json.dumps(command) + ';return l400_command_buffer(c,sizeof(c)-1)==0?0:1;}\n'
            runtime.compile_member('CCALLER', c_source, 'C'); call('CALL', 'PGM(QGPL/CCALLER)')
            check('existing C buffer ABI reaches authenticated COBOL module creation', manifest(runtime.root / 'QGPL/FROMC')['module_origin'] == 'CRTCBLMOD')
            alias = runtime.directory / 'CRTCBLMOD'; alias.symlink_to(b / 'l400cmd'); argv = [alias, 'MODULE(QGPL/FROMCLI)', 'SRCFILE(QGPL/MSRC)', 'SRCMBR(ESCAPE)']; result = run(argv, dict(runtime.env, L400_RUNTIME_SOCKET=str(runtime.endpoint)))
            check('actual private packaged-style alias creates module through authenticated runtime', result.returncode == 0 and manifest(runtime.root / 'QGPL/FROMCLI')['module_origin'] == 'CRTCBLMOD')
            result = run([alias, 'MODULE(QGPL/NOSESSION)', 'SRCFILE(QGPL/MSRC)', 'SRCMBR(ESCAPE)'], runtime.env)
            check('missing authenticated transport refuses new command without ambient fallback', result.returncode != 0 and 'L400_RUNTIME_SOCKET' in result.stderr and not (runtime.root / 'QGPL/NOSESSION').exists())
            poison.touch(); module('POISON', 'ESCAPE'); poison.unlink(); p = runtime.root / 'QGPL/POISON'
            check('synthetic worker type/owner/descriptor attrs discarded while real bytes receive collector-owned construction record', os.getxattr(p, 'user.l400.objtype') == b'*MODULE' and os.getxattr(p, 'user.l400.owner_uid') == str(os.getuid()).encode() and manifest(p)['module_origin'] == 'CRTCBLMOD' and manifest(p)['module_abi'] == 'gnucobol-native')
            program('RECHECK'); recheck = runtime.root / 'QGPL/RECHECK'; module('REMOD', 'ADJUST')
            source_file = runtime.root / 'QGPL/MSRC'; main_path = source_file / 'MAIN'; include_path = source_file / 'PACKED'
            with ThreadPoolExecutor(max_workers=1) as pool:
                for scenario in ['descriptor-format', 'descriptor-source', 'module-id', 'module-bytes', 'module-authority', 'target-id', 'main-bytes', 'include-bytes', 'source-id', 'source-authority', 'command-schema', 'creator-include', 'creator-source-id', 'creator-target-id', 'creator-command-schema']:
                    creating = scenario.startswith('creator-'); target = runtime.root / 'QGPL/REMOD' if creating else recheck; cmd = runtime.root / ('QSYS/CRTCBLMOD' if creating else 'QSYS/CRTCBLPGM')
                    tracked = [first, target, source_file, cmd]; originals = {p: (p.read_bytes() if p.is_file() else None, attrs(p)) for p in tracked}; main_bytes = main_path.read_bytes(); include_bytes = include_path.read_bytes(); marker.unlink(missing_ok=True); release.unlink(missing_ok=True); flag.touch()
                    future = pool.submit(module, 'REMOD', 'ADJUST', 'REPLACE(*YES)', success=False) if creating else pool.submit(program, 'RECHECK', 'REPLACE(*YES)', success=False)
                    try:
                        deadline = time.monotonic() + 12
                        while not marker.exists() and not future.done() and time.monotonic() < deadline:time.sleep(.01)
                        if not marker.exists():raise AssertionError('Actual COBOL compiler did not reach pause: ' + scenario)
                        if scenario in ['descriptor-format', 'descriptor-source']:
                            fields = manifest(first); fields['module_format' if scenario == 'descriptor-format' else 'input_0_sha256'] = '*FIXED' if scenario == 'descriptor-format' else 'f' * 64; os.setxattr(first, 'user.l400.toolchain.manifest', ''.join(k+'='+v+'\n' for k, v in fields.items()).encode())
                        elif scenario == 'module-bytes':
                            first.write_bytes(saved_bytes); fields = manifest(first); fields['checksum'] = digest(first); fields['size'] = str(first.stat().st_size); os.setxattr(first, 'user.l400.toolchain.manifest', ''.join(k+'='+v+'\n' for k, v in fields.items()).encode())
                        elif scenario == 'module-id':os.setxattr(first, 'user.l400.id', b'synthetic-module-id')
                        elif scenario in ['target-id', 'creator-target-id']:os.setxattr(target, 'user.l400.id', b'synthetic-target-id')
                        elif scenario in ['source-id', 'creator-source-id']:os.setxattr(source_file, 'user.l400.id', b'synthetic-source-id')
                        elif scenario in ['module-authority', 'source-authority']:
                            p = first if scenario == 'module-authority' else source_file; os.setxattr(p, 'user.l400.owner', b'SYNTHETICOWNER'); os.setxattr(p, 'user.l400.owner_uid', b'4294967294')
                        elif scenario in ['command-schema', 'creator-command-schema']:os.setxattr(cmd, 'user.l400.cmd.schema', b'78')
                        elif scenario == 'main-bytes':main_path.write_bytes(main_bytes + b'\n*> concurrent main change\n')
                        elif scenario in ['include-bytes', 'creator-include']:include_path.write_bytes(include_bytes + b'\n*> concurrent include change\n')
                    finally:release.touch()
                    try:
                        denial = future.result(timeout=20); report.setdefault('expected_denials', []).append({'scenario': scenario, 'response': denial})
                        check('actual paused compiler rejects synthetic ' + scenario + ' before target publication', denial['code'] != 'CPF0000' and target.read_bytes() == originals[target][0])
                    finally:
                        flag.unlink(missing_ok=True); main_path.write_bytes(main_bytes); include_path.write_bytes(include_bytes)
                        for p, (content, metadata) in originals.items():
                            if p.is_file() and p.read_bytes() != content:p.write_bytes(content)
                            for key, value in metadata.items():os.setxattr(p, key, value)
            call('CPYOBJ', 'OBJ(QGPL/ADJUST)', 'TOOBJ(QGPL/COPYCBL)'); call('RNMOBJ', 'OBJ(QGPL/COPYCBL)', 'NEWNAME(RENCBL)'); program('RENBOUND', modules=default_modules.replace('QGPL/ADJUST', 'QGPL/RENCBL'))
            check('catalog module copy and rename retain valid construction snapshots and new dependency identity', usable('RENBOUND', updated=True) and manifest(runtime.root / 'QGPL/RENBOUND')['module_1_object'] == 'QGPL/RENCBL')
            captured = call('DSPPGM', 'PGM(QGPL/RENBOUND)'); saved = (runtime.root / 'QGPL/RENBOUND').read_bytes()
            call('DLTOBJ', 'OBJ(QGPL/RENCBL)', 'CONFIRM(*YES)'); source('PACKED', PACKED + '*> later source change\n'); runtime.stop(); runtime.start()
            check('already built PGM survives module deletion and source change across service restart without adoption', usable('RENBOUND', updated=True) and (runtime.root / 'QGPL/RENBOUND').read_bytes() == saved and call('DSPPGM', 'PGM(QGPL/RENBOUND)')['tables'] == captured['tables'])
            report['result'] = 'PASS'
    finally:
        if runtime:report['operations'] = runtime.calls; report['runtime_log'] = runtime.runtime_log
        args.evidence.parent.mkdir(parents=True, exist_ok=True); args.evidence.write_text(json.dumps(report, indent=2) + '\n')


if __name__ == '__main__':main()
