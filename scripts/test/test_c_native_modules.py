#!/usr/bin/env python3
"""Actual native C module/static binding snapshots; no installed kernel acceptance."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import struct
import subprocess
import sys
import tempfile
import time
from local_runtime_fixture import PrivateRuntime


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--bin-dir', required=True, type=Path)
    parser.add_argument('--evidence', required=True, type=Path)
    args = parser.parse_args()
    if args.evidence.exists():
        parser.error('Preserve existing evidence')
    binaries = args.bin_dir.resolve()
    env = dict(os.environ, L400_TOOLCHAIN_ARTIFACT_ONLY='1')
    for key in ['L400_RUNTIME_SOCKET', 'L400_RUNTIME_FD', 'L400_ROOT', 'L400_RUN_DIR', 'L400_SPOOL_DIR']:
        env.pop(key, None)
    direct_env = env.copy(); direct_env.pop('L400_TOOLCHAIN_ARTIFACT_ONLY')
    report = {'result': 'FAIL', 'scope': 'Actual own-UID cached C compiler/linker, standalone native relocatable producer, private bounded static snapshots and direct catalog metadata; actual own-UID CALL rejection by type only. Synthetic malformed compiler output explicitly labelled. No authenticated service module creation/binding, installed BPF/kernel/ARM64/foreignUID/ISO/power-loss, host/credentials/installation/infra/container/network changes', 'checks': [], 'commands': [], 'binaries_sha256': {n: digest(binaries / n) for n in ['c400c', 'l400-runtime', 'libl400.a']}}
    runtime = None

    def check(label, condition):
        report['checks'].append({'label': label, 'status': 'PASS' if condition else 'FAIL'})
        print(('PASS ' if condition else 'FAIL ') + label, flush=True)
        if not condition:
            raise AssertionError(label)

    def run(argv, selected=env):
        done = subprocess.run(list(map(str, argv)), env=selected, text=True, capture_output=True, timeout=25)
        report['commands'].append({'argv': list(map(str, argv)), 'exit': done.returncode, 'stdout': done.stdout, 'stderr': done.stderr})
        return done

    def compile(source, target, *, module=False, links=(), selected=env):
        argv = [binaries / 'c400c', '--input', source, '--output', target]
        if module:
            argv.append('--module')
        for path in links:
            argv.extend(['--link', path])
        return run(argv, selected)

    def manifest(path):
        return dict(line.split('=', 1) for line in os.getxattr(path, 'user.l400.toolchain.manifest').decode().splitlines())

    def attrs(path):
        return {k: os.getxattr(path, k).hex() for k in os.listxattr(path)}

    try:
        with tempfile.TemporaryDirectory(prefix='l400-c-native-modules-') as directory:
            d = Path(directory); source = d / 'module.c'; other_source = d / 'other.c'; main_source = d / 'main.c'
            source.write_text('int answer(void){return 40;}\n'); other_source.write_text('int other(void){return 2;}\n')
            main_source.write_text('extern int answer(void),other(void);int main(void){return answer()+other();}\n')
            a = d / 'answer.o'; b = d / 'other.o'
            no_runtime = dict(env, L400_LIB_PATH=str(d / 'nonexistent-runtime'))
            result = compile(source, a, module=True, selected=no_runtime)
            check('actual artifact-only module compiles without runtime link and is non-executable ET_REL', result.returncode == 0 and a.read_bytes()[:7] == b'\x7fELF\x02\x01\x01' and struct.unpack_from('<H', a.read_bytes(), 16)[0] == 1 and a.stat().st_mode & 0o777 == 0o600 and not any(k.startswith('user.l400.') for k in os.listxattr(a)))
            result = compile(other_source, b, module=True, selected=direct_env)
            bm = manifest(b) if b.exists() else {}
            check('actual direct module is cataloged MODULE/C with matching constructor manifest', result.returncode == 0 and os.getxattr(b, 'user.l400.objtype') == b'*MODULE' and os.getxattr(b, 'user.l400.objattr') == b'C' and bm.get('checksum') == digest(b) and bm.get('size') == str(b.stat().st_size) and bm.get('source') == str(other_source.resolve()) and b.stat().st_mode & 0o777 == 0o600)
            before = b.read_bytes(); before_attrs = attrs(b)
            result = compile(other_source, b, module=True, selected=direct_env)
            check('existing module output is preserved with its catalog metadata', result.returncode != 0 and b.read_bytes() == before and attrs(b) == before_attrs and 'Output already exists' in result.stderr)
            linked = d / 'bound-program'
            result = compile(main_source, linked, links=[a, b], selected=direct_env)
            lm = manifest(linked) if linked.exists() else {}
            check('actual two-module native static program executes and records ordered byte fingerprints', result.returncode == 0 and run([linked]).returncode == 42 and lm.get('binding_version') == '1' and lm.get('binding_mode') == 'static' and lm.get('module_count') == '2' and lm.get('module_0_sha256') == digest(a) and lm.get('module_1_sha256') == digest(b) and lm.get('module_0_size') == str(a.stat().st_size) and lm.get('module_1_size') == str(b.stat().st_size) and '.c400c-' not in str(lm) and os.getxattr(linked, 'user.l400.objtype') == b'*PGM')
            artifact = d / 'artifact-program'
            result = compile(main_source, artifact, links=[a, b])
            check('artifact-only static program executes without importing module catalog attrs', result.returncode == 0 and run([artifact]).returncode == 42 and not any(k.startswith('user.l400.') for k in os.listxattr(artifact)))
            missing = d / 'missing.o'; unresolved = d / 'unresolved.c'; unresolved.write_text('extern int unavailable(void);int answer(void){return unavailable();}\n')
            check('actual module permits unresolved references for later static link', compile(unresolved, missing, module=True).returncode == 0)
            for label, links in [('missing-symbol', [a]), ('duplicate-symbol', [a, missing, b]), ('unresolved-module', [missing, b])]:
                target = d / label
                result = compile(main_source, target, links=links)
                check('actual final linker rejects ' + label + ' without publishing or leaking staging', result.returncode != 0 and not target.exists() and not list(d.glob('.c400c-*')))
            invalid = d / 'invalid.c'; invalid.write_text('int broken( {\n'); target = d / 'syntax-module'
            check('actual module syntax failure leaves no module or private staging', compile(invalid, target, module=True).returncode != 0 and not target.exists() and not list(d.glob('.c400c-*')))
            result = compile(source, d / 'conflict', module=True, links=[a])
            check('module production cannot also request program static binding', result.returncode != 0 and 'cannot be used with' in result.stderr and not (d / 'conflict').exists())
            for label, links in [('duplicate', [a, d / '.' / 'answer.o']), ('count', [a] * 9)]:
                target = d / ('reject-' + label)
                result = compile(main_source, target, links=links)
                check(label + ' module input rejected before invoking compiler', result.returncode != 0 and 'Usando compilador' not in result.stdout and not target.exists() and not list(d.glob('.c400c-*')))
            link = d / 'symlink.o'; link.symlink_to(a)
            hard = d / 'hardlink.o'; os.link(b, hard)
            fifo = d / 'fifo.o'; os.mkfifo(fifo)
            for label, path in [('symlink', link), ('hardlink', hard), ('fifo', fifo)]:
                target = d / ('reject-' + label)
                result = compile(main_source, target, links=[path])
                check(label + ' module input rejected without blocking or publication', result.returncode != 0 and 'Usando compilador' not in result.stdout and not target.exists() and not list(d.glob('.c400c-*')))
            hard.unlink()
            original = a.read_bytes()
            variants = {'program-kind': (16, b'\x02\x00'), 'wrong-machine': (18, b'\x00\x00'), 'class32': (4, b'\x01'), 'big-endian': (5, b'\x02'), 'version': (20, b'\x02'), 'header-size': (52, b'\x20\x00')}
            for label, (offset, changed) in variants.items():
                content = bytearray(original); content[offset:offset+len(changed)] = changed; bad = d / (label + '.o'); bad.write_bytes(content)
                target = d / ('reject-' + label)
                result = compile(main_source, target, links=[bad])
                check('synthetic mutated actual ELF header ' + label + ' rejected before compiler', result.returncode != 0 and 'Usando compilador' not in result.stdout and not target.exists())
            short = d / 'short.o'; short.write_bytes(original[:63]); target = d / 'reject-short'
            check('truncated module header rejected before compiler', compile(main_source, target, links=[short]).returncode != 0 and not target.exists())
            oversized = d / 'oversized.o'
            with oversized.open('wb') as stream:
                stream.write(original[:64]); stream.truncate(16 * 1024**2 + 1)
            target = d / 'reject-size'; result = compile(main_source, target, links=[oversized])
            check('module size cap enforced before compiler without publishing', result.returncode != 0 and 'Usando compilador' not in result.stdout and not target.exists())
            large = []
            for i in range(5):
                path = d / f'aggregate-{i}.o'
                with path.open('wb') as stream:
                    stream.write(original[:64]); stream.truncate(16 * 1024**2)
                large.append(path)
            target = d / 'reject-aggregate'; result = compile(main_source, target, links=large)
            check('aggregate module cap enforced before compiler and snapshots removed', result.returncode != 0 and '64MiB' in result.stderr and 'Usando compilador' not in result.stdout and not target.exists() and not list(d.glob('.c400c-*')))
            actual = shutil.which('clang') or shutil.which('cc')
            if actual is None:
                raise AssertionError('Cached real C compiler unavailable')
            tools = d / 'race-tools'; tools.mkdir(); marker = d / 'entered'; release = d / 'release'
            wrapper = tools / 'clang'
            wrapper.write_text(f'#!{sys.executable}\nimport os,sys,time\nfrom pathlib import Path\nif "--version" not in sys.argv:\n Path({str(marker)!r}).touch()\n deadline=time.monotonic()+10\n while not Path({str(release)!r}).exists():\n  if time.monotonic()>deadline:raise SystemExit(92)\n  time.sleep(.01)\nos.execv({actual!r},[{actual!r},*sys.argv[1:]])\n'); wrapper.chmod(0o700)
            race_env = dict(direct_env, PATH=str(tools) + os.pathsep + env['PATH'])
            target = d / 'snapshot-program'; argv = [str(binaries / 'c400c'), '--input', str(main_source), '--output', str(target), '--link', str(a), '--link', str(b)]
            child = subprocess.Popen(argv, env=race_env, text=True, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
            try:
                deadline = time.monotonic() + 12
                while not marker.exists() and child.poll() is None and time.monotonic() < deadline:
                    time.sleep(.01)
                if not marker.exists():
                    raise AssertionError('Real compiler did not reach snapshot synchronization point')
                a.write_bytes(b'original module deliberately changed after capture')
            finally:
                release.touch()
            stdout, stderr = child.communicate(timeout=20)
            report['commands'].append({'argv': argv, 'exit': child.returncode, 'stdout': stdout, 'stderr': stderr, 'scope': 'controlled actual-compiler race after snapshots; original input changed before real link'})
            sm = manifest(target) if target.exists() else {}
            check('actual linker uses captured module bytes and manifest despite original mutation', child.returncode == 0 and run([target]).returncode == 42 and sm.get('module_0_sha256') == hashlib.sha256(original).hexdigest() and sm.get('module_0_sha256') != digest(a) and not list(d.glob('.c400c-*')))
            a.write_bytes(original)
            a.unlink(); b.unlink()
            check('static program remains usable after original module deletion without adoption/relink', run([target]).returncode == 42 and run([linked]).returncode == 42)
            fake = d / 'fake-tools'; fake.mkdir(); producer = fake / 'clang'
            producer.write_text(f'#!{sys.executable}\nimport shutil,sys\nif "--version" in sys.argv:raise SystemExit(0)\nshutil.copyfile({str(linked)!r},sys.argv[sys.argv.index("-o")+1])\n'); producer.chmod(0o700)
            target = d / 'wrong-producer-kind'; result = compile(source, target, module=True, selected=dict(direct_env, PATH=str(fake)+os.pathsep+env['PATH']))
            check('synthetic successful compiler executable cannot be published as MODULE', result.returncode != 0 and 'unsupported native ELF kind' in result.stderr and not target.exists() and not list(d.glob('.c400c-*')))
            with PrivateRuntime(binaries) as runtime:
                module = runtime.root / 'QGPL/NATMOD'
                result = compile(source, module, module=True, selected=direct_env)
                response = runtime.call('DSPOBJD', 'OBJ(QGPL/NATMOD)')
                rejected = runtime.call('CALL', 'PGM(QGPL/NATMOD)', success=False)
                check('actual own-UID runtime describes native MODULE and rejects CALL by object type', result.returncode == 0 and '*MODULE' in json.dumps(response) and rejected['code'] == 'CPF0001' and rejected['message'] == 'Not Found: QGPL/NATMOD *PGM')
            report['result'] = 'PASS'
    finally:
        if runtime:
            report['operations'] = runtime.calls
            report['runtime_log'] = runtime.runtime_log
        args.evidence.parent.mkdir(parents=True, exist_ok=True)
        args.evidence.write_text(json.dumps(report, indent=2) + '\n')


if __name__ == '__main__':
    main()
