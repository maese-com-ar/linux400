"""A02. Use real installed identities and preserve the first matching type."""
from contextlib import closing

from order_report_probe import records, rows


def exercise_catalog(terminal, check):
    with closing(terminal()) as admin, closing(terminal('operone')) as first, \
            closing(terminal('opertwo')) as second:
        for library in ['TOPCAT', 'MIDCAT', 'LOWCAT']:
            admin.call('CRTLIB', f'LIB({library})')
            admin.call('GRTOBJAUT', f'OBJ(QSYS/{library})', 'OBJTYPE(*LIB)', 'USER(*PUBLIC)', 'AUT(*USE)')
        queue = 'DTAQ(TOPCAT/TOTAL)'
        admin.call('CRTDTAQ', queue)
        for library, initial in [('MIDCAT', '4001'), ('LOWCAT', '4002')]:
            admin.call('CRTDTAARA', f'DTAARA({library}/TOTAL)', 'TYPE(*CHAR)', 'LEN(4)', f'VALUE({initial})')
        grant = ['OBJ(MIDCAT/TOTAL)', 'OBJTYPE(*DTAARA)']
        admin.call('GRTOBJAUT', *grant, 'USER(*PUBLIC)', 'AUT(*EXCLUDE)')
        admin.call('GRTOBJAUT', 'OBJ(LOWCAT/TOTAL)', 'OBJTYPE(*DTAARA)', 'USER(*PUBLIC)', 'AUT(*USE)')
        for session in (first, second, admin):
            session.call('CHGCURLIB', 'CURLIB(TOPCAT)')
            session.call('CHGLIBL', 'LIBL(QTEMP MIDCAT LOWCAT QGPL QSYS)')

        def read(job, spec='TOTAL', allowed=True):
            return job.call('RTVDTAARA', f'DTAARA({spec})', succeeds=allowed)

        admin.call('SNDDTAQ', 'DTAQ(*LIBL/TOTAL)', 'MSG(A02)')
        admin.call('CHGOBJD', 'OBJ(*LIBL/TOTAL)', 'OBJTYPE(*DTAARA)', "TEXT('First area')")
        check('library-list mutation and reads skip other types but keep their separate identity',
              read(admin)['message'] == '4001' and 'A02' in admin.call('RCVDTAQ', queue, 'WAIT(0)')['message']
              and records(admin, 'DSPAUD', 'CMD(CHGOBJD)', 'LIMIT(1)')[0]['TARGET_OBJECTS'] == 'MIDCAT/TOTAL')
        for job in [first, second]:
            read(job, '*CURLIB/TOTAL', False)
            read(job, '*LIBL/TOTAL', False)
            if read(job, 'LOWCAT/TOTAL')['message'] != '4002':
                raise AssertionError('Explicit library unavailable')
        first.call('DSPOBJAUT', 'OBJ(TOTAL)', 'OBJTYPE(*DTAARA)', succeeds=False)
        admin.call('CHKOBJINT', 'OBJ(*LIBL/TOTAL)', 'OBJTYPE(*DTAARA)')
        admin.call('GRTOBJAUT', 'OBJ(*LIBL/TOTAL)', 'OBJTYPE(*DTAARA)', 'USER(OPERONE)', 'AUT(*USE)')
        read(second, allowed=False)
        second.call('CHGLIBL', 'LIBL(QTEMP LOWCAT MIDCAT QGPL QSYS)')
        check('list order and authority differ in two established sessions',
              read(first)['message'] == '4001' and read(second)['message'] == '4002')
        admin.call('RVKOBJAUT', 'OBJ(TOTAL)', 'OBJTYPE(*DTAARA)', 'USER(OPERONE)', 'AUT(*ALL)')
        result = read(first, allowed=False)
        errors = records(first, 'L400DSPSESSIONLOG', 'SESSION(*CURRENT)', 'CLASS(*ERROR)')
        second.call('L400DSPSESSIONLOG', 'SESSION(' + first.info['job_id'] + ')', succeeds=False)
        check('revocation stops lookup at the denied object and retains the caller-only failure code',
              errors[-1]['COMMAND'] == 'RTVDTAARA' and errors[-1]['CODE'] == result['code']
              and read(second)['message'] == '4002')

        exercise_lists(admin, first, second, check)
    exercise_database_lists(terminal, check)


