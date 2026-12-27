#!/usr/bin/env python3
"""Actual C compiler output preservation, no-clobber race and runtime replacement."""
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

GOOD = 'int main(void){return 7;}\n'
BAD = 'extern int l400_publication_missing_symbol(void);int main(void){return l400_publication_missing_symbol();}\n'


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--bin-dir', type=Path, required=True)
    parser.add_argument('--evidence', type=Path, required=True)
    args = parser.parse_args()
    if args.evidence.exists():
        parser.error('Preserve existing evidence')
    binaries = args.bin_dir.resolve()
    env = dict(os.environ, L400_TOOLCHAIN_ARTIFACT_ONLY='1')
    for name in ['L400_RUNTIME_SOCKET', 'L400_RUNTIME_FD', 'L400_ROOT', 'L400_RUN_DIR', 'L400_SPOOL_DIR']:
        env.pop(name, None)
    report = {'result': 'FAIL', 'scope': 'Actual same-UID cached C frontend/linker, private files only: standalone/artifact-only publication, syntax/link failures, preexisting aliases, deterministic target-collision wrapper executing real compiler, explicitly synthetic producer alias/malformed negatives, actual authenticated C compile/replacement. No host security/installation/network/container, root0/ARM64/full/foreignUID/power-loss or installed acceptance', 'checks': [], 'commands': [], 'operations': [], 'binaries_sha256': {n: hashlib.sha256((binaries / n).read_bytes()).hexdigest() for n in ['c400c', 'l400-runtime', 'libl400.a']}}
    runtime = None

    def check(label, valid):
        report['checks'].append({'label': label, 'status': 'PASS' if valid else 'FAIL'})
        print(('PASS ' if valid else 'FAIL ') + label, flush=True)
        if not valid:
            raise AssertionError(label)

    def run(argv, selected_env=env):
        done = subprocess.run([str(a) for a in argv], env=selected_env, text=True, capture_output=True, timeout=20)
        report['commands'].append({'argv': list(map(str, argv)), 'exit': done.returncode, 'stdout': done.stdout, 'stderr': done.stderr})
        return done

    def compile(source, output, selected_env=env, includes=()):
        argv = [binaries / 'c400c', '--input', source, '--output', output]
        for include in includes:
            argv.extend(['--include', include])
        return run(argv, selected_env)

    def attributes(path):
        return {name: os.getxattr(path, name).hex() for name in os.listxattr(path)}

    try:
        with tempfile.TemporaryDirectory(prefix='l400-c400-publication-native-') as directory:
            d = Path(directory); good = d / 'good.c'; bad = d / 'bad.c'; invalid = d / 'invalid.c'
            good.write_text(GOOD); bad.write_text(BAD); invalid.write_text('int main( {\n')
            artifact = d / 'artifact'
            result = compile(good, artifact)
            check('actual artifact-only ELF executes and has one link without catalog attrs', result.returncode == 0 and artifact.read_bytes().startswith(b'\x7fELF') and artifact.stat().st_nlink == 1 and not any(n.startswith('user.l400.') for n in os.listxattr(artifact)) and run([artifact]).returncode == 7)
            golden = artifact.read_bytes()
            direct_env = env.copy(); direct_env.pop('L400_TOOLCHAIN_ARTIFACT_ONLY')
            direct = d / 'cataloged'
            result = compile(good, direct, direct_env)
            manifest = dict(line.split('=', 1) for line in os.getxattr(direct, 'user.l400.toolchain.manifest').decode().splitlines()) if direct.exists() else {}
            report['standalone_manifest'] = manifest
            check('actual standalone catalogs complete ELF and manifest before publication', result.returncode == 0 and os.getxattr(direct, 'user.l400.objtype') == b'*PGM' and manifest.get('toolchain') == 'c400c' and manifest.get('manifest_version') == '1' and manifest.get('checksum') == hashlib.sha256(direct.read_bytes()).hexdigest() and manifest.get('size') == str(direct.stat().st_size) and manifest.get('source') == str(good.resolve()) and direct.stat().st_nlink == 1 and run([direct]).returncode == 7)
            before = direct.read_bytes(); metadata = attributes(direct)
            for label, selected in [('artifact-only', env), ('standalone', direct_env)]:
                result = compile(bad, direct, selected)
                check(label + ' rejects existing usable output before compiler and preserves bytes metadata', result.returncode != 0 and 'Output already exists' in result.stderr and 'Resolving the AST' not in result.stdout and direct.read_bytes() == before and attributes(direct) == metadata and run([direct]).returncode == 7)
            dangling = d / 'dangling'; dangling.symlink_to(d / 'absent-target')
            result = compile(good, dangling)
            check('preexisting dangling output symlink is rejected without creating its referent', result.returncode != 0 and dangling.is_symlink() and not (d / 'absent-target').exists())
            alias = d / 'alias'; os.link(direct, alias)
            result = compile(good, alias)
            check('preexisting hardlink preserves both names and catalog metadata', result.returncode != 0 and alias.read_bytes() == before and direct.read_bytes() == before and attributes(direct) == metadata)
            folder = d / 'existing-directory'; folder.mkdir()
            check('preexisting directory is never replaced', compile(good, folder).returncode != 0 and folder.is_dir() and not list(folder.iterdir()))
            for label, source in [('syntax', invalid), ('link', bad)]:
                output = d / ('failed-' + label)
                result = compile(source, output)
                check('actual ' + label + ' failure publishes no partial ELF and removes private staging', result.returncode != 0 and not output.exists() and not list(d.glob('.c400c-*')))
            includes = d / 'headers with spaces'; includes.mkdir(); (includes / 'value.h').write_text('#define RESULT 7\n')
            strange = d / '-source with spaces.c'; strange.write_text('#include <value.h>\nint main(void){return RESULT;}\n')
            output = d / 'program with spaces'
            check('canonical input and include paths preserve spaces and leading-dash basename', compile(strange, output, includes=[includes]).returncode == 0 and run([output]).returncode == 7)

            actual = shutil.which('clang') or shutil.which('cc')
            if actual is None:
                raise AssertionError('Cached real C compiler unavailable')
            tools = d / 'race-tools'; tools.mkdir(); marker = d / 'compiler-entered'; release = d / 'release-compiler'
            wrapper = tools / 'clang'
            wrapper.write_text(f'#!{sys.executable}\nimport os,sys,time\nfrom pathlib import Path\nactual={actual!r}\nif "--version" not in sys.argv:\n Path({str(marker)!r}).write_text("entered")\n deadline=time.monotonic()+10\n while not Path({str(release)!r}).exists():\n  if time.monotonic()>deadline:raise SystemExit(92)\n  time.sleep(.01)\nos.execv(actual,[actual,*sys.argv[1:]])\n'); wrapper.chmod(0o700)
            race_env = dict(env, PATH=str(tools) + os.pathsep + env['PATH'])
            target = d / 'racing-output'; argv = [str(binaries / 'c400c'), '--input', str(good), '--output', str(target)]
            child = subprocess.Popen(argv, env=race_env, text=True, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
            try:
                deadline = time.monotonic() + 12
                while not marker.exists() and child.poll() is None and time.monotonic() < deadline:
                    time.sleep(.01)
                if not marker.exists():
                    raise AssertionError('Race compiler did not reach synchronization point')
                target.write_bytes(golden); target.chmod(0o700)
            finally:
                release.touch()
            stdout, stderr = child.communicate(timeout=15)
            report['commands'].append({'argv': argv, 'exit': child.returncode, 'stdout': stdout, 'stderr': stderr, 'scope': 'deterministic publication race wrapper invokes actual compiler after competing target creation'})
            check('actual compiler publication race preserves concurrently created usable program', child.returncode != 0 and target.read_bytes() == golden and run([target]).returncode == 7 and not list(d.glob('.c400c-*')))

            synthetic = d / 'synthetic-tools'; synthetic.mkdir()
            for kind in ['not-elf', 'symlink', 'hardlink', 'missing']:
                producer = synthetic / 'clang'
                action = {'not-elf': 'output.write_bytes(b"not ELF")', 'symlink': f'output.symlink_to({str(direct)!r})', 'hardlink': f'os.link({str(direct)!r},output)', 'missing': 'pass'}[kind]
                producer.write_text(f'#!{sys.executable}\nimport os,sys\nfrom pathlib import Path\nif "--version" in sys.argv:raise SystemExit(0)\noutput=Path(sys.argv[sys.argv.index("-o")+1])\n{action}\n'); producer.chmod(0o700)
                fake_env = dict(direct_env, PATH=str(synthetic) + os.pathsep + env['PATH'])
                target = d / ('synthetic-' + kind)
                result = compile(good, target, fake_env)
                check('synthetic successful producer ' + kind + ' rejected before publication or alias catalog change', result.returncode != 0 and not target.exists() and not target.is_symlink() and direct.read_bytes() == before and attributes(direct) == metadata and not list(d.glob('.c400c-*')))
        with PrivateRuntime(binaries) as runtime:
            call = runtime.call
            runtime.compile_member('CSAFE', '#include <stdio.h>\nint main(void){puts("ORIGINAL-C");return 0;}\n', 'C')
            path = runtime.root / 'QGPL/CSAFE'
            check('actual authenticated service compiles C with fresh artifact-only output', 'ORIGINAL-C' in json.dumps(call('CALL', 'PGM(QGPL/CSAFE)')))
            original = path.read_bytes(); original_metadata = attributes(path)

            def source(text):
                revision = call('L400SRC', 'OP(READ)', 'FILE(QGPL/CTXSRC)', 'MBR(CSAFE)')['tables'][0]['rows'][0][1]
                quoted = "'" + text.replace("'", "''") + "'"
                call('L400SRC', 'OP(WRITE)', 'FILE(QGPL/CTXSRC)', 'MBR(CSAFE)', f'CONTENT({quoted})', f'REVISION({revision})')

            source(BAD)
            call('CRTPGM', 'PGM(QGPL/CSAFE)', 'SRCFILE(QGPL/CTXSRC)', 'SRCMBR(CSAFE)', 'REPLACE(*YES)', success=False)
            check('actual failed authenticated replacement preserves previous ELF and catalog metadata', path.read_bytes() == original and attributes(path) == original_metadata and 'ORIGINAL-C' in json.dumps(call('CALL', 'PGM(QGPL/CSAFE)')))
            source('#include <stdio.h>\nint main(void){puts("REBUILT-C");return 0;}\n')
            call('CRTPGM', 'PGM(QGPL/CSAFE)', 'SRCFILE(QGPL/CTXSRC)', 'SRCMBR(CSAFE)', 'REPLACE(*YES)')
            check('actual successful authenticated replacement still publishes and executes new C program', path.read_bytes() != original and 'REBUILT-C' in json.dumps(call('CALL', 'PGM(QGPL/CSAFE)')))
            report['result'] = 'PASS'
    finally:
        if runtime:
            report['operations'] = runtime.calls
            report['runtime_log'] = runtime.runtime_log
        args.evidence.parent.mkdir(parents=True, exist_ok=True)
        args.evidence.write_text(json.dumps(report, indent=2) + '\n')


if __name__ == '__main__':
    main()
