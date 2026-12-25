#!/usr/bin/env python3
"""Private own-UID actual SEU line commands, C compilation and failure boundaries."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import select
import subprocess
import sys
import time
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
    names = ['l400-runtime', 'c400c', 'cob400c', 'os400-tui', 'examples/seu_lines_probe']
    report = {'result': 'FAIL', 'scope': 'Actual SEU line commands TestBackend keys/cursors/80x24 and132x24, authenticated own-UID source/compile/CALL with the cached native C compiler. COBOL wrapper configuration is unused by this new C-only probe; the separate D07Z regression executes COBOL. Synthetic own-UID source authority mutation labelled. Not installed rootfs, general ABI/ILE/debugger/G07/full/ISO/ARM64/PG/Oracle or physical remote terminal qualification. No container/install/host/security/access/credentials changes.', 'checks': [], 'commands': [], 'binaries_sha256': {n: digest(b / n) for n in names}}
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
        for language, name in [('c', 'c400c'), ('cobol', 'cob400c')]:
            wrapper = rt.directory / (language + '-wrapper')
            wrapper.write_text(f'#!{sys.executable}\nimport os,sys\nos.environ.update({cobenv if language == "cobol" else {}!r})\nwith open({str(counter)!r},"a") as f:f.write({language!r}+"\\n")\nos.execv({str(b / name)!r},[{name!r},*sys.argv[1:]])\n')
            wrapper.chmod(0o700)
            config[language] = str(wrapper)
        rt.config.write_text(json.dumps(config))
        (rt.root / '.seu-line-fixture').write_bytes(b'private own-UID SEU line fixture')
        rt.start()
        env = dict(rt.env, L400_ROOT=str(rt.root), L400_RUN_DIR=str(rt.directory / 'run'), L400_SPOOL_DIR=str(rt.directory / 'spool'))
        return [str(b / 'examples/seu_lines_probe'), str(rt.endpoint), str(rt.root), str(counter)], env

    try:
        with PrivateRuntime(b) as rt:
            argv, env = setup(rt)
            result = subprocess.run(argv, env=env, text=True, capture_output=True, timeout=45)
            report['commands'].append({'argv': argv, 'exit': result.returncode, 'stdout': result.stdout, 'stderr': result.stderr})
            check('actual line commands and authenticated compilation probe completes', result.returncode == 0)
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
            check('lost transport retains unsaved line edit without compilation or ambient fallback', child.returncode == 0 and 'PASS disconnected line edit cannot save' in output)
            child = None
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
