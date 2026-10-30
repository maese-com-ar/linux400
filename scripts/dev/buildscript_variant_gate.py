"""Scoped next-stage Cargo gate; never allows the core library or runtime.

Only the unchanged default-feature CL/dev build script invocation is forwarded.
Optional native fixtures and different dependency variants remain excluded.
"""
from pathlib import Path
import sys

from rpg_variant_gate import codegen, decision as rpg_decision, option
import rpg_variant_gate


def values(args, name):
    return [args[i + 1] for i, a in enumerate(args[:-1]) if a == name] + [
        a[len(name) + 1:] for a in args if a.startswith(name + '=')]


def decision(args, root, target):
    root, target = Path(root), Path(target)
    if rpg_decision(args, root / 'rpg_frontend/src/lib.rs', target / 'debug/deps') == 'probe':
        return 'probe'
    deps = target / 'debug/deps'
    externs = values(args, '--extern')
    cfgs = values(args, '--cfg')
    if (option(args, '--crate-name') == 'build_script_build'
            and option(args, '--edition') == '2024'
            and option(args, '--crate-type') == 'bin'
            and option(args, '--emit') == 'dep-info,link'
            and args.count(str(root / 'libl400/build.rs')) == 1
            and option(args, '--out-dir') == str(target / 'debug/build/l400-6ea4951798b01bbb')
            and codegen(args) == {'embed-bitcode': 'no', 'metadata': '55e894d1622a32db',
                                  'extra-filename': '-6ea4951798b01bbb'}
            and cfgs == ['feature="default"']
            and sorted(externs) == sorted([
                'cc=' + str(deps / 'libcc-36ba111b830d8116.rlib'),
                'l400_rpg_frontend=' + str(deps / 'libl400_rpg_frontend-70833ab1b459092d.rlib')])
            and '--test' not in args and '-o' not in args
            and option(args, '--target') is None):
        return 'build-script'
    return 'deny'


def invoke(compiler, args, root, target, record):
    selected = decision(args, root, target)
    item = {'decision': selected, 'crate': option(args, '--crate-name'),
            'extra_filename': codegen(args).get('extra-filename')}
    if selected == 'deny':
        record(item | {'exit': 86})
        print('BUILD_SCRIPT_STOP: compiler target outside exact default build script', file=sys.stderr)
        return 86
    status = rpg_variant_gate.subprocess.run([compiler, *args]).returncode
    record(item | {'exit': status})
    return status
