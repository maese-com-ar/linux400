#!/usr/bin/env python3
"""Own-UID real compiler diagnostics, structured ABI, and authenticated SEU navigation."""
import argparse
from concurrent.futures import ThreadPoolExecutor
import hashlib
import json
import os
from pathlib import Path
import select
import subprocess
import sys
import time
from local_runtime_fixture import PrivateRuntime


COLUMNS = ['SOURCE', 'FILE_ID', 'SOURCE_SHA256', 'LINE', 'COLUMN', 'LEVEL', 'MESSAGE']
BAD = 'int main(void) {\n return missing_name;\n}\n'
C_CLIENT = r'''#include <stdint.h>
#include <stdio.h>
#include <string.h>
extern uint32_t l400_command_buffer(const unsigned char*,uint32_t);
extern uint32_t l400_result_cstring(uint32_t,uint32_t,uint32_t,unsigned char*,uint32_t,uint32_t*);
extern uint32_t l400_last_cpf_code(void);
extern void l400_clear_status(void);
int main(void){
 const unsigned char command[]="CRTPGM PGM(QGPL/OLD) SRCFILE(QGPL/DIAGSRC) SRCMBR(BAD) REPLACE(*YES)";
 if(!l400_command_buffer(command,sizeof(command)-1))return 1;
 uint32_t cpf=l400_last_cpf_code(),n=0; unsigned char value[4096];
 const char *expected[]={"QGPL/DIAGSRC(BAD)",0,0,"2",0,"ERROR",0};
 for(uint32_t c=0;c<7;c++){
  if(l400_result_cstring(0,0,c,value,sizeof(value),&n)||!n)return 2;
  if(expected[c]&&strcmp((char*)value,expected[c]))return 3;
  if(c==2&&n!=64)return 4;
  if(l400_last_cpf_code()!=cpf)return 5;
 }
 if(l400_result_cstring(0,0,7,value,sizeof(value),&n)!=2)return 6;
 if(l400_last_cpf_code()!=cpf)return 7;
 l400_clear_status();puts("C-DIAGNOSTIC-RESULT-NO-REEXECUTE");return 0;
}
'''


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
    names = ['l400-runtime', 'l400cmd', 'c400c', 'clc', 'cob400c', 'libl400.a', 'examples/source_diagnostics_probe']
    report = {'result': 'FAIL', 'scope': 'Actual own-UID native C/CL/cached GnuCOBOL failures, authenticated structured results/C ABI/CLI, and real PDM/SEU TestBackend cursor/key interaction. Private compiler pause/catalog mutations labelled synthetic. No foreignUID, installed rootfs, ISO, ARM64, kernel enforcement, Oracle, general ABI/ILE/debugger or host/container/security changes.', 'checks': [], 'commands': [], 'binaries_sha256': {n: digest(b / n) for n in names}}
    runtime = None
    child = None

    def check(label, valid):
        report['checks'].append({'label': label, 'status': 'PASS' if valid else 'FAIL'})
        print(('PASS ' if valid else 'FAIL ') + label, flush=True)
        if not valid:
            raise AssertionError(label)

    def run(argv, env):
        result = subprocess.run(list(map(str, argv)), env=env, text=True, capture_output=True, timeout=45)
        report['commands'].append({'argv': list(map(str, argv)), 'exit': result.returncode, 'stdout': result.stdout, 'stderr': result.stderr})
        return result

    def configure(rt):
        rt.stop()
        tools = rt.directory / 'tools'
        tools.mkdir()
        counter = tools / 'counter'
        flag, marker, release = [tools / n for n in ['pause', 'entered', 'release']]
        config = json.loads(rt.config.read_text())
        for language, frontend in [('c', 'c400c'), ('cl', 'clc'), ('cobol', 'cob400c')]:
            wrapper = tools / language
            wrapper.write_text(f'#!{sys.executable}\nimport os,sys,time\nfrom pathlib import Path\nos.environ.update({cobenv if language == "cobol" else {}!r})\nwith open({str(counter)!r},"a") as f:f.write({language!r}+"\\n")\nif Path({str(flag)!r}).exists():\n Path({str(marker)!r}).touch()\n deadline=time.monotonic()+12\n while not Path({str(release)!r}).exists():\n  if time.monotonic()>deadline:raise SystemExit(92)\n  time.sleep(.01)\nos.execv({str(b / frontend)!r},[{frontend!r},*sys.argv[1:]])\n')
            wrapper.chmod(0o700)
            config[language] = str(wrapper)
        rt.config.write_text(json.dumps(config))
        (rt.root / '.compiler-diagnostic-fixture').write_bytes(b'private own-UID compiler diagnostic fixture')
        rt.start()
        return counter, flag, marker, release

    def count(counter):
        return len(counter.read_text().splitlines()) if counter.exists() else 0

    try:
        with PrivateRuntime(b) as runtime:
            counter, flag, marker, release = configure(runtime)
            env = dict(runtime.env, L400_ROOT=str(runtime.root), L400_RUN_DIR=str(runtime.directory / 'run'), L400_SPOOL_DIR=str(runtime.directory / 'spool'))
            result = run([b / 'examples/source_diagnostics_probe', runtime.endpoint, runtime.root, counter], env)
            check('actual PDM/SEU C CL COBOL failures and source navigation probe succeeds', result.returncode == 0)
            for label in result.stdout.splitlines():
                if label.startswith('PASS '):
                    check(label[5:], True)
            call = runtime.call
            call('CRTSRCPF', 'FILE(QGPL/DIAGSRC)')

            def source(name, text, new=False):
                if new:
                    call('ADDPFM', 'FILE(QGPL/DIAGSRC)', f'MBR({name})', 'SRCTYPE(C)')
                revision = call('L400SRC', 'OP(READ)', 'FILE(QGPL/DIAGSRC)', f'MBR({name})')['tables'][0]['rows'][0][1]
                literal = "'" + text.replace("'", "''") + "'"
                call('L400SRC', 'OP(WRITE)', 'FILE(QGPL/DIAGSRC)', f'MBR({name})', f'CONTENT({literal})', f'REVISION({revision})')

            source('BAD', 'int main(void){return 0;}\n', True)
            options = ['PGM(QGPL/OLD)', 'SRCFILE(QGPL/DIAGSRC)', 'SRCMBR(BAD)', 'REPLACE(*YES)']
            call('CRTPGM', *options)
            program = runtime.root / 'QGPL/OLD'
            prior = program.read_bytes()
            attributes = {n: os.getxattr(program, n) for n in os.listxattr(program)}
            source('BAD', BAD)
            response = call('CRTPGM', *options, success=False)
            report['structured_failure'] = response
            table = response['tables'][0]
            rows = [dict(zip(table['columns'], row)) for row in table['rows']]
            file = runtime.root / 'QGPL/DIAGSRC'
            check('failed structured response carries seven bounded snapshot fields without worker path disclosure', table['columns'] == COLUMNS and 0 < len(rows) <= 64 and all(r['SOURCE'] == 'QGPL/DIAGSRC(BAD)' and r['FILE_ID'] == os.getxattr(file, 'user.l400.id').decode() and r['SOURCE_SHA256'] == hashlib.sha256(BAD.encode()).hexdigest() and 0 < int(r['LINE']) <= len(BAD.split('\n')) and len(r['MESSAGE'].encode()) <= 2048 for r in rows) and '/l400-compile-' not in json.dumps(response))
            runtime.compile_member('DIAGAPI', C_CLIENT, 'C')
            before = count(counter)
            api = call('CALL', 'PGM(QGPL/DIAGAPI)')
            check('existing C result ABI reads all diagnostic fields preserving CPF and does not repeat command', 'C-DIAGNOSTIC-RESULT-NO-REEXECUTE' in api['message'] and count(counter) == before + 1)
            before = count(counter)
            cli = run([b / 'l400cmd', 'CRTPGM', *options], dict(env, L400_RUNTIME_SOCKET=str(runtime.endpoint)))
            check('actual CLI returns failed CPF and sanitized compiler source location once', cli.returncode != 0 and 'CPF0001' in cli.stdout and 'source.c:2:' in cli.stdout and count(counter) == before + 1)
            command = runtime.root / 'QSYS/CRTPGM'
            saved_command = os.getxattr(command, 'user.l400.cmd.schema')
            saved_file = {n: os.getxattr(file, n) for n in os.listxattr(file)}
            with ThreadPoolExecutor(max_workers=1) as pool:
                for scenario in ['source-content', 'source-id', 'source-authority', 'command-schema']:
                    marker.unlink(missing_ok=True)
                    release.unlink(missing_ok=True)
                    flag.touch()
                    future = pool.submit(call, 'CRTPGM', *options, success=False)
                    try:
                        deadline = time.monotonic() + 12
                        while not marker.exists() and not future.done() and time.monotonic() < deadline:
                            time.sleep(.01)
                        if not marker.exists():
                            raise AssertionError('Actual compiler did not reach pause: ' + scenario)
                        if scenario == 'source-content':
                            (file / 'BAD').write_text(BAD + '\n')
                        elif scenario == 'source-id':
                            os.setxattr(file, 'user.l400.id', b'synthetic-different-id')
                        elif scenario == 'source-authority':
                            os.setxattr(file, 'user.l400.owner', b'SYNTHETICOWNER')
                            os.setxattr(file, 'user.l400.owner_uid', b'4294967294')
                        else:
                            os.setxattr(command, 'user.l400.cmd.schema', b'78')
                    finally:
                        release.touch()
                    try:
                        refused = future.result(timeout=35)
                        report.setdefault('synthetic_paused_denials', []).append({'scenario': scenario, 'response': refused})
                        check('actual failed compiler suppresses navigable records after synthetic ' + scenario, not refused.get('tables', []) and program.read_bytes() == prior and all(os.getxattr(program, n) == v for n, v in attributes.items()))
                    finally:
                        flag.unlink(missing_ok=True)
                        (file / 'BAD').write_text(BAD)
                        for n, v in saved_file.items():
                            os.setxattr(file, n, v)
                        os.setxattr(command, 'user.l400.cmd.schema', saved_command)
            report['calls'] = runtime.calls
        # A fresh private runtime/process checks transport loss without client fallback.
        with PrivateRuntime(b) as runtime:
            counter, *_ = configure(runtime)
            env = dict(runtime.env, L400_ROOT=str(runtime.root), L400_RUN_DIR=str(runtime.directory / 'run'), L400_SPOOL_DIR=str(runtime.directory / 'spool'))
            argv = [str(b / 'examples/source_diagnostics_probe'), str(runtime.endpoint), str(runtime.root), str(counter), 'disconnect']
            child = subprocess.Popen(argv, env=env, text=True, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE, bufsize=1)
            output = ''
            deadline = time.monotonic() + 30
            while 'READY-DISCONNECT\n' not in output:
                if child.poll() is not None or time.monotonic() > deadline:
                    raise AssertionError('Probe did not reach disconnect checkpoint: ' + output)
                if select.select([child.stdout], [], [], .1)[0]:
                    # Read the descriptor directly so TextIO buffering cannot hide READY.
                    output += os.read(child.stdout.fileno(), 65536).decode()
            runtime.stop()
            tail, errors = child.communicate('\n', timeout=15)
            output += tail
            report['commands'].append({'argv': argv, 'exit': child.returncode, 'stdout': output, 'stderr': errors})
            check('disconnected authenticated source read refuses cached jump without compiler replay or fallback', child.returncode == 0 and 'PASS disconnected source access' in output)
            child = None
        report['result'] = 'PASS'
    except BaseException as error:
        report['error'] = repr(error)
        raise
    finally:
        if child is not None and child.poll() is None:
            child.kill()
            child.communicate(timeout=5)
        if runtime is not None:
            report['runtime_log'] = runtime.runtime_log
        args.evidence.parent.mkdir(parents=True, exist_ok=True)
        args.evidence.write_text(json.dumps(report, indent=2) + '\n')


if __name__ == '__main__':
    main()
