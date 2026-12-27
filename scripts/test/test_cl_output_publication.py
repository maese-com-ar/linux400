#!/usr/bin/env python3
"""Real CL publication/link failure preservation and located diagnostic priority."""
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

GOOD = "PGM\nSNDPGMMSG MSG('ORIGINAL-CL')\nENDPGM\n"
BAD = "PGM\nDCL VAR(&F) TYPE(*LGL) LEN(2)\nENDPGM\n"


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
    report = {'result': 'FAIL', 'scope': 'Actual own-UID cached CL/C frontend/linker and private namespace, no-clobber/private intermediates/located diagnostics, actual compiler race, explicitly synthetic final-producer negatives and incomplete shared runtime for real link failure; actual authenticated CL replacement. No installed library/host/security/network/container/infra change, LLVM/root0/ARM64/full/foreignUID/power-loss or installed acceptance', 'checks': [], 'commands': [], 'operations': [], 'binaries_sha256': {n: hashlib.sha256((binaries / n).read_bytes()).hexdigest() for n in ['clc', 'l400-runtime', 'libl400.a']}}
    runtime = None

    def check(label, valid):
        report['checks'].append({'label': label, 'status': 'PASS' if valid else 'FAIL'})
        print(('PASS ' if valid else 'FAIL ') + label, flush=True)
        if not valid:
            raise AssertionError(label)

    def run(argv, selected=env):
        done = subprocess.run(list(map(str, argv)), env=selected, text=True, capture_output=True, timeout=20)
        report['commands'].append({'argv': list(map(str, argv)), 'exit': done.returncode, 'stdout': done.stdout, 'stderr': done.stderr})
        return done

    def compile(source, output, selected=env):
        return run([binaries / 'clc', '--input', source, '--output', output], selected)

    def attributes(path):
        return {name: os.getxattr(path, name).hex() for name in os.listxattr(path)}

    def no_sidecars(target):
        return not Path(str(target) + '.o').exists() and not Path(str(target) + '.o.tmp.c').exists()

    try:
        with tempfile.TemporaryDirectory(prefix='l400-cl-publication-native-') as directory:
            d = Path(directory); good = d / 'good.clp'; bad = d / 'bad.clp'; good.write_text(GOOD); bad.write_text(BAD)
            artifact = d / 'artifact'
            result = compile(good, artifact)
            check('actual artifact-only CL executes with one link and no public intermediates or catalog attrs', result.returncode == 0 and 'ORIGINAL-CL' in run([artifact]).stdout and artifact.stat().st_nlink == 1 and no_sidecars(artifact) and not any(n.startswith('user.l400.') for n in os.listxattr(artifact)))
            golden = artifact.read_bytes()
            direct_env = env.copy(); direct_env.pop('L400_TOOLCHAIN_ARTIFACT_ONLY')
            direct = d / 'cataloged'; result = compile(good, direct, direct_env)
            manifest = dict(line.split('=', 1) for line in os.getxattr(direct, 'user.l400.toolchain.manifest').decode().splitlines()) if direct.exists() else {}
            report['standalone_manifest'] = manifest
            check('standalone CL publishes complete metadata manifest and legacy constructor marker', result.returncode == 0 and os.getxattr(direct, 'user.l400.objtype') == b'*PGM' and os.getxattr(direct, 'user.l400.signature') == b'manifest:v1' and manifest.get('toolchain') == 'clc' and manifest.get('checksum') == hashlib.sha256(direct.read_bytes()).hexdigest() and manifest.get('source') == str(good) and direct.stat().st_nlink == 1 and no_sidecars(direct))
            original = direct.read_bytes(); metadata = attributes(direct)
            for label, selected in [('artifact-only', env), ('standalone', direct_env)]:
                result = compile(good, direct, selected)
                check(label + ' existing valid target rejects before native emission and preserves old program', result.returncode != 0 and 'Output already exists' in result.stderr and 'AST processed' not in result.stdout and direct.read_bytes() == original and attributes(direct) == metadata and 'ORIGINAL-CL' in run([direct]).stdout)
            invalids = [(BAD, 2), ("PGM\nDCL VAR(&F) TYPE(*LGL)\nCHGVAR VAR('F') VALUE(1)\nENDPGM\n", 3)]
            for index, (source, line) in enumerate(invalids):
                path = d / f'located-{index}.clp'; path.write_text(source)
                result = compile(path, direct)
                check('located language error precedes existing-output rejection: ' + str(index), result.returncode != 0 and f'CPF0006 line={line} column=1' in result.stderr and 'Output already exists' not in result.stderr and direct.read_bytes() == original and attributes(direct) == metadata and no_sidecars(direct))
            dangling = d / 'dangling'; dangling.symlink_to(d / 'absent-referent')
            check('dangling target symlink is preserved and never followed', compile(good, dangling).returncode != 0 and dangling.is_symlink() and not (d / 'absent-referent').exists())
            alias = d / 'alias'; os.link(direct, alias)
            check('hardlink target preserves both names and original catalog', compile(good, alias).returncode != 0 and alias.read_bytes() == original and direct.read_bytes() == original and attributes(direct) == metadata)
            folder = d / 'directory'; folder.mkdir()
            check('directory target is rejected without replacement', compile(good, folder).returncode != 0 and folder.is_dir() and not list(folder.iterdir()))
            sidecar_target = d / 'with-sidecars'; obj = Path(str(sidecar_target) + '.o'); cfile = Path(str(sidecar_target) + '.o.tmp.c')
            obj.write_bytes(b'CALLER-OBJECT'); cfile.write_bytes(b'CALLER-SOURCE')
            check('successful CL build leaves existing caller sibling object and source untouched', compile(good, sidecar_target).returncode == 0 and obj.read_bytes() == b'CALLER-OBJECT' and cfile.read_bytes() == b'CALLER-SOURCE' and 'ORIGINAL-CL' in run([sidecar_target]).stdout)
            fresh = d / 'failed-syntax'
            result = compile(bad, fresh)
            check('fresh invalid CL creates no executable intermediate or private directory', result.returncode != 0 and 'CPF0006 line=2 column=1' in result.stderr and not fresh.exists() and no_sidecars(fresh) and not list(d.glob('.clc-*')))
            actual = shutil.which('cc')
            if actual is None:
                raise AssertionError('Cached real C compiler unavailable')
            library = d / 'incomplete-runtime'; library.mkdir(); stub = d / 'stub.c'; stub.write_text('int l400_synthetic_stub(void){return 0;}\n')
            result = run([actual, '-shared', '-fPIC', stub, '-o', library / 'libl400.so'])
            check('incomplete runtime is compiled privately without altering installed libraries', result.returncode == 0)
            fresh = d / 'failed-link'; result = compile(good, fresh, dict(env, L400_LIB_PATH=str(library)))
            check('real final linker failure with synthetic incomplete runtime publishes no partial or sidecars', result.returncode != 0 and not fresh.exists() and no_sidecars(fresh) and not list(d.glob('.clc-*')))
            strange = d / '-source with spaces.clp'; strange.write_text(GOOD); output = d / 'program with spaces'
            check('CL paths with spaces and leading-dash source retain original source banner', compile(strange, output).returncode == 0 and str(strange) in run([output]).stdout and no_sidecars(output))

            tools = d / 'race-tools'; tools.mkdir(); marker = d / 'linker-entered'; release = d / 'release-linker'; wrapper = tools / 'cc'
            wrapper.write_text(f'#!{sys.executable}\nimport os,sys,time\nfrom pathlib import Path\nactual={actual!r}\nif "--version" not in sys.argv and "-c" not in sys.argv:\n Path({str(marker)!r}).write_text("entered")\n deadline=time.monotonic()+10\n while not Path({str(release)!r}).exists():\n  if time.monotonic()>deadline:raise SystemExit(92)\n  time.sleep(.01)\nos.execv(actual,[actual,*sys.argv[1:]])\n'); wrapper.chmod(0o700)
            race_env = dict(env, PATH=str(tools) + os.pathsep + env['PATH']); target = d / 'racing-output'
            argv = [str(binaries / 'clc'), '--input', str(good), '--output', str(target)]
            child = subprocess.Popen(argv, env=race_env, text=True, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
            try:
                deadline = time.monotonic() + 12
                while not marker.exists() and child.poll() is None and time.monotonic() < deadline:
                    time.sleep(.01)
                if not marker.exists():
                    raise AssertionError('Final linker did not reach synchronization point')
                target.write_bytes(golden); target.chmod(0o700)
            finally:
                release.touch()
            stdout, stderr = child.communicate(timeout=15)
            report['commands'].append({'argv': argv, 'exit': child.returncode, 'stdout': stdout, 'stderr': stderr, 'scope': 'final linker wrapper executes real CC after competing target appears'})
            check('real CL final-link publication race preserves concurrent usable target and its namespace', child.returncode != 0 and target.read_bytes() == golden and 'ORIGINAL-CL' in run([target]).stdout and no_sidecars(target) and not list(d.glob('.clc-*')))
            synthetic = d / 'synthetic-tools'; synthetic.mkdir()
            for kind in ['not-elf', 'symlink', 'hardlink', 'missing']:
                producer = synthetic / 'cc'
                action = {'not-elf': 'output.write_bytes(b"not ELF")', 'symlink': f'output.symlink_to({str(direct)!r})', 'hardlink': f'os.link({str(direct)!r},output)', 'missing': 'pass'}[kind]
                producer.write_text(f'#!{sys.executable}\nimport os,sys\nfrom pathlib import Path\nactual={actual!r}\nif "--version" in sys.argv or "-c" in sys.argv:os.execv(actual,[actual,*sys.argv[1:]])\noutput=Path(sys.argv[sys.argv.index("-o")+1])\n{action}\n'); producer.chmod(0o700)
                target = d / ('synthetic-' + kind); selected = dict(direct_env, PATH=str(synthetic) + os.pathsep + env['PATH'])
                result = compile(good, target, selected)
                check('synthetic final producer ' + kind + ' rejected before publication or alias metadata change', result.returncode != 0 and not target.exists() and not target.is_symlink() and direct.read_bytes() == original and attributes(direct) == metadata and no_sidecars(target) and not list(d.glob('.clc-*')))
        with PrivateRuntime(binaries) as runtime:
            call = runtime.call; runtime.compile_member('CLSAFE', GOOD)
            path = runtime.root / 'QGPL/CLSAFE'
            check('actual authenticated service creates and executes CL from new private output', 'ORIGINAL-CL' in json.dumps(call('CALL', 'PGM(QGPL/CLSAFE)')))
            previous = path.read_bytes(); previous_metadata = attributes(path)

            def source(text):
                revision = call('L400SRC', 'OP(READ)', 'FILE(QGPL/CTXSRC)', 'MBR(CLSAFE)')['tables'][0]['rows'][0][1]
                quoted = "'" + text.replace("'", "''") + "'"
                call('L400SRC', 'OP(WRITE)', 'FILE(QGPL/CTXSRC)', 'MBR(CLSAFE)', f'CONTENT({quoted})', f'REVISION({revision})')

            source(BAD)
            rejected = call('CRTCLPGM', 'PGM(QGPL/CLSAFE)', 'SRCFILE(QGPL/CTXSRC)', 'SRCMBR(CLSAFE)', 'REPLACE(*YES)', success=False)
            check('failed authenticated CL replacement retains prior ELF catalog and usable program with diagnostic', path.read_bytes() == previous and attributes(path) == previous_metadata and 'CPF0006' in json.dumps(rejected) and 'ORIGINAL-CL' in json.dumps(call('CALL', 'PGM(QGPL/CLSAFE)')))
            source("PGM\nSNDPGMMSG MSG('REBUILT-CL')\nENDPGM\n")
            call('CRTCLPGM', 'PGM(QGPL/CLSAFE)', 'SRCFILE(QGPL/CTXSRC)', 'SRCMBR(CLSAFE)', 'REPLACE(*YES)')
            check('successful authenticated CL replacement still executes rebuilt program', path.read_bytes() != previous and 'REBUILT-CL' in json.dumps(call('CALL', 'PGM(QGPL/CLSAFE)')))
            report['result'] = 'PASS'
    finally:
        if runtime:
            report['operations'] = runtime.calls; report['runtime_log'] = runtime.runtime_log
        args.evidence.parent.mkdir(parents=True, exist_ok=True)
        args.evidence.write_text(json.dumps(report, indent=2) + '\n')


if __name__ == '__main__':
    main()
