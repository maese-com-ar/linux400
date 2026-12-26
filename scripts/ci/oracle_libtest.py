"""Cargo target runner for the PID-limited Oracle worker."""
import os
from pathlib import Path
import re
import subprocess
import sys


def inventory(lines):
    names = []
    for line in lines.splitlines():
        name, separator, kind = line.rpartition(': ')
        if not name or not separator or kind != 'test' or name.startswith('-'):
            raise ValueError(f'Unexpected libtest entry: {line!r}')
        names.append(name)
    if not names or len(set(names)) != len(names):
        raise ValueError('Empty or ambiguous libtest inventory')
    return names


def run(binary, args):
    if not re.fullmatch(r'l400-[a-f0-9]{16}', Path(binary).name):
        return subprocess.call([binary, *args])
    if args != ['--test-threads=1']:
        raise ValueError('Expected an unfiltered serial workspace test')
    # Cached database handles keep background threads alive for the lifetime
    # of the process. Start a new process before reaching the service PID cap.
    names = inventory(subprocess.check_output([binary, '--list', '--format', 'terse'], text=True))
    print(f'Running all {len(names)} libl400 cases in groups of 24', flush=True)
    failed = False
    for begin in range(0, len(names), 24):
        batch = names[begin:begin + 24]
        command = [binary, '--exact', *args, *batch]
        result = subprocess.run(command, text=True, stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
        print(result.stdout, end='', flush=True)
        counts = re.findall(r'^running (\d+) tests?$', result.stdout, re.MULTILINE)
        if result.returncode or counts != [str(len(batch))]:
            print(f'Failed or incomplete libl400 batch starting at {begin}', file=sys.stderr)
            failed = True
    return int(failed)


if __name__ == '__main__':
    # The runner applies only to the outer Cargo invocation.
    for abi in ('GNU', 'MUSL'):
        os.environ.pop(f'CARGO_TARGET_AARCH64_UNKNOWN_LINUX_{abi}_RUNNER', None)
    sys.exit(run(sys.argv[1], sys.argv[2:]))
