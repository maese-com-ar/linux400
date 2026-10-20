#!/usr/bin/env python3
"""Private own-UID actual shared PDM/SEU source references and authority/revision boundaries."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import select
import subprocess
import sys
import time
from concurrent.futures import ThreadPoolExecutor
from local_runtime_fixture import PrivateRuntime


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--bin-dir', type=Path, required=True)
    parser.add_argument('--cobol-toolchain-root', type=Path, required=True)
    parser.add_argument('--evidence', type=Path, required=True)
    args = parser.parse_args()
    if args.evidence.exists():
        parser.error('Preserve existing evidence')
    b = args.bin_dir.resolve()
    cob = args.cobol_toolchain_root.resolve()
    lib = cob / 'usr/lib/x86_64-linux-gnu'
    cobenv = {'COBC': str(cob / 'usr/bin/cobc'), 'COB_CONFIG_DIR': str(cob / 'usr/share/gnucobol/config'), 'COB_COPY_DIR': str(cob / 'usr/share/gnucobol/copy'), 'COB_CFLAGS': f'-std=gnu17 -I{cob / "usr/include"}', 'COB_LIBS': f'-L{lib} -Wl,-rpath,{lib} -lcob', 'LD_LIBRARY_PATH': str(lib)}
    names = ['l400-runtime', 'c400c', 'cob400c', 'os400-tui', 'examples/source_references_probe']
    report = {'result': 'FAIL', 'scope': 'Actual PDM/SEU direct captured source references TestBackend80x24/132x24, authenticated C/CL/COBOL main/include snapshots and CALL with cached glibc GnuCOBOL/private RPATH. Genuine raw CLI legacy coverage gap. Synthetic own-UID xattr/authority/corruption/size/cap negatives and actual paused compiler before publication. No per-line dates/sequence, symbol graph or transitive module references. Not installed rootfs, general ABI/ILE/debugger/G07/full/ISO/ARM64/PG/Oracle or physical remote terminal qualification. No container/install/host/security/access/credentials changes.', 'checks': [], 'commands': [], 'binaries_sha256': {n: digest(b / n) for n in names}}
    rt = child = None

    def check(label, ok):
        report['checks'].append({'label': label, 'status': 'PASS' if ok else 'FAIL'})
        print(('PASS ' if ok else 'FAIL ') + label, flush=True)
        if not ok:
            raise AssertionError(label)

    def setup(rt):
        rt.stop()
        counter = rt.directory / 'compiler-count'
        config = json.loads(rt.config.read_text())
        for language, name in [('c', 'c400c'), ('cl', 'clc'), ('cobol', 'cob400c')]:
            wrapper = rt.directory / (language + '-wrapper')
            wrapper.write_text(f'#!{sys.executable}\nimport os,sys\nos.environ.update({cobenv if language == "cobol" else {}!r})\nwith open({str(counter)!r},"a") as f:f.write({language!r}+"\\n")\nos.execv({str(b / name)!r},[{name!r},*sys.argv[1:]])\n')
            wrapper.chmod(0o700)
            config[language] = str(wrapper)
        rt.config.write_text(json.dumps(config))
        (rt.root / '.source-reference-fixture').write_bytes(b'private own-UID source reference fixture')
        rt.start()
        legacy_source = rt.directory / 'legacy.c'
        legacy_source.write_text('int main(void){return 0;}\n')
        result = subprocess.run([str(b / 'c400c'), '--input', str(legacy_source), '--output', str(rt.root / 'QGPL/LEGACY')], env=dict(rt.env, L400_LIB_PATH=str(b)), capture_output=True, text=True, timeout=20)
        if result.returncode:raise AssertionError('Genuine legacy CLI fixture failed: ' + result.stderr)
        env = dict(rt.env, L400_ROOT=str(rt.root), L400_RUN_DIR=str(rt.directory / 'run'), L400_SPOOL_DIR=str(rt.directory / 'spool'))
        return [str(b / 'examples/source_references_probe'), str(rt.endpoint), str(rt.root), str(counter)], env

    try:
        with PrivateRuntime(b) as rt:
            argv, env = setup(rt)
            result = subprocess.run(argv, env=env, text=True, capture_output=True, timeout=65)
            report['commands'].append({'argv': argv, 'exit': result.returncode, 'stdout': result.stdout, 'stderr': result.stderr})
            check('actual shared source reference probe completes', result.returncode == 0)
            for label in result.stdout.splitlines():
                if label.startswith('PASS '):
                    check(label[5:], True)
        with PrivateRuntime(b) as rt:
            argv, env = setup(rt)
            argv.append('disconnect')
            child = subprocess.Popen(argv, env=env, text=True, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
            output = ''
            deadline = time.monotonic() + 30
            while 'READY-DISCONNECT\n' not in output:
                if child.poll() is not None or time.monotonic() > deadline:
                    raise AssertionError('Probe failed before disconnect checkpoint: ' + output)
                if select.select([child.stdout], [], [], .1)[0]:
                    output += os.read(child.stdout.fileno(), 65536).decode()
            rt.stop()
            tail, errors = child.communicate('\n', timeout=15)
            output += tail
            report['commands'].append({'argv': argv, 'exit': child.returncode, 'stdout': output, 'stderr': errors})
            check('disconnected source reference refresh refuses ambient fallback', child.returncode == 0 and 'PASS disconnected refresh purges references' in output)
            child = None
        with PrivateRuntime(b) as rt:
            argv, env = setup(rt)
            call = rt.call
            call('CRTSRCPF', 'FILE(QGPL/RACESRC)')
            call('ADDPFM', 'FILE(QGPL/RACESRC)', 'MBR(MAIN)', 'SRCTYPE(C)')
            source = rt.root / 'QGPL/RACESRC/MAIN'
            revision = call('L400SRC', 'OP(READ)', 'FILE(QGPL/RACESRC)', 'MBR(MAIN)')['tables'][0]['rows'][0][1]
            call('L400SRC', 'OP(WRITE)', 'FILE(QGPL/RACESRC)', 'MBR(MAIN)', "CONTENT('int main(void){return 0;}\n')", f'REVISION({revision})')
            def compile_plain(success=True):
                return call('CRTPGM', 'PGM(QGPL/RACE)', 'SRCFILE(QGPL/RACESRC)', 'SRCMBR(MAIN)', 'REPLACE(*YES)', success=success)
            compile_plain()
            target = rt.root / 'QGPL/RACE'
            cmd = rt.root / 'QSYS/CRTPGM'
            rt.stop()
            flag, marker, release = [rt.directory / n for n in ['pause', 'entered', 'release']]
            wrapper = rt.directory / 'paused-c400c'
            wrapper.write_text(f'#!{sys.executable}\nimport os,sys,time\nfrom pathlib import Path\nif Path({str(flag)!r}).exists():\n Path({str(marker)!r}).touch()\n deadline=time.monotonic()+12\n while not Path({str(release)!r}).exists():\n  if time.monotonic()>deadline:raise SystemExit(92)\n  time.sleep(.01)\nos.execv({str(b / "c400c")!r},["c400c",*sys.argv[1:]])\n')
            wrapper.chmod(0o700)
            config=json.loads(rt.config.read_text());config['c']=str(wrapper);rt.config.write_text(json.dumps(config));rt.start()
            def attrs(p):return {n:os.getxattr(p,n) for n in os.listxattr(p)}
            def restore(p, original):
                for n in set(os.listxattr(p))-set(original):os.removexattr(p,n)
                for n,v in original.items():os.setxattr(p,n,v)
            with ThreadPoolExecutor(max_workers=1) as executor:
                for scenario in ['source-bytes','source-id','source-authority','command-schema','target-id','target-authority']:
                    source_file=source.parent
                    saved={p:attrs(p) for p in [source_file,target,cmd]}
                    source_bytes=source.read_bytes();target_bytes=target.read_bytes()
                    marker.unlink(missing_ok=True);release.unlink(missing_ok=True);flag.touch()
                    future=executor.submit(compile_plain,False)
                    try:
                        deadline=time.monotonic()+12
                        while not marker.exists() and not future.done() and time.monotonic()<deadline:time.sleep(.01)
                        if not marker.exists():raise AssertionError('Missing actual compiler pause: '+scenario)
                        if scenario=='source-bytes':source.write_bytes(b'int main(void){return 1;}\n')
                        elif scenario=='source-id':os.setxattr(source_file,'user.l400.id',b'synthetic-source-id')
                        elif scenario=='source-authority':
                            os.setxattr(source_file,'user.l400.owner_uid',b'4294967294');os.setxattr(source_file,'user.l400.owner',b'SYNTHETICOWNER')
                        elif scenario=='command-schema':os.setxattr(cmd,'user.l400.cmd.schema',b'78')
                        elif scenario=='target-id':os.setxattr(target,'user.l400.id',b'synthetic-target-id')
                        else:
                            os.setxattr(target,'user.l400.owner_uid',b'4294967294');os.setxattr(target,'user.l400.owner',b'SYNTHETICOWNER')
                    finally:release.touch();flag.unlink(missing_ok=True)
                    try:
                        denied=future.result(timeout=25)
                        expected=dict(saved[target])
                        if scenario=='target-id':expected['user.l400.id']=b'synthetic-target-id'
                        elif scenario=='target-authority':expected.update({'user.l400.owner_uid':b'4294967294','user.l400.owner':b'SYNTHETICOWNER'})
                        reason = {'source-bytes':'Source record content hash differs', 'source-id':'Source identity or contents changed before publication', 'source-authority':'Authority insufficient for source file', 'command-schema':'Command definition differs from current shared catalog', 'target-id':'Replacement target identity or authority changed before publication', 'target-authority':'Replacement target identity or authority changed before publication'}[scenario]
                        report.setdefault('paused_compile_observations', []).append({'scenario':scenario,'response':denied,'expected_reason':reason,'previous_program_sha256':hashlib.sha256(target_bytes).hexdigest(),'observed_program_sha256':digest(target),'private_target_attributes_preserved_except_fixture_mutation':attrs(target)==expected})
                        check('actual plain compiler revalidates synthetic '+scenario+' and preserves previous program',denied['code']!='CPF0000' and reason in denied['message'] and target.read_bytes()==target_bytes and attrs(target)==expected)
                    finally:
                        if source.read_bytes()!=source_bytes:source.write_bytes(source_bytes)
                        for p,original in saved.items():restore(p,original)
            compile_plain()
            response=call('DSPPGM','PGM(QGPL/RACE)')
            check('successful plain recompile still records main after refusal scenarios',response['tables'][0]['rows'][0][response['tables'][0]['columns'].index('INPUT_COUNT')]=='1')
        report['result'] = 'PASS'
    except BaseException as error:
        report['error'] = repr(error)
        raise
    finally:
        if child is not None and child.poll() is None:
            child.kill()
            child.communicate(timeout=5)
        if rt is not None:
            report['runtime_log'] = rt.runtime_log
        args.evidence.parent.mkdir(parents=True, exist_ok=True)
        args.evidence.write_text(json.dumps(report, indent=2) + '\n')


if __name__ == '__main__':
    main()
