"""Cargo target runner for the PID-limited Oracle worker."""
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile


def sealed_execution():
    """Exact cases that require executable sealed memfd images on the release host."""
    names = Path(__file__).with_name('sealed_execution.txt').read_text().splitlines()
    if (not names or names != sorted(set(names)) or
            any(not re.fullmatch(r'service::[a-zA-Z0-9_:]+', name) for name in names)):
        raise ValueError('Invalid release-host test inventory')
    return names


def verify_release(log, required):
    passed = re.findall(r'^test (\S+) \.\.\. ok$', log, re.MULTILINE)
    missing = [name for name in required if passed.count(name) != 1]
    if missing:
        raise ValueError(f'Missing or duplicate release-host execution: {missing}')
    print(f'Confirmed {len(required)} sealed execution tests on the release host')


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


def run(binary, args, release_only=()):
    if not re.fullmatch(r'l400-[a-f0-9]{16}', Path(binary).name):
        return subprocess.call([binary, *args])
    if args != ['--test-threads=1']:
        raise ValueError('Expected an unfiltered serial workspace test')
    # Cached database handles keep background threads alive for the lifetime
    # of the process. Start a new process before reaching the service PID cap.
    names = inventory(subprocess.check_output([binary, '--list', '--format', 'terse'], text=True))
    if set(release_only) - set(names) or len(release_only) >= len(names):
        raise ValueError('Stale release-host inventory')
    for name in release_only:
        print(f'Requires release host for sealed execution: {name}', flush=True)
    names = [name for name in names if name not in release_only]
    print(f'Running {len(names)} libl400 cases in groups of 24', flush=True)
    failed = False
    for begin in range(0, len(names), 24):
        batch = names[begin:begin + 24]
        command = [binary, '--exact', *args, *batch]
        # Relative database paths need a writable CWD. Source inputs remain
        # available via the compile-time CARGO_MANIFEST_DIR, mounted read-only.
        with tempfile.TemporaryDirectory(prefix='l400-unit-') as cwd:
            result = subprocess.run(command, text=True, cwd=cwd, stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
        print(result.stdout, end='', flush=True)
        counts = re.findall(r'^running (\d+) tests?$', result.stdout, re.MULTILINE)
        if result.returncode or counts != [str(len(batch))]:
            print(f'Failed or incomplete libl400 batch starting at {begin}', file=sys.stderr)
            failed = True
    if not failed and release_only and 'L400_ARM_INVENTORY' in os.environ:
        with Path(os.environ['L400_ARM_INVENTORY']).open('x') as output:
            output.writelines(name + '\n' for name in names)
    return int(failed)


if __name__ == '__main__':
    if len(sys.argv) == 3 and sys.argv[1] == '--verify-release':
        verify_release(Path(sys.argv[2]).read_text(), sealed_execution())
        sys.exit(0)
    # The runner applies only to the outer Cargo invocation.
    for abi in ('GNU', 'MUSL'):
        os.environ.pop(f'CARGO_TARGET_AARCH64_UNKNOWN_LINUX_{abi}_RUNNER', None)
    sys.exit(run(sys.argv[1], sys.argv[2:], sealed_execution()))
