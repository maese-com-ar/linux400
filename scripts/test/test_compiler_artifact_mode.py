#!/usr/bin/env python3
"""Real standalone C/CL/COBOL output modes; no service/full/ISO qualification."""
import argparse
import json
import os
from pathlib import Path
import subprocess
import tempfile


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--bin-dir', type=Path, default=Path('target/debug'))
    parser.add_argument('--cobol-toolchain-root', type=Path, required=True)
    parser.add_argument('--evidence', type=Path, required=True)
    args = parser.parse_args()
    binaries = args.bin_dir.resolve()
    cob = args.cobol_toolchain_root.resolve()
    environment = dict(os.environ, L400_LIB_PATH=str(binaries),
        COBC=str(cob/'usr/bin/cobc'), COB_CONFIG_DIR=str(cob/'usr/share/gnucobol/config'),
        COB_COPY_DIR=str(cob/'usr/share/gnucobol/copy'),
        COB_CFLAGS=f'-std=gnu17 -I{cob}/usr/include',
        COB_LIBS=f'-L{cob}/usr/lib/x86_64-linux-gnu -lcob',
        LD_LIBRARY_PATH=str(cob/'usr/lib/x86_64-linux-gnu')+':'+os.environ.get('LD_LIBRARY_PATH', ''))
    for key in ['L400_TOOLCHAIN_ARTIFACT_ONLY', 'L400_RUNTIME_FD', 'L400_RUNTIME_SOCKET']:
        environment.pop(key, None)
    evidence = {'scope': __doc__, 'checks': [], 'responses': []}

    def check(label, predicate):
        if not predicate:
            raise AssertionError(label)
        evidence['checks'].append(label)
        print('PASS', label, flush=True)

    try:
        with tempfile.TemporaryDirectory(prefix='l400-artifact-modes-') as temporary:
            root = Path(temporary)
            sources = [
                ('c400c', 'c', 'int main(void) { return 42; }', 42, ''),
                ('clc', 'clp', "PGM\nSNDPGMMSG MSG('ARTIFACT-CL-OK')\nENDPGM\n", 0, 'ARTIFACT-CL-OK'),
                ('cob400c', 'cob', 'identification division.\nprogram-id. hello.\nprocedure division.\n display "ARTIFACT-COBOL-OK"\n stop run.\n', 0, 'ARTIFACT-COBOL-OK'),
            ]
            for compiler, extension, text, expected_exit, marker in sources:
                source = root/('source.'+extension)
                source.write_text(text)
                for value in [None, '1', 'true']:
                    output = root/(compiler+'-'+str(value))
                    env = dict(environment)
                    if value is not None:
                        env['L400_TOOLCHAIN_ARTIFACT_ONLY'] = value
                    result = subprocess.run([str(binaries/compiler), '--input', str(source), '--output', str(output)], env=env, capture_output=True, text=True, timeout=40)
                    evidence['responses'].append({'compiler': compiler, 'value': value, 'exit_code': result.returncode, 'stdout': result.stdout, 'stderr': result.stderr})
                    check(f'{compiler} mode {value} compiles actual source', result.returncode == 0)
                    check(f'{compiler} mode {value} creates ELF', output.read_bytes()[:4] == b'\x7fELF')
                    attributes = {name: os.getxattr(output, name) for name in os.listxattr(output) if name.startswith('user.l400.')}
                    check(f'{compiler} mode {value} preserves explicit catalog policy', not attributes if value == '1' else attributes.get('user.l400.objtype') == b'*PGM' and 'user.l400.id' in attributes and 'user.l400.toolchain' in attributes)
                    run = subprocess.run([str(output)], env=env, capture_output=True, text=True, timeout=10)
                    check(f'{compiler} mode {value} executes generated program', run.returncode == expected_exit and marker in run.stdout)
        evidence['result'] = 'passed'
    except Exception as error:
        evidence.update(result='failed', error=str(error))
        raise
    finally:
        args.evidence.parent.mkdir(parents=True, exist_ok=True)
        args.evidence.write_text(json.dumps(evidence, indent=2)+'\n')


if __name__ == '__main__':
    main()
