"""Check every installed prompt over SSH against the authenticated command catalog."""
import argparse
import hashlib
import json
from pathlib import Path
import re
import sys

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / 'scripts/test'))
from runtime_evidence import new_report, write_report
from test_container_profiles import fingerprint, isolated_project, require, ssh_options
from test_container_ssh import F1, F4, F10, F11, F12, MAIN, terminal

MATRIX = 'docs/COMMAND_MATRIX.md'
GEOMETRIES = [(80, 24), (132, 27)]


def inputs():
    paths = [Path(__file__).resolve(), ROOT / MATRIX]
    return {**fingerprint(), **{str(p.relative_to(ROOT)): hashlib.sha256(p.read_bytes()).hexdigest() for p in paths}}


def records(table):
    names = table['columns']
    require(len(names) == len(set(names)), 'Duplicate catalog column')
    return [dict(zip(names, row, strict=True)) for row in table['rows']]


def catalog(compose, user):
    """Read real field order and defaults without invoking the listed commands."""
    def batch(commands):
        output = compose('exec', '-T', '--user', user, 'linux400', '/opt/l400/bin/l400-session',
                         '--socket', '/run/l400/runtime.sock', '--structured', '--json',
                         stdin='\n'.join([*commands, 'SIGNOFF', '']))
        rows = [json.loads(line) for line in output.splitlines()]
        require(len(rows) == len(commands) + 2 and all(r['code'] == 'CPF0000' for r in rows),
                'Invalid session, catalog response or sign-off')
        return [r['tables'] for r in rows[1:-1]]

    matrix = (ROOT / MATRIX).read_text()
    schema, = re.findall(r'^## Schema ([0-9]+)$', matrix, re.MULTILINE)
    count, = re.findall(r'^([0-9]+) commands\.', matrix, re.MULTILINE)
    documented = re.findall(r'^\| `([A-Z][A-Z0-9_]*)` \| (L[0-5]) \|', matrix, re.MULTILINE)
    entries = records(batch(['WRKCMD'])[0][0])
    require(len(entries) == len(documented) == len(dict(documented)) == int(count)
            and sorted(documented) == sorted((e['CMD'], e['LEVEL']) for e in entries)
            and all(e['SCHEMA'] == schema for e in entries), 'Installed and documented commands differ')
    definitions = {}
    for start in range(0, len(entries), 20):
        chunk = entries[start:start+20]
        tables = batch(['DSPCMD CMD(QSYS/' + e['CMD'] + ')' for e in chunk])
        for entry, (header, params, examples) in zip(chunk, tables, strict=True):
            name = entry['CMD']
            require(records(header) == [entry] and records(examples), f'Inconsistent definition for {name}')
            fields = records(params)
            require(len({f['PARAMETER'] for f in fields}) == len(fields) and all(
                f['REQUIRED'] in ('true', 'false') and f['TYPE'] and isinstance(f['DEFAULT'], str)
                for f in fields), f'Invalid fields for {name}')
            definitions[name] = fields
    return schema, definitions


def frame(text, command, mode, labels, fields, more=False):
    """Check a complete frame including the paging marker and all visible defaults."""
    lines = text.splitlines()
    if (not lines or not lines[0].rstrip().endswith('(' + command + ')')
            or not all(s in text for s in ('Type choices, press Enter.', 'F12=Cancel', 'F10=' + mode,
                                           'F11=' + labels, 'More...' if more else 'Bottom'))):
        return False
    pairs = [line.split(' . . . . . :', 1) for line in lines if ' . . . . . :' in line]
    if len(pairs) != len(fields):
        return False
    return all(label.strip() and (labels == 'Keywords' or label.strip() == f['PARAMETER'])
               and value.strip() == f['DEFAULT'].strip() for (label, value), f in zip(pairs, fields, strict=True))


