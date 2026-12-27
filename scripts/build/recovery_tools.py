"""Build pinned rescue tools offline and verify the bytes copied to each ISO."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import tempfile

BASE = Path(__file__).resolve().parent
TOOLS = ('age', 'age-keygen')
PINS = json.loads((BASE / 'distribution_sources.json').read_bytes())['age_go']


def check(directory):
    if set(PINS['binaries']) != set(TOOLS):
        raise ValueError('Incomplete recovery manifest')
    for name in TOOLS:
        path = directory / name
        if path.is_symlink() or not path.is_file() or not os.access(path, os.X_OK):
            raise ValueError(f'Missing regular recovery tool {name}')
        if hashlib.sha256(path.read_bytes()).hexdigest() != PINS['binaries'][name]:
            raise ValueError(f'Unapproved recovery tool {name}')
    return dict(compiler=PINS['compiler'], modules=PINS['modules'], binaries=PINS['binaries'])


def build(destination, fetch):
    env = dict(os.environ, CGO_ENABLED='0', GOARCH='amd64', GOAMD64='v1', GOOS='linux',
               GOFLAGS='', GOTOOLCHAIN='local', GOWORK='off', GOENV='off', GOEXPERIMENT='')
    if not fetch:
        env['GOPROXY'] = 'off'

    def go(*args):
        return subprocess.check_output(['go', *args], cwd=BASE / 'recovery', env=env, text=True)

    if go('env', 'GOVERSION').strip() != PINS['compiler']:
        raise ValueError('Use the reviewed Go compiler for recovery media')
    if fetch:
        go('mod', 'download')
    go('mod', 'verify')
    if destination.exists() or destination.is_symlink():
        raise FileExistsError(destination)
    with tempfile.TemporaryDirectory(dir=destination.parent) as tmp:
        out = Path(tmp) / 'bin'
        out.mkdir()
        go('build', '-mod=readonly', '-buildvcs=false', '-trimpath', '-ldflags=-s -w -buildid=',
           '-o', str(out), *(f'filippo.io/age/cmd/{name}' for name in TOOLS))
        for name in TOOLS:
            report = go('version', '-m', str(out / name))
            modules = dict(re.findall(r'^\t(?:mod|dep)\t(\S+)\t(\S+)', report, re.M))
            if (not report.splitlines()[0].endswith(': ' + PINS['compiler'])
                    or modules != PINS['modules'][name] or f'\tpath\tfilippo.io/age/cmd/{name}\n' not in report):
                raise ValueError(f'Unexpected Go modules in {name}')
        check(out)
        out.rename(destination)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('action', choices=('build', 'verify', 'install'))
    parser.add_argument('directory', type=Path)
    parser.add_argument('--fetch', action='store_true', help='Allow initial Go module download')
    parser.add_argument('--root', type=Path)
    args = parser.parse_args()
    directory = args.directory.absolute()
    if args.action == 'build':
        build(directory, args.fetch)
    record = check(directory)
    if args.action == 'install':
        if not args.root or args.root.resolve() == Path('/'):
            parser.error('Supply a private media root')
        target = args.root.resolve() / 'usr/bin'
        if target.resolve(strict=True) != target:
            raise ValueError('Indirect recovery destination')
        for name in TOOLS:
            with (target / name).open('xb') as dst:
                dst.write((directory / name).read_bytes())
                os.fchmod(dst.fileno(), 0o755)
        check(target)
    print(json.dumps(record, sort_keys=True))


if __name__ == '__main__':
    main()