def exercise_lists(admin, first, second, check):
    autl = 'AUTL(ORDTEAM)'
    area = ['OBJ(MIDCAT/TOTAL)', 'OBJTYPE(*DTAARA)']
    queue = ['OBJ(TOPCAT/TOTAL)', 'OBJTYPE(*DTAQ)']
    admin.call('GRTOBJAUT', *queue, 'USER(*PUBLIC)', 'AUT(*EXCLUDE)')
    first.call('CRTAUTL', autl, succeeds=False)
    admin.call('CRTAUTL', autl)
    admin.call('ADDAUTLE', autl, 'USER(OPERONE)', 'AUT(*USE)', 'REV(1)')
    admin.call('ADDAUTLE', autl, 'USER(OPERTWO)', 'AUT(*CHANGE)', 'REV(1)', succeeds=False)
    first.call('ADDAUTLE', autl, 'USER(OPERONE)', 'AUT(*CHANGE)', succeeds=False)
    first.call('DSPAUTL', autl, succeeds=False)
    admin.call('GRTOBJAUT', *area, 'USER(OPERTWO)', autl, succeeds=False)
    admin.call('GRTOBJAUT', *area, autl)
    admin.call('GRTOBJAUT', *queue, autl)
    admin.call('DLTAUTL', autl, 'REV(4)', 'CONFIRM(*YES)', succeeds=False)
    first.call('SNDDTAQ', 'DTAQ(TOPCAT/TOTAL)', 'MSG(denied)', succeeds=False)
    second.call('RTVDTAARA', 'DTAARA(MIDCAT/TOTAL)', succeeds=False)
    admin.call('CHKOBJINT', 'OBJ(QSYS/ORDTEAM)', 'OBJTYPE(*AUTL)')
    targets = records(admin, 'DSPAUTL', autl)
    check('one managed authorization list protects two typed objects with an exact UID and revision',
          targets[0]['REVISION'] == '4' and targets[1]['ID'] == str(first.info['uid'])
          and {row['TYPE'] for row in targets[2:]} == {'*DTAQ', '*DTAARA'}
          and first.call('RTVDTAARA', 'DTAARA(MIDCAT/TOTAL)')['message'] == '4001'
          and any(row['TYPE'] == 'AUTLE' and row['PROFILE'] == 'OPERONE'
                  for row in records(admin, 'DSPOBJAUT', *area)))

    admin.call('GRTOBJAUT', *area, 'USER(OPERONE)', 'AUT(*EXCLUDE)')
    admin.call('CHGAUTLE', autl, 'USER(OPERONE)', 'AUT(*CHANGE)', 'REV(4)')
    first.call('RTVDTAARA', 'DTAARA(MIDCAT/TOTAL)', succeeds=False)
    first.call('SNDDTAQ', 'DTAQ(TOPCAT/TOTAL)', 'MSG(allowed)')
    admin.call('RVKOBJAUT', *area, 'USER(OPERONE)', 'AUT(*ALL)')
    admin.call('CHKOBJAUT', *area, 'USER(OPERONE)', 'AUT(*CHANGE)')
    admin.call('CHKOBJINT', *area)
    check('private exclusion shadows a list, removal exposes the updated list authority',
          'allowed' in admin.call('RCVDTAQ', 'DTAQ(TOPCAT/TOTAL)', 'WAIT(0)')['message']
          and first.call('RTVDTAARA', 'DTAARA(MIDCAT/TOTAL)')['message'] == '4001')

    admin.call('RMVAUTLE', autl, 'USER(OPERONE)', 'REV(5)')
    first.call('RTVDTAARA', 'DTAARA(MIDCAT/TOTAL)', succeeds=False)
    first.call('SNDDTAQ', 'DTAQ(TOPCAT/TOTAL)', 'MSG(denied)', succeeds=False)
    admin.call('RVKOBJAUT', *area, autl)
    admin.call('RVKOBJAUT', *queue, autl)
    admin.call('DLTAUTL', autl, 'REV(8)', 'CONFIRM(*YES)')
    admin.call('DSPAUTL', autl, succeeds=False)
    check('list removal revokes both objects in existing jobs and detaches without residual user grants',
          all(row['TYPE'] in {'OWNER', 'PUBLIC'} for target in [queue, area]
              for row in records(admin, 'DSPOBJAUT', *target)))


