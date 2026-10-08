"""Mixed-direction DDS paths, bounds, copies and index integrity."""
from runtime_dds_probe import line


def exercise(session, directory, compile, admin, check):
    path = directory / 'descending.dds'
    source = (line('R', 'MIXED') +
              line(name='GRP', length='4', datatype='A', keyword='ALWNULL') +
              line(name='SEQ', length='3', datatype='P', scale='0', keyword='ALWNULL') +
              line('K', 'GRP') + line('K', 'SEQ', keyword='DESCEND'))
    path.write_text(source)
    compile('QGPL/DESCDATA', source_path=path)
    session.sql("INSERT INTO qgpl.descdata(grp,seq) VALUES ('A',2),('A',1),('A',1),('B',1),('A',NULL),(NULL,2),('B',NULL)")

    def record(op, status='00', **params):
        fields = {'OP': op, 'ID': 'DESC', **params}
        response = session.call('L400RCD', *[f"{k}('{str(v).replace(chr(39), chr(39)*2)}')" for k, v in fields.items()], structured=True)
        assert response['tables'][0]['rows'][0][0] == status, response
        return response['tables'][1]['rows'][0] if len(response['tables']) > 1 else None

    def traversal(file, expected, sql_order):
        displayed = session.call('DSPPFM', f'FILE({file})', structured=True)['tables'][0]['rows']
        check(f'{file} display matches its mixed-direction access path', [r[0] for r in displayed], expected)
        sql = session.call('STRSQL', f'SELECT rrn FROM {file.replace("/", ".").lower()} ORDER BY {sql_order}', structured=True)['tables'][0]['rows']
        check(f'{file} SQL explicit ordering matches native records', [r[0] for r in sql], expected)
        record('OPEN', FILE=file)
        check(f'{file} forward cursor preserves per-field direction', [record('READ')[0] for _ in expected], expected)
        record('READ', status='10')
        record('SETLL', KEYS='*END')
        check(f'{file} reverse cursor inverts every key and RRN', [record('READP')[0] for _ in expected], list(reversed(expected)))
        record('READP', status='10')
        record('CLOSE')
        session.call('CHKOBJINT', f'OBJ({file})')

    expected = ['5', '1', '2', '3', '7', '4', '6']
    traversal('QGPL/DESCDATA', expected, 'grp ASC NULLS LAST,seq DESC NULLS FIRST,rrn')
    metadata = session.call('DSPFFD', 'FILE(QGPL/DESCDATA)', structured=True)['tables'][0]
    check('DSPFFD exposes mixed key directions', [r[-1] for r in metadata['rows']], ['ASC', 'DESC'])
    record('OPEN', FILE='QGPL/DESCDATA')
    record('SETLL', KEYS='["A","1"]')
    check('descending SETLL includes first duplicate', record('READ')[0], '2')
    record('SETLL', KEYS='["A","1"]')
    check('descending SETLL reverse excludes equal keys', record('READP')[0], '1')
    record('SETGT', KEYS='["A","1"]')
    check('descending SETGT skips all equal duplicates', record('READ')[0], '7')
    record('SETGT', KEYS='["A","1"]')
    check('descending READPE returns last equal duplicate', record('READPE', KEYS='["A","1"]')[0], '3')
    check('descending READPE continues duplicates', record('READPE', KEYS='["A","1"]')[0], '2')
    record('READPE', KEYS='["A","1"]', status='10')
    record('SETLL', KEYS='["A",null]')
    check('descending NULL lower bound includes null key', record('READ')[0], '5')
    record('SETGT', KEYS='["A",null]')
    check('descending NULL greater bound excludes null key', record('READ')[0], '1')
    record('SETGT', KEYS='["A"]')
    check('mixed-direction prefix bound skips the entire group', record('READ')[0], '7')
    record('CHAIN', RRN='1')
    check('RRN selection resumes in mixed-direction order', record('READ')[0], '2')
    record('CLOSE')

    path.write_text(line('R', 'INVERSE', keyword='PFILE(QGPL/DESCDATA)') + line('K', 'GRP', keyword='DESCEND') + line('K', 'SEQ'))
    compile('QGPL/DESCLF', 'lf', path)
    inverse = ['6', '4', '7', '2', '3', '1', '5']
    traversal('QGPL/DESCLF', inverse, 'grp DESC NULLS FIRST,seq ASC NULLS LAST,rrn')
    for file, copied, order, sql in [('DESCDATA', 'DESCCOPY', expected, 'grp ASC NULLS LAST,seq DESC NULLS FIRST,rrn'),
                                    ('DESCLF', 'DESCLFCP', inverse, 'grp DESC NULLS FIRST,seq ASC NULLS LAST,rrn')]:
        session.call('CPYOBJ', f'OBJ(QGPL/{file})', f'TOOBJ(QGPL/{copied})')
        traversal(f'QGPL/{copied}', order, sql)

    path.write_text(line(keyword='UNIQUE') + source)
    compile('QGPL/DESCUNIQ', source_path=path)
    session.sql("INSERT INTO qgpl.descuniq(grp,seq) VALUES ('A',2),('A',1)")
    session.sql("INSERT INTO qgpl.descuniq(grp,seq) VALUES ('A',1)", succeeds=False)
    session.call('CPYOBJ', 'OBJ(QGPL/DESCUNIQ)', 'TOOBJ(QGPL/DESCUNQCP)')
    for file in ['DESCUNIQ', 'DESCUNQCP']:
        session.call('CHKOBJINT', f'OBJ(QGPL/{file})')
        session.sql(f"INSERT INTO qgpl.{file.lower()}(grp,seq) VALUES ('A',1)", succeeds=False)
        check(f'{file} retains uniqueness independently of mixed sort order',
              [r[2] for r in session.call('DSPPFM', f'FILE(QGPL/{file})', structured=True)['tables'][0]['rows']], ['2', '1'])

    oid = admin("SELECT id FROM l400_catalog.objects WHERE name='DESCDATA'")
    admin(f'DROP INDEX l400_data.pf_key_{oid}; CREATE INDEX pf_key_{oid} ON l400_data.pf_{oid}(_member,grp,seq,_rrn)')
    result = session.call('CHKOBJINT', 'OBJ(QGPL/DESCDATA)', succeeds=False)
    check('integrity rejects a key index with the wrong direction', 'Key access path' in result['message'])
    admin(f'DROP INDEX l400_data.pf_key_{oid}; CREATE INDEX pf_key_{oid} ON l400_data.pf_{oid}(_member,grp,seq DESC NULLS FIRST,_rrn)')
    admin("UPDATE l400_catalog.objects SET descending_json='[]' WHERE name='DESCDATA'")
    result = session.call('CHKOBJINT', 'OBJ(QGPL/DESCDATA)', succeeds=False)
    check('integrity detects DDS direction metadata drift', 'DDS source differs' in result['message'])
    admin("UPDATE l400_catalog.objects SET descending_json='[\"SEQ\"]' WHERE name='DESCDATA'")
    session.call('CHKOBJINT', 'OBJ(QGPL/DESCDATA)')
