#!/usr/bin/env python3
"""Real cached COBOL publication/replacement and labelled synthetic producer negatives."""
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


GOOD = 'identification division.\nprogram-id. safeprogram.\nprocedure division.\n display "ORIGINAL-COBOL"\n goback.\n'
BAD = 'identification division.\nthis is not COBOL.\n'
MISSING = 'identification division.\nprogram-id. missinglink.\nprocedure division.\n call static "l400_missing_cobol_symbol"\n goback.\n'


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def attributes(path):
    return {name: os.getxattr(path, name).hex() for name in os.listxattr(path)}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--bin-dir', type=Path, required=True)
    parser.add_argument('--cobol-toolchain-root', type=Path, required=True)
    parser.add_argument('--legacy-program', type=Path)
    parser.add_argument('--evidence', type=Path, required=True)
    args = parser.parse_args()
    if args.evidence.exists():parser.error('Preserve existing evidence')
    binaries = args.bin_dir.resolve(); cob = args.cobol_toolchain_root.resolve()
    coblib = cob / 'usr/lib/x86_64-linux-gnu'
    cobenv = {'COBC': str(cob / 'usr/bin/cobc'),
              'COB_CONFIG_DIR': str(cob / 'usr/share/gnucobol/config'),
              'COB_COPY_DIR': str(cob / 'usr/share/gnucobol/copy'),
              'COB_CFLAGS': f'-std=gnu17 -I{cob / "usr/include"}',
              'COB_LIBS': f'-L{coblib} -lcob',
              'LD_LIBRARY_PATH': str(coblib)}
    env = dict(os.environ, **cobenv, L400_LIB_PATH=str(binaries), L400_TOOLCHAIN_ARTIFACT_ONLY='1')
    for key in ['L400_RUNTIME_SOCKET', 'L400_RUNTIME_FD', 'L400_ROOT', 'L400_RUN_DIR', 'L400_SPOOL_DIR']:
        env.pop(key, None)
    direct_env = env.copy(); direct_env.pop('L400_TOOLCHAIN_ARTIFACT_ONLY')
    runtime = None
    report = {'result': 'FAIL', 'scope': 'Actual own-UID cached glibc GnuCOBOL/C, private files and authenticated service. Native free/fixed/COPY/static C linkage, no-clobber race, catalog/replacement/listings/restart. Synthetic producer/ELF/setid metadata negatives explicitly labelled; setid files never executed. Service CALL uses private compiler wrapper embedding trusted cached libcob RPATH, not an installed rootfs or host change. No containers/install/host/security/access/network changes, full/ARM64/root0/foreignUID/PG/ISO/Oracle/power-loss/complete ABI or hostile-same-UID sandbox claim.',
              'checks': [], 'commands': [], 'synthetic_outputs': [],
              'binaries_sha256': {n: digest(binaries / n) for n in ['cob400c', 'c400c', 'clc', 'l400-runtime', 'libl400.a']}}

    def check(label, valid):
        report['checks'].append({'label': label, 'status': 'PASS' if valid else 'FAIL'})
        print(('PASS ' if valid else 'FAIL ') + label, flush=True)
        if not valid:raise AssertionError(label)

    def run(argv, selected_env=env):
        result = subprocess.run(list(map(str, argv)), env=selected_env, text=True, capture_output=True, timeout=30)
        report['commands'].append({'argv': list(map(str, argv)), 'exit': result.returncode, 'stdout': result.stdout, 'stderr': result.stderr})
        return result

    def compile(source, target, selected_env=env, *options):
        return run([binaries / 'cob400c', '--input', source, '--output', target, *options], selected_env)

    def table(response, index=0):
        value = response['tables'][index]
        return [dict(zip(value['columns'], row)) for row in value['rows']]

    try:
        with tempfile.TemporaryDirectory(prefix='l400-cobol-output-native-') as temporary:
            d = Path(temporary); good = d / 'good.cob'; bad = d / 'bad.cob'; missing = d / 'missing.cob'
            good.write_text(GOOD); bad.write_text(BAD); missing.write_text(MISSING)
            sidecars = {d / name: ('CALLER-SIDECAR-' + name).encode() for name in ['good.c', 'good.c.h', 'good.i', 'good.o']}
            for path, content in sidecars.items():path.write_bytes(content)
            artifact = d / 'artifact'; result = compile(good, artifact)
            check('real free-format artifact executes with one link and no catalog attributes', result.returncode == 0 and artifact.read_bytes().startswith(b'\x7fELF') and artifact.stat().st_nlink == 1 and not any(n.startswith('user.l400.') for n in os.listxattr(artifact)) and 'ORIGINAL-COBOL' in run([artifact]).stdout)
            golden = artifact.read_bytes()
            direct = d / 'cataloged'; result = compile(good, direct, direct_env)
            manifest = dict(line.split('=', 1) for line in os.getxattr(direct, 'user.l400.toolchain.manifest').decode().splitlines()) if direct.exists() else {}
            report['standalone_manifest'] = manifest
            check('new standalone output is PGM/CBL with complete current constructor checksum', result.returncode == 0 and os.getxattr(direct, 'user.l400.objtype') == b'*PGM' and os.getxattr(direct, 'user.l400.objattr') == b'CBL' and manifest.get('toolchain') == 'cob400c' and manifest.get('manifest_version') == '1' and manifest.get('checksum') == digest(direct) and manifest.get('size') == str(direct.stat().st_size) and manifest.get('source') == str(good.resolve()) and 'ORIGINAL-COBOL' in run([direct]).stdout)
            truth = d / 'truth'; result = compile(good, truth, dict(env, L400_TOOLCHAIN_ARTIFACT_ONLY='true'))
            check('invalid artifact-only value retains normal CBL catalog mode', result.returncode == 0 and os.getxattr(truth, 'user.l400.objattr') == b'CBL')
            fixed = d / 'fixed.cob'; fixed.write_text('       identification division.\n       program-id. fixedtest.\n       procedure division.\n           display "FIXED-COBOL"\n           goback.\n')
            fixedout = d / 'fixed'
            check('actual fixed-format flag produces executable', compile(fixed, fixedout, env, '--source-format', 'fixed').returncode == 0 and 'FIXED-COBOL' in run([fixedout]).stdout)
            includes = d / 'copybooks with spaces'; includes.mkdir(); (includes / 'VALUE').write_text('01 WS-VALUE PIC 99 VALUE 42.\n')
            object_source = d / 'answer.c'; object_source.write_text('int answer(void){return 42;}\n'); obj = d / 'answer.o'
            check('actual cached C compiler creates native link input', run(['cc', '-c', object_source, '-o', obj]).returncode == 0)
            source_directory = d / 'source with spaces'; source_directory.mkdir()
            linked = source_directory / 'linktest.cob'; linked.write_text('identification division.\nprogram-id. linktest.\ndata division.\nworking-storage section.\ncopy "VALUE".\n01 WS-ANSWER binary-long.\nprocedure division.\n call static "answer" returning WS-ANSWER\n if WS-ANSWER not = WS-VALUE move 9 to RETURN-CODE goback end-if\n display "COPY-STATIC-LINK-OK"\n goback.\n')
            linkedout = d / 'linked program'; result = compile(linked, linkedout, env, '--include', str(includes), '--link', str(obj))
            check('real COPY include, spaces and static C object link remain supported', result.returncode == 0 and run([linkedout]).returncode == 0 and 'COPY-STATIC-LINK-OK' in run([linkedout]).stdout)
            check('compiler scratch leaves caller sidecars intact and no private staging', all(path.read_bytes() == content for path, content in sidecars.items()) and not list(d.glob('.cob400c-*')))
            before = direct.read_bytes(); metadata = attributes(direct)
            for label, selected in [('artifact-only', env), ('standalone', direct_env)]:
                result = compile(bad, direct, selected)
                check(label + ' refuses existing usable output before compiler and preserves bytes/attrs', result.returncode != 0 and 'Output already exists' in result.stderr and direct.read_bytes() == before and attributes(direct) == metadata)
            dangling = d / 'dangling'; dangling.symlink_to(d / 'absent')
            check('preexisting dangling symlink is preserved without referent creation', compile(good, dangling).returncode != 0 and dangling.is_symlink() and not (d / 'absent').exists())
            alias = d / 'alias'; os.link(direct, alias)
            check('preexisting hardlink alias preserves both names and catalog attributes', compile(good, alias).returncode != 0 and alias.read_bytes() == before and attributes(direct) == metadata)
            alias.unlink()
            folder = d / 'directory'; folder.mkdir()
            check('preexisting directory remains unchanged', compile(good, folder).returncode != 0 and folder.is_dir() and not list(folder.iterdir()))
            for label, source in [('syntax', bad), ('static link', missing)]:
                output = d / label.replace(' ', '-')
                result = compile(source, output)
                check('real ' + label + ' failure publishes nothing and removes staging', result.returncode != 0 and 'COBOL compilation failed' in result.stderr and not output.exists() and not list(d.glob('.cob400c-*')))

            marker = d / 'entered'; release = d / 'release'; scratch = d / 'scratch.json'; wrapper = d / 'paused-cobc'
            wrapper.write_text(f'#!{sys.executable}\nimport json,os,sys,time\nfrom pathlib import Path\np=Path(os.environ["TMPDIR"])\nPath({str(scratch)!r}).write_text(json.dumps({{"mode":p.stat().st_mode&0o777,"name":p.name,"output_parent":str(Path(sys.argv[sys.argv.index("-o")+1]).parent)==str(p)}}))\nPath({str(marker)!r}).touch()\ndeadline=time.monotonic()+12\nwhile not Path({str(release)!r}).exists():\n if time.monotonic()>deadline:raise SystemExit(92)\n time.sleep(.01)\nos.execv({cobenv["COBC"]!r},[{cobenv["COBC"]!r},*sys.argv[1:]])\n'); wrapper.chmod(0o700)
            target = d / 'racing'; argv = list(map(str, [binaries / 'cob400c', '--input', good, '--output', target]))
            child = subprocess.Popen(argv, env=dict(direct_env, COBC=str(wrapper)), text=True, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
            try:
                deadline = time.monotonic() + 15
                while not marker.exists() and child.poll() is None and time.monotonic() < deadline:time.sleep(.01)
                if not marker.exists():raise AssertionError('Actual COBC wrapper failed to reach race point')
                target.write_bytes(golden); target.chmod(0o700); os.setxattr(target, 'user.fixture', b'competing-program')
                raced_attrs = attributes(target)
            finally:release.touch()
            stdout, stderr = child.communicate(timeout=25)
            report['commands'].append({'argv': argv, 'exit': child.returncode, 'stdout': stdout, 'stderr': stderr, 'scope': 'Actual compiler after deterministic competing target creation'})
            check('actual compiler no-clobber race preserves competing usable bytes and attributes', child.returncode != 0 and target.read_bytes() == golden and attributes(target) == raced_attrs and 'ORIGINAL-COBOL' in run([target]).stdout and not list(d.glob('.cob400c-*')))
            observed = json.loads(scratch.read_text()); report['compiler_scratch'] = observed
            check('actual COBC scratch and output share private0700 destination staging', observed['mode'] == 0o700 and observed['name'].startswith('.cob400c-') and observed['output_parent'])

            producer = d / 'synthetic-cobc'; produced = d / 'produced.json'
            actions = {'plain': 'output.write_bytes(b"NOT-ELF"); output.chmod(0o700)',
                       'symlink': 'output.symlink_to(victim)', 'hardlink': 'os.link(victim,output)',
                       'fifo': 'os.mkfifo(output,0o700)', 'directory': 'output.mkdir()', 'missing': 'pass',
                       'truncated': 'output.write_bytes(b"\\x7fELF"); output.chmod(0o700)',
                       'relocatable': f'shutil.copyfile({str(obj)!r},output); output.chmod(0o700)',
                       'wrong-machine': 'data=bytearray(victim.read_bytes()); data[18:20]=b"\\x00\\x00"; output.write_bytes(data); output.chmod(0o700)',
                       'elf32': 'data=bytearray(victim.read_bytes()); data[4]=1; output.write_bytes(data); output.chmod(0o700)',
                       'big-endian': 'data=bytearray(victim.read_bytes()); data[5]=2; output.write_bytes(data); output.chmod(0o700)',
                       'wrong-version': 'data=bytearray(victim.read_bytes()); data[20:24]=b"\\x00"*4; output.write_bytes(data); output.chmod(0o700)',
                       'wrong-header-size': 'data=bytearray(victim.read_bytes()); data[52:54]=b"\\x00\\x00"; output.write_bytes(data); output.chmod(0o700)',
                       'oversized-sparse': 'shutil.copyfile(victim,output); output.chmod(0o700); output.open("r+b").truncate(128*1024*1024+1)',
                       'no-execute': 'shutil.copyfile(victim,output); output.chmod(0o600)',
                       'setuid': 'shutil.copyfile(victim,output); output.chmod(0o4700)',
                       'setgid': 'shutil.copyfile(victim,output); output.chmod(0o2700)'}
            for kind, action in actions.items():
                producer.write_text(f'#!{sys.executable}\nimport json,os,shutil,sys\nfrom pathlib import Path\nvictim=Path({str(direct)!r})\noutput=Path(sys.argv[sys.argv.index("-o")+1])\n{action}\nPath({str(produced)!r}).write_text(json.dumps({{"kind":{kind!r},"mode":oct(output.lstat().st_mode&0o7777) if output.exists() or output.is_symlink() else None,"size":output.lstat().st_size if output.exists() or output.is_symlink() else None}}))\n'); producer.chmod(0o700)
                for label, selected in [('artifact-only', env), ('standalone', direct_env)]:
                    output = d / (kind + '-' + label); result = compile(good, output, dict(selected, COBC=str(producer)))
                    observed = json.loads(produced.read_text()); report['synthetic_outputs'].append(dict(observed, mode_requested=label))
                    check('synthetic successful COBC ' + kind + ' rejected before ' + label + ' publication or victim metadata change', result.returncode != 0 and not output.exists() and not output.is_symlink() and direct.read_bytes() == before and attributes(direct) == metadata and not list(d.glob('.cob400c-*')))
                    if kind in ['setuid', 'setgid']:check('synthetic ' + kind + ' metadata was really present and never executed (' + label + ')', observed['mode'] == ('0o4700' if kind == 'setuid' else '0o2700'))

            with PrivateRuntime(binaries) as runtime:
                runtime.stop()
                serviceenv = dict(cobenv, COB_LIBS=f'-L{coblib} -Wl,-rpath,{coblib} -lcob')
                compiler = runtime.directory / 'cobol-wrapper'
                compiler.write_text(f'#!{sys.executable}\nimport os,sys\nos.environ.update({serviceenv!r})\nos.execv({str(binaries / "cob400c")!r},[{str(binaries / "cob400c")!r},*sys.argv[1:]])\n'); compiler.chmod(0o700)
                config = json.loads(runtime.config.read_text()); config['cobol'] = str(compiler); runtime.config.write_text(json.dumps(config)); runtime.start()
                call = runtime.call; call('CRTSRCPF', 'FILE(QGPL/CBLSRC)'); members = set()

                def source(name, text):
                    if name not in members:
                        call('ADDPFM', 'FILE(QGPL/CBLSRC)', f'MBR({name})', 'SRCTYPE(CBL)'); members.add(name)
                    revision = call('L400SRC', 'OP(READ)', 'FILE(QGPL/CBLSRC)', f'MBR({name})')['tables'][0]['rows'][0][1]
                    quoted = "'" + text.replace("'", "''") + "'"
                    call('L400SRC', 'OP(WRITE)', 'FILE(QGPL/CBLSRC)', f'MBR({name})', f'CONTENT({quoted})', f'REVISION({revision})')

                source('SAFE', GOOD)
                listing_options = ['OUTPUT(*PRINT)', 'OUTQ(QUSRSYS/QPRINT)']
                call('CRTCBLPGM', 'PGM(QGPL/SAFE)', 'SRCFILE(QGPL/CBLSRC)', 'SRCMBR(SAFE)', *listing_options)
                program = runtime.root / 'QGPL/SAFE'
                check('actual authenticated CRTCBLPGM CALL executes in caller job using private cached RPATH fixture', 'ORIGINAL-COBOL' in call('CALL', 'PGM(QGPL/SAFE)')['message'])
                viewed = call('DSPPGM', 'PGM(QGPL/SAFE)'); basic = table(viewed)[0]
                check('service catalog and DSPPGM agree on CBL checksum and plain constructor zero recorded input rows', basic['ATTRIBUTE'] == 'CBL' and basic['TOOLCHAIN'] == 'cob400c' and basic['CURRENT_SHA256'] == digest(program) and basic['INPUT_COUNT'] == '0' and not table(viewed, 1))
                call('GRTOBJAUT', 'OBJ(QGPL/SAFE)', 'OBJTYPE(*PGM)', 'USER(*PUBLIC)', 'AUT(*USE)')
                original = program.read_bytes(); original_attrs = attributes(program)
                protected = {k: os.getxattr(program, k) for k in ['user.l400.owner', 'user.l400.owner_uid', 'user.l400.auth', 'user.l400.auth.manifest', 'user.l400.id']}
                for label, text in [('syntax', BAD), ('static link', MISSING)]:
                    source('SAFE', text)
                    failed = call('CRTCBLPGM', 'PGM(QGPL/SAFE)', 'SRCFILE(QGPL/CBLSRC)', 'SRCMBR(SAFE)', 'REPLACE(*YES)', *listing_options, success=False)
                    check('actual failed ' + label + ' service replacement preserves usable program and all catalog metadata', 'error' in failed['message'].lower() and program.read_bytes() == original and attributes(program) == original_attrs and 'ORIGINAL-COBOL' in call('CALL', 'PGM(QGPL/SAFE)')['message'])
                source('SAFE', GOOD.replace('ORIGINAL-COBOL', 'REPLACED-COBOL'))
                call('CRTCBLPGM', 'PGM(QGPL/SAFE)', 'SRCFILE(QGPL/CBLSRC)', 'SRCMBR(SAFE)', 'REPLACE(*YES)', *listing_options)
                check('successful authenticated replacement publishes current CBL and preserves identity owner grants', program.read_bytes() != original and all(os.getxattr(program, k) == v for k, v in protected.items()) and os.getxattr(program, 'user.l400.objattr') == b'CBL' and 'REPLACED-COBOL' in call('CALL', 'PGM(QGPL/SAFE)')['message'])
                spooled = call('WRKSPLF', 'OUTQ(QUSRSYS/QPRINT)')['tables'][0]['rows']
                texts = [call('DSPSPLF', f'SPLF({row[0]})')['tables'][0]['rows'][0] for row in spooled]
                check('success and failure COBOL listings persist authenticated diagnostics', len(spooled) == 4 and all(row[1] == 'L4COMPILE' and row[2] == str(os.getuid()) for row in spooled) and 'ARTIFACT_READY' in json.dumps(texts) and 'ERROR' in json.dumps(texts))
                target = runtime.root / 'QGPL/DIRECT'; shutil.copy2(direct, target); attrs_before = attributes(target)
                check('new standalone CBL constructor is readable without relabel or metadata mutation', table(call('DSPPGM', 'PGM(QGPL/DIRECT)'))[0]['ATTRIBUTE'] == 'CBL' and attributes(target) == attrs_before)
                legacy = runtime.root / 'QGPL/LEGACY'
                if args.legacy_program:
                    shutil.copy2(args.legacy_program.resolve(), legacy); report['legacy_scope'] = 'Genuine preserved baseline424a62a cob400c/ELF output'
                else:
                    shutil.copy2(direct, legacy); os.setxattr(legacy, 'user.l400.objattr', b'ELF'); report['legacy_scope'] = 'Explicit synthetic legacy ELF attribute on real current COBOL constructor'
                saved = attributes(legacy); legacy_bytes = legacy.read_bytes()
                row = table(call('DSPPGM', 'PGM(QGPL/LEGACY)'))[0]
                check('legacy cob400c/ELF remains readable with original attributes and bytes', os.getxattr(legacy, 'user.l400.objattr') == b'ELF' and row['ATTRIBUTE'] == 'ELF' and row['TOOLCHAIN'] == 'cob400c' and legacy.read_bytes() == legacy_bytes and attributes(legacy) == saved)
                runtime.compile_member('CCHECK', 'int main(void){return 0;}\n', 'C'); cprogram = runtime.root / 'QGPL/CCHECK'; cattrs = attributes(cprogram)
                os.setxattr(cprogram, 'user.l400.objattr', b'ELF'); refused = call('DSPPGM', 'PGM(QGPL/CCHECK)', success=False)
                check('synthetic ELF attribute from C constructor still fails compatibility check', 'attribute' in refused['message'].lower() and attributes(legacy) == saved)
                for name, value in cattrs.items():os.setxattr(cprogram, name, bytes.fromhex(value))
                runtime.compile_member('MAKECBL', 'PGM\nCRTCBLPGM PGM(QGPL/FROMCL) SRCFILE(QGPL/CBLSRC) SRCMBR(SAFE)\nCALL PGM(QGPL/FROMCL)\nENDPGM\n')
                check('actual compiled CL creates and CALLs COBOL through authenticated shared service', 'REPLACED-COBOL' in call('CALL', 'PGM(QGPL/MAKECBL)')['message'])
                saved_program = program.read_bytes(); saved_attrs = attributes(program)
                runtime.stop(); runtime.start()
                check('service restart preserves CBL program attrs and usable CALL', program.read_bytes() == saved_program and attributes(program) == saved_attrs and 'REPLACED-COBOL' in call('CALL', 'PGM(QGPL/SAFE)')['message'])
                check('legacy constructor compatibility and listing records survive service restart', table(call('DSPPGM', 'PGM(QGPL/LEGACY)'))[0]['ATTRIBUTE'] == 'ELF' and attributes(legacy) == saved and [call('DSPSPLF', f'SPLF({row[0]})')['tables'][0]['rows'][0] for row in spooled] == texts)
            report['result'] = 'PASS'
    finally:
        if runtime:
            report['operations'] = runtime.calls; report['runtime_log'] = runtime.runtime_log
        args.evidence.parent.mkdir(parents=True, exist_ok=True)
        args.evidence.write_text(json.dumps(report, indent=2) + '\n')


if __name__ == '__main__':main()
