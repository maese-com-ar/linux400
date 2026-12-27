#!/usr/bin/env python3
"""Check the DDS compiler's published grammar and rejection boundaries offline."""
import argparse
import os
from pathlib import Path
import subprocess
import tempfile

from runtime_dds_probe import line
from runtime_evidence import new_report, write_report


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--compiler', type=Path, default=Path('target/debug/l400-dds'))
    parser.add_argument('--evidence', type=new_report)
    args = parser.parse_args()
    compiler = args.compiler.resolve()
    record = line('R', 'REC')
    field = line(name='ID', length='10', datatype='A')
    key = line('K', 'ID')
    pf = record + field + key
    lf = line('R', 'REC', keyword='PFILE(QGPL/BASE)') + key
    # These fixtures describe accepted contracts and malformed source documents;
    # the CLI must work without a service when --check is selected.
    valid = {
        'physical': (pf, 'pf'),
        'date field': (record + line(name='DAY', datatype='L', keyword='DATFMT(*ISO)'), 'pf'),
        'time field': (record + line(name='CLOCK', datatype='T', keyword='TIMFMT(*ISO)'), 'pf'),
        'timestamp field': (record + line(name='STAMP', datatype='Z', keyword='ALWNULL'), 'pf'),
        'descending physical key': (record + field + line('K', 'ID', keyword='DESCEND'), 'pf'),
        'descending logical key continuation': (lf + line(keyword='DESCEND'), 'lf'),
        'logical': (lf, 'lf'),
        'CRLF and sequence numbers': ('00001' + pf[5:].replace('\n', '\r\n'), 'pf'),
        'comments and empty lines': ('\n     A* Description\n' + pf, 'pf'),
        'zoned decimal and zero scale': (record + line(name='VALUE', length='63', datatype='S', scale='0'), 'pf'),
        'implicit decimal': (record + line(name='VALUE', length='9', scale='9'), 'pf'),
        'implicit character': (record + line(name='VALUE', length='32766'), 'pf'),
        'composite keys with duplicates permitted': (record + field + line(name='NEXT', length='4', datatype='A') + key + line('K', 'NEXT'), 'pf'),
        'empty field description': (record + line(name='ID', length='10', datatype='A', keyword="TEXT('')"), 'pf'),
    }
    invalid = {
        'empty source': ('', 'pf'),
        'date length': (record + line(name='DAY', length='10', datatype='L'), 'pf'),
        'timestamp scale': (record + line(name='STAMP', datatype='Z', scale='6'), 'pf'),
        'temporal nonnumeric length': (record + line(name='DAY', length='L', datatype='L'), 'pf'),
        'non-ISO date format': (record + line(name='DAY', datatype='L', keyword='DATFMT(*USA)'), 'pf'),
        'duplicate temporal format': (record + line(name='DAY', datatype='L', keyword='DATFMT(*ISO) DATFMT(*ISO)'), 'pf'),
        'time format on date': (record + line(name='DAY', datatype='L', keyword='TIMFMT(*ISO)'), 'pf'),
        'date format on character': (record + line(name='DAY', length='10', datatype='A', keyword='DATFMT(*ISO)'), 'pf'),
        'duplicate DESCEND': (pf + line(keyword='DESCEND DESCEND'), 'pf'),
        'DESCEND with parameters': (pf + line(keyword='DESCEND(YES)'), 'pf'),
        'DESCEND on field': (record + line(name='ID', length='10', datatype='A', keyword='DESCEND') + key, 'pf'),
        'DESCEND on file': (line(keyword='DESCEND') + pf, 'pf'),
        'wrong specification column': (pf.replace('     A', '     B', 1), 'pf'),
        'non-ASCII positional entry': (pf.replace('REC', 'RÉC'), 'pf'),
        'tab character': (pf + '\t', 'pf'),
        'embedded NUL': (pf + '\0', 'pf'),
        'blank line bound': (pf + ' ' * 1025, 'pf'),
        'line bound': ('     A*' + 'x' * 1024, 'pf'),
        'source bound': (' ' * 65537, 'pf'),
        'conditioning position': (pf[:6] + '1' + pf[7:], 'pf'),
        'reference position': (pf[:28] + 'R' + pf[29:], 'pf'),
        'record length declaration': (line('R', 'REC', length='10') + field, 'pf'),
        'multiple record formats': (pf + record, 'pf'),
        'field before record': (field + record, 'pf'),
        'field after key': (pf + field, 'pf'),
        'invalid field name': (record + line(name='1BAD', length='4', datatype='A'), 'pf'),
        'invalid character length': (record + line(name='ID', length='0', datatype='A'), 'pf'),
        'invalid numeric length': (record + line(name='ID', length='64', datatype='P', scale='0'), 'pf'),
        'scale exceeds precision': (record + line(name='ID', length='2', datatype='P', scale='3'), 'pf'),
        'missing decimal scale': (record + line(name='ID', length='4', datatype='P'), 'pf'),
        'bad length literal': (record + line(name='ID', length='ABC', datatype='A'), 'pf'),
        'duplicate fields': (record + field + field, 'pf'),
        'duplicate keys': (pf + key, 'pf'),
        'undefined key': (record + field + line('K', 'ABSENT'), 'pf'),
        'key before record': (key + record + field, 'pf'),
        'key with type': (record + field + line('K', 'ID', datatype='A'), 'pf'),
        'record without fields': (record, 'pf'),
        'UNIQUE without key': (line(keyword='UNIQUE') + record + field, 'pf'),
        'duplicate UNIQUE': (line(keyword='UNIQUE UNIQUE') + pf, 'pf'),
        'duplicate ALWNULL': (record + line(name='ID', length='4', datatype='A', keyword='ALWNULL ALWNULL'), 'pf'),
        'unquoted text': (line('R', 'REC', keyword='TEXT(unquoted)') + field, 'pf'),
        'multiple text literals': (line('R', 'REC', keyword="TEXT('one' 'two')") + field, 'pf'),
        'unclosed text': (line('R', 'REC', keyword="TEXT('one)") + field, 'pf'),
        'duplicate text': (line('R', 'REC', keyword="TEXT('one') TEXT('two')") + field, 'pf'),
        'oversized text': (line('R', 'REC', keyword="TEXT('" + 'x' * 257 + "')") + field, 'pf'),
        'typed continuation': (pf + line(length='4', keyword='TEXT(ignored)'), 'pf'),
        'unsupported select': (pf + line('S', 'ID', keyword="COMP(EQ 'A')"), 'pf'),
        'logical projection': (line('R', 'REC', keyword='PFILE(BASE)') + field + key, 'lf'),
        'logical without keys': (line('R', 'REC', keyword='PFILE(BASE)'), 'lf'),
        'logical UNIQUE': (line(keyword='UNIQUE') + lf, 'lf'),
        'multiple PFILE components': (line('R', 'REC', keyword='PFILE(A/B/C)') + key, 'lf'),
        'wrong output kind': (pf, 'lf'),
        'field count bound': (record + ''.join(line(name=f'F{i}', length='1', datatype='A') for i in range(257)), 'pf'),
    }
    checks = []
    failures = []
    with tempfile.TemporaryDirectory(prefix='l400-dds-check-') as temporary:
        source = Path(temporary) / 'source.dds'
        env = {key: value for key, value in os.environ.items() if key != 'L400_RUNTIME_SOCKET'}
        for accepted, cases in ((True, valid), (False, invalid)):
            for label, (content, kind) in cases.items():
                source.write_text(content, encoding='utf-8', newline='')
                result = subprocess.run([str(compiler), '--input', str(source), '--file', 'QGPL/CHECK', '--kind', kind, '--check'], env=env, capture_output=True, text=True, timeout=10)
                if (result.returncode == 0) != accepted:
                    failures.append((label, result.stdout, result.stderr))
                    continue
                if not accepted:
                    if 'l400-dds:' not in result.stderr:
                        raise AssertionError((label, result.stderr))
                    if label != 'wrong output kind' and (
                            'DDS line ' not in result.stderr or 'column ' not in result.stderr):
                        raise AssertionError((label, result.stderr))
                checks.append(label)
    if failures:
        raise AssertionError(failures)
    evidence = {'scope': 'DDS offline syntax checks; no runtime or binding qualification', 'result': 'passed', 'checks': checks}
    if args.evidence:
        write_report(args.evidence, evidence)
    print(f'PASS {len(checks)} DDS compiler checks')


if __name__ == '__main__':
    main()
