#!/usr/bin/env python3
"""Compare interactive command definitions against a fresh authenticated runtime."""
import argparse
from collections import Counter
from contextlib import closing
import hashlib
import json
import os
from pathlib import Path
import re
import sys

from command_schema import command_schema, stale_command_schema
from local_runtime_fixture import PrivateRuntime
from test_runtime_database import Session

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / 'scripts/runtime'))
import l400_upgrade_catalog as catalog


def documented():
    matrix = (ROOT / 'wiki/COMMAND_MATRIX.md').read_text()
    rows = re.findall(r'^\| `([A-Z][A-Z0-9_]+)` \| (L[0-5]) \| (?:-|Job) \| ([A-Z0-9_ -]+) \| ([A-Z0-9_ -]+) \|$', matrix, re.M)
    if len({row[0] for row in rows}) != len(rows) or not rows:
        raise ValueError('Missing or duplicate command definitions')
    return {name: (level, required.strip('-').split(), optional.strip('-').split())
            for name, level, required, optional in rows}


def records(table):
    if len(set(table['columns'])) != len(table['columns']):
        raise ValueError('Repeated response columns')
    return [dict(zip(table['columns'], row, strict=True)) for row in table['rows']]


def run(bins, report):
    expected = documented()
    schema = command_schema()
    with PrivateRuntime(bins, require_command_catalog=True) as rt:
        qsys = rt.root / 'QSYS'
        definitions = {path.name: catalog.read_entry(path) for path in qsys.iterdir()
                       if os.getxattr(path, 'user.l400.objtype') == b'*CMD'}
        catalog.validate(definitions, catalog.CURRENT)
        entries = records(rt.call('WRKCMD')['tables'][0])
        if (len(entries) != len(expected) or set(definitions) != set(expected)
                or {e['CMD'] for e in entries} != set(expected)
                or len({e['ID'] for e in entries}) != len(entries)):
            raise ValueError('Command inventory differs from the compiled matrix')
        # A real mutation must have no effect while its definition is stale.
        with stale_command_schema(qsys / 'CRTLIB', b'0'):
            denied = rt.call('CRTLIB', 'LIB(DONTMAKE)', success=False)
            if denied['code'] != 'CPF2204' or (rt.root / 'DONTMAKE').exists():
                raise ValueError('Stale command modified the catalog')
        pinned = definitions['CRTLIB']['user.l400.id'].decode('ascii')
        for action, field in [('RNMOBJ', 'NEWNAME(BADNAME)'), ('DLTOBJ', 'CONFIRM(*YES)'),
                              ('CHGOBJD', "TEXT('Edit')")]:
            denied = rt.call(action, 'OBJ(QSYS/CRTLIB)', 'OBJTYPE(*CMD)', f'OBJID({pinned})',
                             field, success=False)
            if 'catalog upgrade' not in denied['message']:
                raise ValueError(f'{action} did not protect the compiled definition: {denied["message"]}')
        report['fingerprint'] = catalog.CURRENT[2]
        report['levels'] = dict(Counter(row['LEVEL'] for row in entries))
        for level, count in report['levels'].items():
            filtered = records(rt.call('WRKCMD', f'STATUS({level})')['tables'][0])
            if len(filtered) != count or any(e['LEVEL'] != level for e in filtered):
                raise ValueError('Inconsistent level filter')
        # The individual jobs are bounded. Do not grow history past its live limit.
        for i in range(0, len(entries), 20):
            with closing(Session(rt.endpoint)) as job:
                for entry in entries[i:i + 20]:
                    name = entry['CMD']
                    valid = job.call('DSPCMD', f'CMD(QSYS/{name})', structured=True)
                    header, params, examples = map(records, valid['tables'])
                    level, required, optional = expected[name]
                    if (header != [entry] or entry['LEVEL'] != level or entry['SCHEMA'].encode() != schema
                            or entry['ID'].encode() != definitions[name]['user.l400.id']
                            or not entry['AUTHORITY'] or not entry['TEXT']):
                        raise ValueError(f'Inconsistent {name} definition')
                    if ([p['PARAMETER'] for p in params if p['REQUIRED'] == 'true'] != required
                            or [p['PARAMETER'] for p in params if p['REQUIRED'] == 'false'] != optional
                            or len(set(required + optional)) != len(params)
                            or any(not p['TYPE'] or p['DEFAULT'] is None for p in params)
                            or not examples or any(e['COMMAND'].split()[0] != name for e in examples)):
                        raise ValueError(f'Inconsistent {name} fields or examples')
                    # Tamper with a private fixture. A rejected definition must never
                    # expose its fields or appear as a partial business success.
                    with stale_command_schema(qsys / name, b'0'):
                        denied = job.call('DSPCMD', f'CMD({name})', structured=True, succeeds=False)
                        if denied.get('tables'):
                            raise ValueError(f'Stale {name} leaked a partial definition')
                        rejected = job.call(name.lower(), 'INVALID(*TEST)', structured=True, succeeds=False)
                        if (rejected.get('tables') or rejected['code'] != 'CPF2204'
                                or not rejected['message'].startswith('QSYS/' + name + ':')):
                            raise ValueError(f'Stale {name} reached command dispatch')
                    report['checks'].append(dict(name=name, level=level, required=required, optional=optional,
                                                 examples=len(examples), stale=denied['code'], dispatch=rejected['code']))
        if rt.call('WRKCMD')['tables'][0]['rows'] != [list(entry.values()) for entry in entries]:
            raise ValueError('The read-only inventory changed after restoration')
        catalog.validate({name: catalog.read_entry(qsys / name) for name in definitions}, catalog.CURRENT)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--bin-dir', type=Path, required=True)
    parser.add_argument('--evidence', type=Path, required=True)
    args = parser.parse_args()
    os.umask(0o077)
    bins = args.bin_dir.resolve()
    report = dict(result='FAIL', scope='Command definitions, help and stale-schema dispatch refusals',
                  binaries={name: hashlib.sha256((bins / name).read_bytes()).hexdigest()
                            for name in ('l400-runtime', 'l400-bootstrap')}, checks=[])
    with args.evidence.open('x') as stream:
        try:
            run(bins, report)
            report['result'] = 'PASS'
            print('PASS command contracts', len(report['checks']), report['levels'])
        finally:
            json.dump(report, stream, indent=2)
            stream.write('\n')


if __name__ == '__main__':
    main()