def exercise_active_area(admin, writer, sql, check):
    area = 'DTAARA(MIDCAT/TOTALDEC)'
    if writer.info['uid'] == admin.info['uid'] or writer.info['job_id'] == admin.info['job_id']:
        raise ValueError('Expected a separate authenticated writer')
    target = ['OBJ(MIDCAT/TOTALDEC)', 'OBJTYPE(*DTAARA)', f"USER({writer.info['profile']})"]
    admin.call('CRTDTAARA', area, 'TYPE(*DEC)', 'LEN(18 2)', 'VALUE(9007199254740992.03)')
    admin.call('GRTOBJAUT', *target, 'AUT(*CHANGE)')
    writer.call('STRCMTCTL')
    writer.call('STRSQL', 'UPDATE midcat.dataa SET v=41 WHERE k=1')
    blocked = writer.call('CHGDTAARA', area, 'VALUE(9007199254740992.05)', succeeds=False)
    check('an open SQL unit cannot publish even an authorized area change',
          'idle SQL job' in blocked['message']
          and admin.call('RTVDTAARA', area)['message'] == '9007199254740992.03')
    admin.call('CHGDTAARA', area, 'VALUE(9007199254740992.04)')
    check('active SQL observes the committed decimal area without publishing its own write',
          writer.call('DSPDTAARA', area)['message'] == '9007199254740992.04'
          and writer.call('RTVDTAARA', area)['message'] == '9007199254740992.04'
          and rows(writer, sql) == [['1', '41']] and rows(admin, sql) == [['1', '40']])
    admin.call('RVKOBJAUT', *target, 'AUT(*ALL)')
    for command in ('DSPDTAARA', 'RTVDTAARA'):
        writer.call(command, area, succeeds=False)
    pending = rows(writer, sql)
    writer.call('ROLLBACK')
    check('area revocation takes effect within SQL and rollback preserves the independent change',
          pending == [['1', '41']] and rows(writer, sql) == [['1', '40']]
          and admin.call('RTVDTAARA', area)['message'] == '9007199254740992.04')


