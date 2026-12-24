"""Temporal fields across DDS, SQL, keyed records, copy and integrity."""
from runtime_dds_probe import line


def exercise(session, directory, compile, admin, check):
    source = (line('R', 'DATES') + line(name='DAY', datatype='L', keyword='DATFMT(*ISO) ALWNULL') +
              line(name='CLOCK', datatype='T', keyword='TIMFMT(*ISO) ALWNULL') +
              line(name='STAMP', datatype='Z', keyword='ALWNULL') + line('K', 'DAY') + line('K', 'STAMP'))
    path = directory / 'temporal.dds'
    path.write_text(source)
    compile('QGPL/TEMPORAL', source_path=path)
    expected = ['2024-02-29', '23:59:59', '2024-02-29 23:59:59.000001']
    values = dict(zip(['DAY','CLOCK','STAMP'], expected))
    session.write('QGPL/TEMPORAL', values)
    session.sql("INSERT INTO qgpl.temporal(day,clock,stamp) VALUES ('2025-01-01','00:00:00','2025-01-01 00:00:00'),(NULL,NULL,NULL)")
    def rows(file='QGPL/TEMPORAL'):
        return session.call('DSPPFM', f'FILE({file})', structured=True)['tables'][0]['rows']
    check('DDS temporal data shares SQL and native values including NULL', rows(),
          [['1',*expected],['2','2025-01-01','00:00:00','2025-01-01 00:00:00.000000'],['3',None,None,None]])
    check('SQL reads the same typed temporal fields written through native I/O',
          session.call('STRSQL','SELECT day,clock,stamp FROM qgpl.temporal WHERE rrn=1',structured=True)['tables'][0]['rows'], [expected])
    fields=session.call('DSPFFD','FILE(QGPL/TEMPORAL)',structured=True)['tables'][0]['rows']
    check('temporal field metadata declares logical lengths and precision', [r[3:6] for r in fields],
          [['DATE','10','0'], ['TIME','8','0'], ['TIMESTAMP','26','6']])
    session.call('CHKOBJINT','OBJ(QGPL/TEMPORAL)')
    session.sql("SET DateStyle='German, DMY'; SET TimeZone='Pacific/Auckland'")
    check('native temporal output is independent of SQL date style and time zone', rows()[0][1:], expected)
    session.call('L400RCD','OP(OPEN)','ID(TEMP)','FILE(QGPL/TEMPORAL)')
    session.call('L400RCD','OP(SETLL)','ID(TEMP)', 'KEYS(\'["2024-02-29"]\')')
    result=session.call('L400RCD','OP(READ)','ID(TEMP)',structured=True)
    check('temporal keyed lower bounds compare typed values', result['tables'][1]['rows'][0][1:], expected)
    session.call('L400RCD','OP(CHAIN)','ID(TEMP)', 'KEYS(\'["2025-01-01","2025-01-01 00:00:00"]\')')
    result=session.call('L400RCD','OP(READP)','ID(TEMP)',structured=True)
    check('temporal reverse cursor preserves microsecond precision', result['tables'][1]['rows'][0][1:], expected)
    rejected = session.call('L400RCD','OP(CHAIN)','ID(TEMP)', 'KEYS(\'["29/02/2024"]\')', succeeds=False)
    check('invalid temporal key is rejected before cursor dispatch', 'NotSent' in rejected['message'])
    session.call('L400RCD','OP(CLOSE)','ID(TEMP)')
    session.sql("SET DateStyle='ISO, YMD'; SET TimeZone='UTC'")
    invalid = [
        {'DAY':'2023-02-29'}, {'DAY':'2024-02-30'}, {'DAY':'0000-01-01'}, {'DAY':'infinity'},
        {'DAY':'01/02/2024'}, {'DAY':'today'}, {'DAY':'2024-1-1'},
        {'CLOCK':'24:00:00'}, {'CLOCK':'23:59:60'}, {'CLOCK':'12:34:56.1'}, {'CLOCK':'12:34:56+03'},
        {'STAMP':'2024-01-01 12:34:56.1234567'}, {'STAMP':'2024-01-01 12:34:56+03'},
        {'STAMP':'infinity'}, {'STAMP':'2023-02-29 00:00:00'}, {'STAMP':'é'*26},
    ]
    for value in invalid:
        session.write('QGPL/TEMPORAL', {**values, **value}, succeeds=False)
    check('native temporal validation rejects invalid calendars, ambiguous text and discarded precision', len(rows()), 3)
    for statement in [
        "UPDATE qgpl.temporal SET day='infinity'", "UPDATE qgpl.temporal SET day='0001-01-01 BC'",
        "UPDATE qgpl.temporal SET day='10000-01-01'", "UPDATE qgpl.temporal SET clock='24:00:00'",
        "UPDATE qgpl.temporal SET stamp='-infinity'", "UPDATE qgpl.temporal SET stamp='10000-01-01 00:00:00'",
    ]:
        session.sql(statement, succeeds=False)
    check('SQL writes obey the same persisted temporal range constraints', rows()[0][1:], expected)
    session.call('STRCMTCTL')
    session.write('QGPL/TEMPORAL', {'STAMP':'2024-02-29 23:59:59.999999'}, 'RRN(1)')
    check('temporal update keeps exact microseconds within the job transaction', rows()[0][3], '2024-02-29 23:59:59.999999')
    session.call('ROLLBACK')
    check('temporal rollback restores the original timestamp', rows()[0][3], expected[2])
    session.call('CPYOBJ','OBJ(QGPL/TEMPORAL)','TOOBJ(QGPL/TEMPCOPY)')
    session.call('CHKOBJINT','OBJ(QGPL/TEMPCOPY)')
    session.sql("UPDATE qgpl.tempcopy SET day='infinity'", succeeds=False)
    check('copy preserves temporal fields, values and constraints', rows('QGPL/TEMPCOPY'), rows())
    session.call('CRTLF','FILE(QGPL/TEMPLF)','SRCFILE(QGPL/TEMPORAL)','KEY(STAMP)')
    session.call('CHKOBJINT','OBJ(QGPL/TEMPLF)')
    check('logical access path retains temporal types and NULL', rows('QGPL/TEMPLF'), rows())
    session.call('CRTPF','FILE(QGPL/TEMPINLINE)','FIELDS(D:DATE,T:TIME,S:TIMESTAMP)')
    session.write('QGPL/TEMPINLINE', {'D':'0001-01-01','T':'00:00:00','S':'0001-01-01 00:00:00'})
    session.write('QGPL/TEMPINLINE', {'D':'9999-12-31','T':'23:59:59','S':'9999-12-31 23:59:59.999999'})
    session.call('CHKOBJINT','OBJ(QGPL/TEMPINLINE)')
    check('inline temporal types accept documented lower and upper boundaries', rows('QGPL/TEMPINLINE'),
          [['1','0001-01-01','00:00:00','0001-01-01 00:00:00.000000'],['2','9999-12-31','23:59:59','9999-12-31 23:59:59.999999']])
    oid=admin("SELECT id FROM l400_catalog.objects WHERE name='TEMPINLINE'")
    constraint=admin(f"SELECT conname FROM pg_constraint WHERE conrelid='l400_data.pf_{oid}'::regclass AND contype='c' AND pg_get_constraintdef(oid) LIKE '%::date%' LIMIT 1")
    definition=admin(f"SELECT pg_get_constraintdef(oid) FROM pg_constraint WHERE conrelid='l400_data.pf_{oid}'::regclass AND conname='{constraint}'")
    admin(f'ALTER TABLE l400_data.pf_{oid} DROP CONSTRAINT "{constraint}"')
    try:
        failure=session.call('CHKOBJINT','OBJ(QGPL/TEMPINLINE)',succeeds=False)
        check('integrity detects removed temporal range constraints','Temporal range constraint' in failure['message'])
    finally:
        admin(f'ALTER TABLE l400_data.pf_{oid} ADD CONSTRAINT "{constraint}" {definition}')
    session.call('CHKOBJINT','OBJ(QGPL/TEMPINLINE)')
