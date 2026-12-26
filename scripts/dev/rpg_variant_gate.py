"""One-operation Cargo compiler gate for the missing CL/dev RPG build variant.

This forwards an exact Cargo-selected invocation unchanged. It does not create
fingerprints, replace dependencies or approve any complete runtime build.
"""
import json
import os
from pathlib import Path
import subprocess
import sys

EXTRA = '-70833ab1b459092d'
METADATA = '9c5600e0c4e8420c'


def option(args, name):
    values = []
    for index, value in enumerate(args):
        if value == name and index + 1 < len(args):
            values.append(args[index + 1])
        elif value.startswith(name + '='):
            values.append(value[len(name) + 1:])
    return values[0] if len(values) == 1 else None


def codegen(args):
    values = {}
    for index, value in enumerate(args):
        item = args[index + 1] if value == '-C' and index + 1 < len(args) else value[2:] if value.startswith('-C') else ''
        if item:
            key, _, setting = item.partition('=')
            if key in values:
                return {}
            values[key] = setting
    return values


def decision(args, source, deps):
    if args == ['-vV']:
        return 'probe'
    if any(a == '--print' or a.startswith('--print=') for a in args):
        if not any(a == '--emit' or a.startswith('--emit=') or a in {'-o', '--out-dir'} or a.startswith('--out-dir=') for a in args):
            return 'probe'
        return 'deny'
    flags = codegen(args)
    output = option(args, '--out-dir')
    if (option(args, '--crate-name') == 'l400_rpg_frontend'
            and option(args, '--crate-type') == 'lib'
            and option(args, '--edition') == '2024'
            and option(args, '--emit') == 'dep-info,metadata,link'
            and args.count(str(source)) == 1
            and output is not None and Path(output).resolve() == Path(deps).resolve()
            and flags == {'embed-bitcode': 'no', 'debuginfo': '2', 'metadata': METADATA, 'extra-filename': EXTRA}
            and '--test' not in args and '-o' not in args and option(args, '--target') is None):
        return 'rpg'
    return 'deny'


def invoke(compiler, args, source, deps, record):
    selected = decision(args, source, deps)
    item = {'decision': selected, 'crate': option(args, '--crate-name'),
            'extra_filename': codegen(args).get('extra-filename')}
    if selected == 'deny':
        record(item | {'exit': 86})
        print('RPG_RESTORE_STOP: compiler target outside exact RPG dev variant', file=sys.stderr)
        return 86
    # The real compiler receives Cargo's original argv, without rewriting flags.
    status = subprocess.run([compiler, *args]).returncode
    record(item | {'exit': status})
    return status


def main():
    root = Path(__file__).resolve().parents[2]
    source = root / 'rpg_frontend/src/lib.rs'
    deps = Path(os.environ['CARGO_TARGET_DIR']) / 'debug/deps'
    audit = Path(os.environ['L400_RPG_RESTORE_AUDIT'])

    def record(item):
        fd = os.open(audit, os.O_WRONLY | os.O_CREAT | os.O_APPEND, 0o600)
        with os.fdopen(fd, 'w') as stream:
            stream.write(json.dumps(item) + '\n')

    return invoke(sys.argv[1], sys.argv[2:], source, deps, record)


if __name__ == '__main__':
    raise SystemExit(main())
