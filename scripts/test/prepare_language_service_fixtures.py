#!/usr/bin/env python3
"""Compile only the known project COBOL/RPG providers for static fixture linking.

This prepares data and relocatables, never loads packages or executes providers.
The caller pins the exact unit-test frontend crate and existing project tools.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import platform
import struct
import subprocess
import sys


def sha(data):
    return hashlib.sha256(data).hexdigest()


def prepare(args):
    repo = Path(__file__).resolve().parents[2]
    args.directory.mkdir(mode=0o700, parents=False, exist_ok=False)
    base = repo / 'libl400/src/service/activation/binder'
    target = dict(operating_system='linux', architecture={'arm64': 'aarch64'}.get(platform.machine(), platform.machine()), endian=sys.byteorder, pointer_bits=struct.calcsize('P') * 8, environment=args.target_env)
    integer = dict(kind='int16')
    decimal = dict(kind='decimal', precision=31, scale=2)
    char = dict(kind='character', length=8)

    def parameter(name, mode, scalar):
        return dict(name=name, mode=mode, scalar=scalar)

    def export(name, symbol, result, parameters=()):
        return dict(name=name, native_symbol=symbol, semantic_version=1, parameters=list(parameters), result=result, context='none')

    def descriptor(provider, producer, exports):
        return dict(descriptor_version=1, abi='l400-service-text-static-v1', provider=provider, producer=producer, target=target, exports=exports)

    def field(name, width, scale, row):
        line = list(' ' * 44)
        line[5] = 'A'
        line[18:18 + len(name)] = name
        line[29:34] = f'{width:>5}'
        line[34] = 'S'
        line[35:37] = f'{scale:>2}'
        line[37] = 'O'
        line[38:41] = f'{row:>3}'
        line[41:44] = '  1'
        return ''.join(line) + '\n'

    cob = descriptor('COBSTATE', 'gnucobol-3.2-text-v1', [
        export('POST', 'cob_post_v1', decimal, [parameter('DELTA', 'value', decimal), parameter('NOTE', 'copy_in_out', char), parameter('COUNT', 'copy_out', integer), parameter('LOCAL', 'copy_out', integer)]),
        export('READ', 'cob_read_v1', decimal)])
    state_source = '     A          R STATE\n' + field('COUNT', 5, 0, 1) + field('TOTAL', 31, 2, 2)
    cob_config = dict(descriptor=cob, bindings=dict(state_source=state_source, state_format='STATE', state_prefix='SSTATE', initial={'COUNT': '0', 'TOTAL': '9007199254740992.03'}, exports=[dict(name='POST', prefix='CPST', module='COBE2POST'), dict(name='READ', prefix='CRD', module='COBE2READ')]))
    cob_source = (base / 'cobol/fixture/post.cob').read_bytes() + (base / 'cobol/fixture/read.cob').read_bytes()
    rpg = descriptor('RPGLEDGER', 'rpg-free1-native-procedure-v1', [
        export('POST', 'rpg_post_v1', decimal, [parameter('DELTA', 'value', decimal), parameter('NOTE', 'copy_in_out', char), parameter('RECEIPT', 'copy_in_out', integer), parameter('FLAG', 'copy_in_out', dict(kind='indicator')), parameter('POLICY', 'value', integer)]),
        export('READ', 'rpg_read_v1', decimal), export('COUNTER', 'rpg_counter_v1', integer)])
    rpg_source = (base / 'rpg/provider.rpgle').read_bytes()
    recipes = [('cobol', cob_source, cob_config), ('rpg', rpg_source, dict(descriptor=rpg, steps=100000, call_depth=32))]
    result = {}
    for language, source, config in recipes:
        source_path = args.directory / f'{language}.source'
        config_path = args.directory / f'{language}.json'
        package_path = args.directory / f'{language}.srvpkg'
        source_path.write_bytes(source)
        config_path.write_text(json.dumps(config))
        if language == 'cobol':
            command = [str(args.cob400c), '--srvpgm', '--service-config', str(config_path), '--input', str(source_path), '--output', str(package_path)]
        else:
            command = [str(args.rpg400c), '--mode', 'srvpgm', '--service-config', str(config_path), '--input', str(source_path), '--output', str(package_path), '--service-compiler', str(args.srv400c), '--frontend-rlib', str(args.frontend_rlib), '--frontend-dependencies', str(args.frontend_rlib.parent), '--frontend-sha256', sha(args.frontend_rlib.read_bytes()), '--rustc', str(args.rustc)]
        env = os.environ.copy()
        env['L400_TOOLCHAIN_ARTIFACT_ONLY'] = '1'
        run = subprocess.run(command, env=env, capture_output=True)
        (args.directory / f'{language}.stdout').write_bytes(run.stdout)
        (args.directory / f'{language}.stderr').write_bytes(run.stderr)
        if run.returncode:
            raise SystemExit(run.stderr.decode(errors='replace'))
        data = package_path.read_bytes()
        assert data[:12] == b'L400SERVICE1'
        n = struct.unpack('<I', data[12:16])[0]
        header, payload = json.loads(data[16:16 + n]), data[16 + n:]
        assert header['descriptor'] == config['descriptor'] and header['payload_sha256'] == sha(payload)
        if language == 'rpg':
            assert payload.startswith(b'L400RPGSERVICE1\n')
            native = payload.split(b'\n', 3)[3]
        else:
            assert payload.startswith(b'L400COBREG1')
            at = len(b'L400COBREG1')
            for _ in range(1 + len(config['descriptor']['exports'])):
                n = struct.unpack('<I', payload[at:at + 4])[0]
                at += 4 + n
            native = payload[at:]
        assert native[:9] == b'L400SRVC2'
        n = struct.unpack('<I', native[9:13])[0]
        recipe, module = json.loads(native[13:13 + n]), native[13 + n:]
        assert recipe['version'] == 2 and recipe['language'] == language
        assert recipe['source_sha256'] == sha(source) and recipe['module_sha256'] == sha(module)
        assert module[:7] == b'\x7fELF\x02\x01\x01' and struct.unpack('<H', module[16:18])[0] == 1
        module_path = args.directory / f'{language}.o'
        module_path.write_bytes(module)
        result[language] = dict(command=command, recipe=recipe, package=str(package_path), package_sha256=sha(data), module=str(module_path), module_sha256=sha(module), provider_execution=False)
    result['tools'] = {str(p): sha(p.read_bytes()) for p in [args.cob400c, args.rpg400c, args.srv400c, args.frontend_rlib, args.rustc]}
    (args.directory / 'manifest.json').write_text(json.dumps(result, indent=2) + '\n')
    print(json.dumps(result, indent=2))


if __name__ == '__main__':
    p = argparse.ArgumentParser(description=__doc__)
    for name in ['cob400c', 'rpg400c', 'srv400c', 'frontend-rlib', 'rustc', 'directory']:
        p.add_argument('--' + name, type=Path, required=True)
    p.add_argument('--target-env', choices=['gnu', 'musl'], required=True)
    prepare(p.parse_args())
