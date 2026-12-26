#!/usr/bin/env python3
"""Actual cached native COBOL modules and C->COBOL->runtime calls; own-UID only."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import time
from local_runtime_fixture import PrivateRuntime


ADJUST = '''identification division.
program-id. CBADJUST.
data division.
working-storage section.
01 WS-COUNT binary-long value 0.
01 WS-RC binary-long.
01 WS-CMD pic x(80) value "CHGDTAARA DTAARA(QGPL/MODFLAG) VALUE(7)".
local-storage section.
01 LS-COUNT binary-long value 0.
linkage section.
01 LK-NUMBER binary-long.
01 LK-AMOUNT pic s9(18)v99 comp-3.
procedure division using LK-NUMBER LK-AMOUNT.
 add 1 to LK-NUMBER WS-COUNT LS-COUNT
 add 0.01 to LK-AMOUNT
 display "NATIVE-COUNTERS:" WS-COUNT ":" LS-COUNT
 call static "l400_command_buffer" using
  by reference WS-CMD by value length of WS-CMD returning WS-RC
 goback returning WS-RC.
'''
ESCAPE = '''identification division.
program-id. CBESCAPE.
data division.
working-storage section.
01 WS-RC binary-long.
procedure division.
 call static "raise_module_cpf" returning WS-RC
 goback returning WS-RC.
'''
BRIDGE = r'''#include "l400_runtime.h"
#include <stdio.h>
extern int CBADJUST(unsigned char*,unsigned char*);
extern int CBESCAPE(void);
extern void l400_set_status_cpf(const char*);
int raise_module_cpf(void) {l400_set_status_cpf("CPF9898");return 9898;}
int bridge(unsigned char *number,unsigned char *packed) {
 int code=CBADJUST(number,packed);if(code)return code;
 return CBADJUST(number,packed);
}
int handle_module_escape(void) {
 int code=CBESCAPE();
 if(code!=9898 || l400_last_cpf_code()!=9898)return 77;
 l400_clear_status();puts("NATIVE-CBL-CPF-HANDLED");return 0;
}
int propagate_module_escape(void) {
 if(CBESCAPE()!=9898)return 78;
 l400_set_status_cpf("CPF9898");return l400_finish_program();
}
'''
MAIN = '''identification division.
program-id. mixedmain.
data division.
working-storage section.
01 WS-NUMBER binary-long value 40.
01 WS-AMOUNT pic s9(18)v99 comp-3 value 9007199254740992.03.
01 WS-RC binary-long.
procedure division.
 call static "bridge" using WS-NUMBER WS-AMOUNT returning WS-RC
 if WS-RC not = 0 move 11 to RETURN-CODE goback end-if
 if WS-NUMBER not = 42 or WS-AMOUNT not = 9007199254740992.05
  move 12 to RETURN-CODE goback end-if
 call static "bridge" using WS-NUMBER WS-AMOUNT returning WS-RC
 if WS-RC not = 0 move 13 to RETURN-CODE goback end-if
 if WS-NUMBER not = 44 or WS-AMOUNT not = 9007199254740992.07
  move 14 to RETURN-CODE goback end-if
 call static "handle_module_escape" returning WS-RC
 if WS-RC not = 0 move 15 to RETURN-CODE goback end-if
 display "NATIVE-CBL-PACKED-REFERENCE-EXACT"
 move 0 to RETURN-CODE
 goback.
'''
PROPAGATE = '''identification division.
program-id. propagatemain.
data division.
working-storage section.
01 WS-RC binary-long.
procedure division.
 call static "propagate_module_escape" returning WS-RC
 move WS-RC to RETURN-CODE
 goback.
'''


def digest(path):return hashlib.sha256(path.read_bytes()).hexdigest()


def attributes(path):return {n: os.getxattr(path, n).hex() for n in os.listxattr(path)}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--bin-dir', type=Path, required=True)
    parser.add_argument('--cobol-toolchain-root', type=Path, required=True)
    parser.add_argument('--evidence', type=Path, required=True)
    args = parser.parse_args()
    if args.evidence.exists():parser.error('Preserve existing evidence')
    binaries = args.bin_dir.resolve(); cob = args.cobol_toolchain_root.resolve(); coblib = cob / 'usr/lib/x86_64-linux-gnu'
    env = dict(os.environ, COBC=str(cob / 'usr/bin/cobc'), COB_CONFIG_DIR=str(cob / 'usr/share/gnucobol/config'), COB_COPY_DIR=str(cob / 'usr/share/gnucobol/copy'), COB_CFLAGS=f'-std=gnu17 -I{cob / "usr/include"}', COB_LIBS=f'-L{coblib} -lcob', LD_LIBRARY_PATH=str(coblib), L400_LIB_PATH=str(binaries), L400_TOOLCHAIN_ARTIFACT_ONLY='1')
    for n in ['L400_RUNTIME_SOCKET', 'L400_RUNTIME_FD', 'L400_ROOT', 'L400_RUN_DIR', 'L400_SPOOL_DIR']:env.pop(n, None)
    direct = env.copy(); direct.pop('L400_TOOLCHAIN_ARTIFACT_ONLY')
    runtime = None
    report = {'result': 'FAIL', 'scope': 'Actual own-UID cached GnuCOBOL3.2/glibc/x86_64 PIC module producer and static native C/COBOL/runtime calls. Native GnuCOBOL by-reference binary-long/packed-decimal fixtures, no general Linux/400/ILE/byref ABI assertion. Existing CLI raw --link only, no authenticated CBL module admission/binding descriptor, no SRVPGM/activation emulation. Private cached libcob RPATH in test programs only, not installed rootfs. Synthetic producer/path/setid/ELF negatives labelled, setid never executed. No network/containers/install/host/security/access/credentials/full/ARM64/root0/foreignUID/PG/ISO/Oracle/LLVM/power-loss qualification.', 'checks': [], 'commands': [], 'synthetic_outputs': [], 'binaries_sha256': {n: digest(binaries / n) for n in ['cob400c', 'c400c', 'clc', 'l400-runtime', 'libl400.a']}}

    def check(label, valid):
        report['checks'].append({'label': label, 'status': 'PASS' if valid else 'FAIL'}); print(('PASS ' if valid else 'FAIL ') + label, flush=True)
        if not valid:raise AssertionError(label)

    def run(argv, selected=env):
        x = subprocess.run(list(map(str, argv)), env=selected, text=True, capture_output=True, timeout=30)
        report['commands'].append({'argv': list(map(str, argv)), 'exit': x.returncode, 'stdout': x.stdout, 'stderr': x.stderr}); return x

    def compile(source, target, selected=env, module=True, options=()):
        return run([binaries / 'cob400c', '--input', source, '--output', target, *(['--module'] if module else []), *options], selected)

    try:
        with tempfile.TemporaryDirectory(prefix='l400-cobol-module-native-') as temporary:
            d = Path(temporary); good = d / 'adjust.cob'; good.write_text(ADJUST); bad = d / 'bad.cob'; bad.write_text('identification division.\nthis is not COBOL.\n')
            sidecars = {d / n: ('CALLER-' + n).encode() for n in ['adjust.c', 'adjust.c.h', 'adjust.i', 'adjust.o']}
            for p, value in sidecars.items():p.write_bytes(value)
            artifact = d / 'artifact.o'; result = compile(good, artifact)
            check('real artifact-only module is ET_REL mode0600 singlelink with no catalog metadata', result.returncode == 0 and int.from_bytes(artifact.read_bytes()[16:18], 'little') == 1 and artifact.stat().st_mode & 0o7777 == 0o600 and artifact.stat().st_nlink == 1 and not any(n.startswith('user.l400.') for n in os.listxattr(artifact)))
            obj = d / 'cataloged.o'; result = compile(good, obj, direct)
            manifest = dict(line.split('=', 1) for line in os.getxattr(obj, 'user.l400.toolchain.manifest').decode().splitlines()) if obj.exists() else {}
            report['module_manifest'] = manifest
            check('standalone module catalogs MODULE/CBL and current checksum without invented ABI or entry', result.returncode == 0 and os.getxattr(obj, 'user.l400.objtype') == b'*MODULE' and os.getxattr(obj, 'user.l400.objattr') == b'CBL' and manifest.get('toolchain') == 'cob400c' and manifest.get('source') == str(good.resolve()) and manifest.get('checksum') == digest(obj) and manifest.get('size') == str(obj.stat().st_size) and 'module_abi' not in manifest and 'module_entry' not in manifest)
            no_library = d / 'no-library.o'
            check('module compilation needs no libl400 archive and ignores no program link flags', compile(good, no_library, dict(env, L400_LIB_PATH=str(d / 'missing-library'))).returncode == 0)
            truth = d / 'truth.o'; result = compile(good, truth, dict(env, L400_TOOLCHAIN_ARTIFACT_ONLY='true'))
            check('invalid artifact-only mode retains normal MODULE catalog metadata', result.returncode == 0 and os.getxattr(truth, 'user.l400.objtype') == b'*MODULE')
            fixed = d / 'fixed.cob'; fixed.write_text('       identification division.\n       program-id. FIXEDMODULE.\n       procedure division.\n           goback returning 5.\n')
            check('real fixed-format module producer succeeds', compile(fixed, d / 'fixed.o', env, options=['--source-format', 'fixed']).returncode == 0)
            books = d / 'copybooks with spaces'; books.mkdir(); (books / 'VALUE').write_text('01 LK-VALUE binary-long.\n')
            source_directory = d / 'source with spaces'; source_directory.mkdir(); copied = source_directory / 'copied.cob'; copied.write_text('identification division.\nprogram-id. COPYMODULE.\ndata division.\nlinkage section.\ncopy "VALUE".\nprocedure division using LK-VALUE.\n add 1 to LK-VALUE\n goback.\n')
            check('real module COPY include and paths containing spaces remain supported', compile(copied, d / 'copied output.o', env, options=['--include', str(books)]).returncode == 0)
            before = obj.read_bytes(); old_attrs = attributes(obj)
            for label, selected in [('artifact-only', env), ('standalone', direct)]:
                x = compile(bad, obj, selected)
                check(label + ' existing module refused before compiler, preserving usable bytes and attrs', x.returncode != 0 and 'Output already exists' in x.stderr and obj.read_bytes() == before and attributes(obj) == old_attrs)
            dangling = d / 'dangling'; dangling.symlink_to(d / 'absent')
            check('preexisting dangling module target is not followed or replaced', compile(good, dangling).returncode != 0 and dangling.is_symlink() and not (d / 'absent').exists())
            alias = d / 'alias'; os.link(obj, alias)
            check('preexisting hardlink target preserves both module names and metadata', compile(good, alias).returncode != 0 and obj.read_bytes() == before and attributes(obj) == old_attrs); alias.unlink()
            directory = d / 'directory'; directory.mkdir()
            check('preexisting output directory remains unchanged', compile(good, directory).returncode != 0 and not list(directory.iterdir()))
            rejected = d / 'rejected.o'; x = compile(bad, rejected)
            check('real module syntax failure publishes nothing and removes staging', x.returncode != 0 and 'COBOL compilation failed' in x.stderr and not rejected.exists() and not list(d.glob('.cob400c-*')))
            x = compile(good, rejected, options=['--link', str(obj)])
            check('module plus link rejected at argument parsing without ignored inputs or publication', x.returncode == 2 and not rejected.exists())
            check('module scratch leaves caller sidecars byte-identical', all(p.read_bytes() == value for p, value in sidecars.items()) and not list(d.glob('.cob400c-*')))

            marker = d / 'entered'; release = d / 'release'; scratch = d / 'scratch.json'; wrapper = d / 'paused-cobc'
            wrapper.write_text(f'#!{sys.executable}\nimport json,os,sys,time\nfrom pathlib import Path\np=Path(os.environ["TMPDIR"])\nPath({str(scratch)!r}).write_text(json.dumps({{"mode":p.stat().st_mode&0o777,"argv":sys.argv[1:],"output_parent":str(Path(sys.argv[sys.argv.index("-o")+1]).parent)==str(p)}}))\nPath({str(marker)!r}).touch()\ndeadline=time.monotonic()+12\nwhile not Path({str(release)!r}).exists():\n if time.monotonic()>deadline:raise SystemExit(92)\n time.sleep(.01)\nos.execv({env["COBC"]!r},[{env["COBC"]!r},*sys.argv[1:]])\n'); wrapper.chmod(0o700)
            target = d / 'racing.o'; argv = list(map(str, [binaries / 'cob400c', '--input', good, '--output', target, '--module']))
            child = subprocess.Popen(argv, env=dict(direct, COBC=str(wrapper)), text=True, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
            try:
                deadline = time.monotonic() + 15
                while not marker.exists() and child.poll() is None and time.monotonic() < deadline:time.sleep(.01)
                if not marker.exists():raise AssertionError('Actual compiler did not reach race point')
                target.write_bytes(before); target.chmod(0o600); os.setxattr(target, 'user.fixture', b'competing-module'); raced = attributes(target)
            finally:release.touch()
            stdout, stderr = child.communicate(timeout=25); report['commands'].append({'argv': argv, 'exit': child.returncode, 'stdout': stdout, 'stderr': stderr, 'scope': 'Actual compiler after competing target creation'})
            check('real module compilation race preserves competing module bytes and attrs', child.returncode != 0 and target.read_bytes() == before and attributes(target) == raced and not list(d.glob('.cob400c-*')))
            observed = json.loads(scratch.read_text()); report['compiler_scratch'] = observed
            check('actual compiler uses private0700 scratch, PIC compile-only flags and no runtime link', observed['mode'] == 0o700 and observed['output_parent'] and '-c' in observed['argv'] and '-A' in observed['argv'] and '-fPIC' in observed['argv'] and '-x' not in observed['argv'] and not any('libl400.a' in a or a == '-ldl' for a in observed['argv']))

            main = d / 'plain.cob'; main.write_text('identification division.\nprogram-id. plainmain.\nprocedure division.\n goback.\n'); program = d / 'program'; x = compile(main, program, module=False)
            check('actual program fixture still emits native executable ELF', x.returncode == 0 and int.from_bytes(program.read_bytes()[16:18], 'little') in [2, 3] and program.stat().st_mode & 0o100 != 0)
            producer = d / 'synthetic-cobc'; produced = d / 'produced.json'
            actions = {'plain': 'output.write_bytes(b"NOT-ELF")', 'program-ELF': f'shutil.copyfile({str(program)!r},output)', 'symlink': 'output.symlink_to(victim)', 'hardlink': 'os.link(victim,output)', 'fifo': 'os.mkfifo(output,0o600)', 'directory': 'output.mkdir()', 'missing': 'pass', 'truncated': 'output.write_bytes(b"\\x7fELF")', 'wrong-machine': 'data=bytearray(victim.read_bytes());data[18:20]=b"\\x00\\x00";output.write_bytes(data)', 'elf32': 'data=bytearray(victim.read_bytes());data[4]=1;output.write_bytes(data)', 'big-endian': 'data=bytearray(victim.read_bytes());data[5]=2;output.write_bytes(data)', 'wrong-version': 'data=bytearray(victim.read_bytes());data[20:24]=b"\\x00"*4;output.write_bytes(data)', 'wrong-header-size': 'data=bytearray(victim.read_bytes());data[52:54]=b"\\x00\\x00";output.write_bytes(data)', 'oversized-sparse': 'shutil.copyfile(victim,output);output.open("r+b").truncate(16*1024*1024+1)', 'setuid': 'shutil.copyfile(victim,output);output.chmod(0o4600)', 'setgid': 'shutil.copyfile(victim,output);output.chmod(0o2600)'}
            for kind, action in actions.items():
                producer.write_text(f'#!{sys.executable}\nimport json,os,shutil,sys\nfrom pathlib import Path\nvictim=Path({str(obj)!r})\noutput=Path(sys.argv[sys.argv.index("-o")+1])\n{action}\nPath({str(produced)!r}).write_text(json.dumps({{"kind":{kind!r},"mode":oct(output.lstat().st_mode&0o7777) if output.exists() or output.is_symlink() else None}}))\n'); producer.chmod(0o700)
                for label, selected in [('artifact-only', env), ('standalone', direct)]:
                    output = d / (kind + '-' + label); result = compile(good, output, dict(selected, COBC=str(producer)))
                    observed = json.loads(produced.read_text()); report['synthetic_outputs'].append(dict(observed, output_mode=label))
                    check('synthetic successful producer ' + kind + ' refused in ' + label + ' before publication or victim metadata changes', result.returncode != 0 and not output.exists() and not output.is_symlink() and obj.read_bytes() == before and attributes(obj) == old_attrs and not list(d.glob('.cob400c-*')))
                    if kind in ['setuid', 'setgid']:check('synthetic ' + kind + ' really present and never executed (' + label + ')', observed['mode'] == ('0o4600' if kind == 'setuid' else '0o2600'))
            # A producer's incidental execute bits are normalized on a validated private module.
            producer.write_text(f'#!{sys.executable}\nimport shutil,sys\nfrom pathlib import Path\np=Path(sys.argv[sys.argv.index("-o")+1]);shutil.copyfile({str(obj)!r},p);p.chmod(0o777)\n'); producer.chmod(0o700)
            normalized = d / 'normalized.o'; x = compile(good, normalized, dict(env, COBC=str(producer)))
            check('synthetic regular ET_REL executable mode normalized to private nonexecutable0600', x.returncode == 0 and normalized.stat().st_mode & 0o7777 == 0o600)

            escape = d / 'escape.cob'; escape.write_text(ESCAPE); escape_module = d / 'escape.o'; result = compile(escape, escape_module)
            check('real independent COBOL CPF-returning subprogram module compiles', result.returncode == 0)
            bridge_source = d / 'bridge.c'; bridge_source.write_text(BRIDGE); bridge_module = d / 'bridge.o'; result = run([binaries / 'c400c', '--input', bridge_source, '--output', bridge_module, '--module', '--include', Path(__file__).resolve().parents[2] / 'libl400/include'])
            check('actual C frontend emits bridge module referencing COBOL entries and existing runtime ABI', result.returncode == 0)
            main.write_text(MAIN); propagate = d / 'propagate.cob'; propagate.write_text(PROPAGATE)
            links = ['--link', str(bridge_module), '--link', str(obj), '--link', str(escape_module)]
            linked_env = dict(direct, COB_LIBS=f'-L{coblib} -Wl,-rpath,{coblib} -lcob')
            with PrivateRuntime(binaries) as runtime:
                call = runtime.call
                call('CRTDTAARA', 'DTAARA(QGPL/MODFLAG)', 'TYPE(*CHAR)', 'LEN(1)', 'VALUE(0)')
                mixed = runtime.root / 'QGPL/MIXED'; result = compile(main, mixed, linked_env, module=False, options=links)
                check('actual COBOL main statically links native C bridge and two COBOL modules', result.returncode == 0)
                response = call('CALL', 'PGM(QGPL/MIXED)'); report['mixed_response'] = response
                check('real C->COBOL reference updates preserve exact packed decimal and caller job', 'NATIVE-CBL-PACKED-REFERENCE-EXACT' in response['message'] and response['session']['job_id'] == runtime.session.info['job_id'])
                check('COBOL module uniform runtime call changes data area in same authenticated context', call('RTVDTAARA', 'DTAARA(QGPL/MODFLAG)')['message'] == '7')
                check('native working storage persists while local storage resets over repeated module calls', all(f'NATIVE-COUNTERS:+{n:010d}:+0000000001' in response['message'] for n in range(1, 5)))
                check('numeric module CPF is explicitly handled without finishing the outer CALL', 'NATIVE-CBL-CPF-HANDLED' in response['message'] and response['code'] == 'CPF0000')
                again = call('CALL', 'PGM(QGPL/MIXED)')
                check('fresh process CALL restarts native COBOL storage without ILE activation emulation', 'NATIVE-COUNTERS:+0000000001:+0000000001' in again['message'] and 'NATIVE-CBL-PACKED-REFERENCE-EXACT' in again['message'])
                failure = runtime.root / 'QGPL/PROPAGATE'; result = compile(propagate, failure, linked_env, module=False, options=links)
                check('actual separate propagating COBOL main links same native modules', result.returncode == 0)
                failed = call('CALL', 'PGM(QGPL/PROPAGATE)', success=False)
                check('explicit outer finish reports exact module CPF9898 to authenticated caller', failed['code'] == 'CPF9898')
                runtime.compile_member('MODCL', "PGM\nCALL PGM(QGPL/PROPAGATE)\nMONMSG MSGID(CPF9898) EXEC(SNDPGMMSG MSG('MODULE-CPF-CAUGHT'))\nCALL PGM(QGPL/MIXED)\nSNDPGMMSG MSG('OUTER-CL-AFTER-MODULES')\nENDPGM\n")
                response = call('CALL', 'PGM(QGPL/MODCL)')
                check('actual CL catches explicit COBOL CPF then calls useful mixed program in same job', 'MODULE-CPF-CAUGHT' in response['message'] and 'OUTER-CL-AFTER-MODULES' in response['message'] and 'NATIVE-CBL-PACKED-REFERENCE-EXACT' in response['message'])
                raw_module = runtime.root / 'QGPL/CBMOD'; shutil.copy2(obj, raw_module); raw_attrs = attributes(raw_module)
                runtime.compile_member('CBASE', 'int main(void){return 0;}\n', 'C')
                denied = call('CRTPGM', 'PGM(QGPL/NOCOB)', 'SRCFILE(QGPL/CTXSRC)', 'SRCMBR(CBASE)', 'MODULE(QGPL/CBMOD)', success=False)
                check('existing authenticated C/CL binder rejects COBOL module rather than inventing ABI admission', 'attribute C or CL' in denied['message'] and not (runtime.root / 'QGPL/NOCOB').exists() and attributes(raw_module) == raw_attrs)
                # Existing additional-source link path remains a separate compatibility path.
                added_source = d / 'added.cob'; added_source.write_text('identification division.\nprogram-id. ADDED.\nprocedure division.\n display "ADDITIONAL-SOURCE-OK"\n goback.\n')
                extra_main = d / 'extra.cob'; extra_main.write_text('identification division.\nprogram-id. extramain.\nprocedure division.\n call static "ADDED"\n goback.\n')
                extra = runtime.root / 'QGPL/EXTRA'; result = compile(extra_main, extra, linked_env, module=False, options=['--link', str(added_source)])
                check('existing additional COBOL source link mode still compiles and CALLs', result.returncode == 0 and 'ADDITIONAL-SOURCE-OK' in call('CALL', 'PGM(QGPL/EXTRA)')['message'])
                saved = mixed.read_bytes(); saved_attrs = attributes(mixed)
                obj.write_bytes(b'private module replaced after linking'); escape_module.unlink(); bridge_module.unlink(); raw_module.unlink()
                check('already linked program remains usable after raw modules change or disappear', mixed.read_bytes() == saved and attributes(mixed) == saved_attrs and 'NATIVE-CBL-PACKED-REFERENCE-EXACT' in call('CALL', 'PGM(QGPL/MIXED)')['message'])
                runtime.stop(); runtime.start()
                check('linked native program bytes attrs and runtime access survive service restart', mixed.read_bytes() == saved and attributes(mixed) == saved_attrs and 'NATIVE-CBL-PACKED-REFERENCE-EXACT' in call('CALL', 'PGM(QGPL/MIXED)')['message'] and call('RTVDTAARA', 'DTAARA(QGPL/MODFLAG)')['message'] == '7')
                row = call('DSPPGM', 'PGM(QGPL/MIXED)')['tables'][0]['rows'][0]
                check('plain COBOL PGM constructor stays readable without invented module binding records', row[3] == 'CBL' and row[-1] == '0')
            report['result'] = 'PASS'
    finally:
        if runtime:report['operations'] = runtime.calls; report['runtime_log'] = runtime.runtime_log
        args.evidence.parent.mkdir(parents=True, exist_ok=True); args.evidence.write_text(json.dumps(report, indent=2) + '\n')


if __name__ == '__main__':main()
