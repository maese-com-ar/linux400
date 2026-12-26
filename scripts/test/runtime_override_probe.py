"""Job file overrides applied by native opens, with no SQL/catalog redirection."""


def exercise(first, second, connect, check):
    def command(session, name, **fields):
        return session.call(name, *[f"{key}('{str(value).replace(chr(39), chr(39)*2)}')" for key, value in fields.items()], structured=True)

    def override(session=first, file='INPUT', **fields):
        return command(session, 'OVRDBF', FILE=file, OVRSCOPE='*JOB', **fields)

    def record(session, op, cursor='OVR', succeeds=True, **fields):
        args = {'OP': op, 'ID': cursor, **fields}
        response = session.call('L400RCD', *[f"{k}('{str(v).replace(chr(39),chr(39)*2)}')" for k, v in args.items()], structured=True, succeeds=succeeds)
        if not succeeds:
            return response
        assert response['tables'][0]['rows'] == [['00']], response
        return response['tables'][1]['rows'][0] if len(response['tables']) > 1 else None

    def listed(session=first):
        return command(session, 'DSPOVR', LVL='*JOB')['tables'][0]['rows']

    for file in ['OVRBASE', 'OVRTARGET']:
        first.call('CRTPF', f'FILE(QGPL/{file})')
        first.write(f'QGPL/{file}', {'KEY': '1', 'DATA': file})
    first.call('ADDPFM', 'FILE(QGPL/OVRTARGET)', 'MBR(SECOND)')
    first.write('QGPL/OVRTARGET', {'KEY': '2', 'DATA': 'second member'}, 'MBR(SECOND)')
    first.write('QGPL/OVRTARGET', {'KEY': '3', 'DATA': 'last record'}, 'MBR(SECOND)')
    override(TOFILE='QGPL/OVRTARGET', MBR='SECOND')
    check('override display describes job-local file, member and scope', listed(),
          [['INPUT', 'QGPL/OVRTARGET', 'SECOND', '*JOB', '*NONE', '*JOB']])
    check('overrides are private even between jobs with the same UID', listed(second), [])
    record(second, 'OPEN', FILE='INPUT', succeeds=False)
    record(first, 'OPEN', FILE='INPUT', MBR='PF_MEMBER')
    check('override can replace an absent program file and explicit member', record(first, 'READ')[2], 'second member')
    override(TOFILE='QGPL/OVRBASE')
    check('replacing an override leaves an open cursor on its original member', record(first, 'READ')[2], 'last record')
    record(first, 'CLOSE')
    record(first, 'OPEN', FILE='INPUT')
    check('replacement takes effect on the next open', record(first, 'READ')[2], 'OVRBASE')
    command(first, 'DLTOVR', FILE='INPUT', LVL='*JOB')
    record(first, 'CHAIN', RRN='1')
    check('deleting an override preserves existing cursor binding', record(first, 'CHAIN', RRN='1')[2], 'OVRBASE')
    record(first, 'CLOSE')
    record(first, 'OPEN', FILE='INPUT', succeeds=False)

    override(file='OVRBASE', TOFILE='QGPL/OVRTARGET', MBR='SECOND', POSITION='*END')
    record(first, 'OPEN', FILE='QGPL/OVRBASE')
    check('qualified program file names receive an end-position override', record(first, 'READP')[2], 'last record')
    record(first, 'CLOSE')
    check('catalog display and SQL keep their explicitly named file',
          'OVRBASE' in first.call('DSPPFM', 'FILE(QGPL/OVRBASE)')['message'] and
          'OVRBASE' in first.sql('SELECT data FROM qgpl.ovrbase'))
    command(first, 'DLTOVR', FILE='*ALL', LVL='*JOB')
    override(file='OVRTARGET', MBR='SECOND')
    record(first, 'OPEN', FILE='QGPL/OVRTARGET')
    check('TOFILE FILE preserves the program path while replacing the member', record(first, 'READ')[2], 'second member')
    record(first, 'CLOSE')
    override(file='OVRTARGET', MBR='*FIRST')
    record(first, 'OPEN', FILE='QGPL/OVRTARGET')
    check('FIRST override selects the default physical member', record(first, 'READ')[2], 'OVRTARGET')
    record(first, 'CLOSE')
    command(first, 'DLTOVR', FILE='*ALL', LVL='*JOB')

    first.call('CRTPF', 'FILE(QTEMP/OVRTARGET)')
    first.write('QTEMP/OVRTARGET', {'KEY': 'T', 'DATA': 'temporary target'})
    override(TOFILE='*LIBL/OVRTARGET')
    # The job's current library precedes its configured library list. Keep it
    # outside the two candidate libraries while exercising list reordering.
    first.call('CHGCURLIB', 'LIB(QSYS)')
    first.call('CHGLIBL', 'LIBL(QGPL QTEMP QSYS)')
    record(first, 'OPEN', FILE='INPUT')
    check('override library-list resolution happens at open', record(first, 'READ')[2], 'OVRTARGET')
    record(first, 'CLOSE')
    first.call('CHGLIBL', 'LIBL(QTEMP QGPL QSYS)')
    record(first, 'OPEN', FILE='INPUT')
    check('later opens follow the updated job library list', record(first, 'READ')[2], 'temporary target')
    record(first, 'CLOSE')
    first.call('CHGCURLIB', 'LIB(QTEMP)')
    override(TOFILE='*CURLIB/OVRTARGET')
    record(first, 'OPEN', FILE='INPUT')
    check('override supports current-library resolution and private QTEMP', record(first, 'READ')[2], 'temporary target')
    record(first, 'CLOSE')
    first.call('CHGCURLIB', 'LIB(QGPL)')
    override(TOFILE='QGPL/OVRTARGET', MBR='SECOND')
    first.call('STRCMTCTL')
    record(first, 'OPEN', FILE='INPUT', MODE='*UPDATE')
    record(first, 'READ')
    record(first, 'UPDATE', VALUES='{"DATA":"override update"}')
    check('overridden update targets only the selected member',
          'override update' in first.call('DSPPFM', 'FILE(QGPL/OVRTARGET)', 'MBR(SECOND)')['message'] and
          'OVRTARGET' in first.sql('SELECT data FROM qgpl.ovrtarget'))
    first.call('ROLLBACK')
    record(first, 'CLOSE')
    check('rollback retains override state and restores target data',
          len(listed()) == 1 and 'second member' in first.call('DSPPFM', 'FILE(QGPL/OVRTARGET)', 'MBR(SECOND)')['message'])

    before = listed()
    for args in ["FILE(INPUT) TOFILE(BAD/NAME/EXTRA) OVRSCOPE(*JOB)",
                 "FILE(INPUT) OVRSCOPE(*ACTGRPDFN)",
                 "FILE(INPUT)", "FILE(INPUT) MBR(*ALL) OVRSCOPE(*JOB)",
                 "FILE(INPUT) POSITION(*RRN 2) OVRSCOPE(*JOB)",
                 "FILE(INPUT) WAITRCD(1) OVRSCOPE(*JOB)",
                 "FILE(INPUT) TOFILE(QGPL/OVRTARGET) OVRSCOPE(*JOB) OVRSCOPE(*JOB)"]:
        first.call('OVRDBF', args, succeeds=False)
    check('invalid or unsupported overrides leave the previous entry intact', listed(), before)
    first.call('DLTOVR', 'FILE(INPUT MISSING)', 'LVL(*JOB)', succeeds=False)
    first.call('DLTOVR', 'FILE(INPUT)', succeeds=False)
    check('override deletion validates the complete request before changing state', listed(), before)
    override(file='ANOTHER', TOFILE='QGPL/OVRBASE')
    command(first, 'DLTOVR', FILE='INPUT ANOTHER', LVL='*JOB')
    check('DLTOVR accepts a list of job overrides', listed(), [])
    override(TOFILE='QGPL/OVRMISSING')
    record(first, 'OPEN', FILE='INPUT', succeeds=False)
    first.call('CRTPF', 'FILE(QGPL/OVRMISSING)')
    first.write('QGPL/OVRMISSING', {'KEY': '1', 'DATA': 'created later'})
    record(first, 'OPEN', FILE='INPUT')
    check('override registration defers target existence checks until open', record(first, 'READ')[2], 'created later')
    record(first, 'CLOSE')
    override(TOFILE='QGPL/OVRTARGET', MBR='ABSENT')
    record(first, 'OPEN', FILE='INPUT', succeeds=False)
    check('override cannot silently fall back from a missing member', True)
    command(first, 'DLTOVR', FILE='*ALL', LVL='*JOB')
    bounded = connect()
    try:
        for index in range(128):
            override(bounded, file=f'F{index}', TOFILE='QGPL/OVRBASE')
        bounded.call('OVRDBF', 'FILE(OVER)', 'OVRSCOPE(*JOB)', succeeds=False)
        override(bounded, file='F0', TOFILE='QGPL/OVRTARGET')
        command(bounded, 'DLTOVR', FILE='F1', LVL='*JOB')
        override(bounded, file='OVER')
        check('override limit permits replacement and deletion frees a slot', len(listed(bounded)), 128)
    finally:
        bounded.close()
    fresh = connect()
    try:
        check('a new job does not inherit overrides from an ended job', listed(fresh), [])
    finally:
        fresh.close()