def help_frame(text, command, field):
    if not text.lstrip().startswith('Help') or 'F12=Return' not in text or command + ' - ' not in text:
        return False
    if field is None:
        return 'Example: ' + command in text
    row = field['PARAMETER'] + ' (' + field['TYPE'] + ')'
    if field['REQUIRED'] == 'true':
        row += ' - Required'
    compact = ''.join(text.split())
    expected = 'Values: ' + field['VALUES'] + ' Default: ' + field['DEFAULT'] + ' Example: ' + command
    return row in {line.strip() for line in text.splitlines()} and ''.join(expected.split()) in compact


def inspect_form(screen, command, fields, height):
    def press(keys, operation, predicate):
        screen.send(keys)
        return screen.see(command + ' ' + operation, predicate, timeout=8)

    basic = [f for index, f in enumerate(fields)
             if index < 4 or f['REQUIRED'] == 'true' or f['PARAMETER'] == 'CONFIRM']
    press(command.encode('ascii') + F4, 'F4', lambda t: frame(t, command, 'Additional', 'Keywords', basic))
    press(F11, 'F11', lambda t: frame(t, command, 'Additional', 'Labels', basic))

    # The last row is reserved for the session footer at both geometries.
    size = height - 10
    pages = [fields[i:i+size] for i in range(0, len(fields), size)] or [[]]

    def expanded(text, page=0):
        return frame(text, command, 'Basic', 'Labels', pages[page], page < len(pages) - 1)

    press(F10, 'F10', expanded)
    for page in range(1, len(pages)):
        press(b'\x1b[6~', 'page down', lambda t: expanded(t, page))
    for page in reversed(range(len(pages) - 1)):
        press(b'\x1b[5~', 'page up', lambda t: expanded(t, page))
    for i, field in enumerate(fields or [None]):
        label = field['PARAMETER'] if field else 'command'
        press((b'\t' if i else b'') + F1, 'help ' + label, lambda t: help_frame(t, command, field))
        press(F12, 'close help', lambda t: expanded(t, i // size))
    press(F10, 'hide additional fields', lambda t: frame(t, command, 'Additional', 'Labels', basic))
    press(F11, 'restore labels', lambda t: frame(t, command, 'Additional', 'Keywords', basic))
    for line in ['===> ' + command, '===>']:
        press(F12, 'cancel', lambda t: MAIN in t and line in {row.strip() for row in t.splitlines()})
    return dict(fields=len(fields), additional=len(fields) - len(basic), help=max(len(fields), 1),
                pages=len(pages))


def run(image, identity, commit, output):
    initial = inputs()
    user = 'testform'
    checks = {}
    with isolated_project(image, identity, commit, [user]) as (compose, work, port):
        schema, definitions = catalog(compose, user)
        args = [*ssh_options(compose, work, port), '-i', str(work / user), user + '@127.0.0.1']
        for geometry in GEOMETRIES:
            name = '%dx%d' % geometry
            checks[name] = {}
            with terminal(args, user, *geometry) as (screen, _):
                for i, (command, fields) in enumerate(definitions.items(), 1):
                    checks[name][command] = inspect_form(screen, command, fields, geometry[1])
                    if i % 20 == 0 or i == len(definitions):
                        print(name, i, 'forms checked', flush=True)
                screen.send(b'SIGNOFF\r')
                require(screen.proc.wait(timeout=15) == 0, 'Sign-off failed')
        require((schema, definitions) == catalog(compose, user), 'Command metadata changed')
    require(inputs() == initial, 'Test inputs changed')
    write_report(output, dict(schema='linux400-ssh-prompts-1', result='passed', image=image, image_id=identity,
                              source_commit=commit, tests_sha256=initial, command_schema=schema, checks=checks))


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    parser.add_argument('--image', required=True)
    parser.add_argument('--image-id', required=True)
    parser.add_argument('--source-commit', required=True)
    parser.add_argument('--evidence', type=new_report, required=True)
    opts = parser.parse_args()
    run(opts.image, opts.image_id, opts.source_commit, opts.evidence)
