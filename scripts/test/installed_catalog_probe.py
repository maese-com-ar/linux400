"""A02. Use real installed identities and preserve the first matching type."""
from contextlib import closing

from order_report_probe import records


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