def exercise_database_lists(terminal, check):
    # SQL roles see libraries at login. Use fresh jobs after creating MIDCAT.
    listing = ['AUTL(DBTEAM)', 'DOMAIN(*DATABASE)']
    target = ['OBJ(MIDCAT/DATAA)', 'OBJTYPE(*FILE)']
    file = 'FILE(MIDCAT/DATAA)'
    sql = 'SELECT k,v FROM midcat.dataa ORDER BY k'
    with closing(terminal()) as admin:
        admin.call('CRTPF', file, 'FIELDS(K:INT,V:INT)', 'KEY(K)', 'UNIQUE(*YES)')
        admin.call('STRSQL', 'INSERT INTO midcat.dataa(k,v) VALUES (1,40)')
        admin.call('STRCMTCTL')
        admin.call('STRSQL', 'UPDATE midcat.dataa SET v=42 WHERE k=1')
        for command, args in [('GRTOBJAUT', [*target, 'USER(*PUBLIC)', 'AUT(*USE)']),
                              ('CRTAUTL', listing), ('CRTDTAQ', ['DTAQ(MIDCAT/NOTNOW)'])]:
            result = admin.call(command, *args, succeeds=False)
            assert 'idle SQL job' in result['message'], result
        assert rows(admin, sql) == [['1', '42']]
        admin.call('ROLLBACK')
        admin.call('GRTOBJAUT', *target, 'USER(*PUBLIC)', 'AUT(*EXCLUDE)')
        admin.call('CRTAUTL', *listing)
        check('catalog requests wait for rollback and preserve the same SQL job',
              rows(admin, sql) == [['1', '40']] and records(admin, 'DSPAUTL', *listing)[0]['REVISION'] == '1')
        admin.call('DSPAUTL', listing[0], succeeds=False)
        admin.call('ADDAUTLE', *listing, 'USER(OPERONE)', 'AUT(*ALL)', succeeds=False)
        admin.call('ADDAUTLE', *listing, 'USER(OPERONE)', 'AUT(*CHANGE)', 'REV(1)')
        admin.call('ADDAUTLE', *listing, 'USER(OPERTWO)', 'AUT(*USE)', 'REV(1)', succeeds=False)
        with closing(terminal('operone')) as writer, closing(terminal('opertwo')) as denied:
            writer.call('CRTAUTL', 'AUTL(OTHER)', listing[1], succeeds=False)
            writer.call('DSPAUTL', *listing, succeeds=False)
            writer.call('STRSQL', sql, succeeds=False)
            admin.call('GRTOBJAUT', *target, *listing, 'REV(2)')
            admin.call('DLTAUTL', *listing, 'REV(3)', 'CONFIRM(*YES)', succeeds=False)
            admin.call('SAVOBJ', *target, 'SAVF(NOLINK)', succeeds=False)
            denied.call('DSPPFM', file, succeeds=False)
            denied.call('STRSQL', sql, succeeds=False)
            linked = records(admin, 'DSPAUTL', *listing)
            entries = records(admin, 'DSPOBJAUT', *target)
            check('database list projects a grant to an existing job for both records and SQL',
                  linked[0]['REVISION'] == '3' and linked[1]['ID'] == str(writer.info['uid'])
                  and linked[2]['NAME'] == 'MIDCAT/DATAA'
                  and any(e['TYPE'] == 'AUTL' and e['PROFILE'] == 'DBTEAM' for e in entries)
                  and any(e['TYPE'] == 'AUTLE' and e['PROFILE'] == 'OPERONE' for e in entries)
                  and rows(writer, sql) == [['1', '40']] and '40' in writer.call('DSPPFM', file)['message'])
            exercise_active_area(admin, writer, sql, check)
            writer.call('STRCMTCTL')
            writer.call('STRSQL', 'UPDATE midcat.dataa SET v=99 WHERE k=1')
            assert rows(writer, sql) == [['1', '99']]
            admin.call('CHGAUTLE', *listing, 'USER(OPERONE)', 'AUT(*EXCLUDE)', 'REV(3)')
        with closing(terminal('operone')) as denied, closing(terminal()) as audit:
            denied.call('STRSQL', sql, succeeds=False)
            denied.call('DSPPFM', file, succeeds=False)
            check('list revocation rolls back a pending write and denies a fresh job',
                  rows(audit, sql) == [['1', '40']])
        admin.call('GRTOBJAUT', *target, 'USER(OPERONE)', 'AUT(*EXCLUDE)')
        admin.call('CHGAUTLE', *listing, 'USER(OPERONE)', 'AUT(*USE)', 'REV(4)')
        with closing(terminal('operone')) as reader:
            reader.call('STRSQL', sql, succeeds=False)
            admin.call('RVKOBJAUT', *target, 'USER(OPERONE)', 'AUT(*ALL)')
            reader.call('STRSQL', 'UPDATE midcat.dataa SET v=99 WHERE k=1', succeeds=False)
            check('a private exclusion shadows the SQL list until explicitly removed',
                  rows(reader, sql) == [['1', '40']])
        admin.call('RVKOBJAUT', *target, *listing, 'REV(5)')
        admin.call('RMVAUTLE', *listing, 'USER(OPERONE)', 'REV(6)')
        admin.call('DLTAUTL', *listing, 'REV(7)', 'CONFIRM(*YES)')
        admin.call('DSPAUTL', *listing, succeeds=False)
        with closing(terminal('operone')) as denied:
            denied.call('STRSQL', sql, succeeds=False)
            check('unlinking a database list clears only inherited SQL authorities',
                  all(row['TYPE'] not in {'AUTLE', 'AUTL'} for row in records(admin, 'DSPOBJAUT', *target)))
