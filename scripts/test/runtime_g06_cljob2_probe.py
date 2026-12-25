"""Own fixed CLJOB2/Resource vectors. Lifecycle/SCRAM belongs to an approved runner.

This module never acquires PostgreSQL, creates a credential or grants native review.
The normal runtime's CLJOB2 wire PARM gate must stay closed.
"""
import json

STEP_SOURCE = """PGM PARM(&A &B)
DCL VAR(&A) TYPE(*INT)
DCL VAR(&B) TYPE(*INT)
DOWHILE COND(&A GT 0)
RUNSQL SQL('UPDATE qgpl.clpdat SET amount=amount+0.01 WHERE id=1')
CHGVAR VAR(&A) VALUE(&A - 1)
ENDDO
CHGVAR VAR(&B) VALUE(&A + 1)
SNDPGMMSG MSG('CL2DONE')
ENDPGM
"""
LIMIT_SOURCE = """PGM PARM(&A &B)
DCL VAR(&A) TYPE(*INT)
DCL VAR(&B) TYPE(*INT)
DOWHILE COND(1 EQ 1)
CHGVAR VAR(&A) VALUE(&A)
ENDDO
ENDPGM
"""
WIRE_VECTORS = [(), ('PARM()',), ('PARM(&N &N)',),
                ('PARM((3 (*INT 4)) (3 (*INT 4)))',), ("PARM('3' '3')",),
                ('PARM(3 3)',), ('PARM(&N &N)', 'DSPMODE(*YES)')]


def prepare(session, check, metadata, fingerprint):
    session.call('CRTSRCPF', 'FILE(QGPL/CLPSRC)')
    session.call('ADDPFM', 'FILE(QGPL/CLPSRC)', 'MBR(MAIN)', 'SRCTYPE(CLP)')
    for program, source in [('CLSTEP', STEP_SOURCE), ('CLLIMIT', LIMIT_SOURCE)]:
        document = session.call('L400SRC', 'OP(READ)', 'FILE(QGPL/CLPSRC)', 'MBR(MAIN)', structured=True)
        revision = document['tables'][0]['rows'][0][1]
        quoted = "'" + source.replace("'", "''") + "'"
        session.call('L400SRC', 'OP(WRITE)', 'FILE(QGPL/CLPSRC)', 'MBR(MAIN)',
                     f'REVISION({revision})', f'CONTENT({quoted})')
        session.call('CRTCLPGM', f'PGM(QGPL/{program})', 'SRCFILE(QGPL/CLPSRC)',
                     'SRCMBR(MAIN)', 'L400CTX(*JOBPARM)')
        check(program + ' published through authenticated JOBPARM compilation', True)
    before = fingerprint('CLSTEP')
    caller = session.info['job_id']
    for i, arguments in enumerate(WIRE_VECTORS):
        session.call('CALL', 'PGM(QGPL/CLSTEP)', *arguments, succeeds=False)
        check(f'CLJOB2 wire gate {i} preserves bytes OBJID grants and format', fingerprint('CLSTEP'), before)
        check(f'CLJOB2 wire gate {i} retains the authenticated Job', session.call('SESSION')['session']['job_id'], caller)
    published = session.call('CRTSRVPGM', 'SRVPGM(QGPL/CLPSRV)', 'FROMFILE(QGPL/CLPPKG)', structured=True)
    service_id = published['tables'][0]['rows'][0][1]
    check('service metadata has an actual published OBJID', bool(service_id))
    session.call('L400BNDSRV', 'SRVPGM(QGPL/CLPSRV)', f"CONTRACT({metadata['contract']})",
                 'ACTION(*PGM)', 'PGM(QGPL/CLCALL)', 'EXPORT(RUN)')
    check('Resource application metadata published without native admission', True)
    return service_id


def admit(session, check, contract):
    session.call('L400BNDSRV', 'SRVPGM(QGPL/CLPSRV)', 'CONTRACT(' + '0' * 64 + ')',
                 'ACTION(*ADMIT)', succeeds=False)
    check('wrong full contract cannot admit the own provider', True)
    admitted = session.call('L400BNDSRV', 'SRVPGM(QGPL/CLPSRV)', f'CONTRACT({contract})',
                            'ACTION(*ADMIT)', structured=True)
    check('existing administrative route admits the exact linked provider', admitted['tables'][0]['rows'][0][6], '*ADMIT')


def native(session, check, mode, count, after):
    result = session.call('CALL', 'PGM(QGPL/CLCALL)', f'PARM({mode} {count})')
    reply = json.loads(result['message'])
    check(f'own caller frame mode{mode}/count{count} has exact copyout', reply['values'], [[2, str(after)]])
    check(f'own caller frame mode{mode}/count{count} has exact return', reply['result'], str(after))
    check('Resource CLJOB2 returns to the same authenticated Job', result['session']['job_id'], session.info['job_id'])


def exercise(first, second, fresh, check, contract):
    """Real PG only after new approval; fresh() creates owned negative-case Jobs."""
    admit(first, check, contract)
    # Bind the real Resource facade before any data command can select a legacy path.
    # Count0 sends no UPDATE and does not require the not-yet-created fixture PF.
    native(first, check, 0, 0, 1)
    def rows(session, sql):
        return session.call('STRSQL', sql, structured=True)['tables'][0]['rows']
    def amount(session):
        return rows(session, 'SELECT amount FROM qgpl.clpdat WHERE id=1')[0][0]
    def record(op, **fields):
        result = first.call('L400RCD', f'OP({op})', 'ID(CLPCUR)',
                            *(f'{key}({value})' for key, value in fields.items()), structured=True)
        check('retained record ' + op, result['tables'][0]['rows'][0][0], '00')
        return result
    first.call('CRTPF', 'FILE(QGPL/CLPDAT)', 'FIELDS(ID:INT,AMOUNT:DEC:20:2)', 'KEY(ID)', 'UNIQUE(*YES)')
    first.write('QGPL/CLPDAT', {'ID': '1', 'AMOUNT': '9007199254740992.02'})
    first.write('QGPL/CLPDAT', {'ID': '2', 'AMOUNT': '0.00'})
    record('OPEN', FILE='QGPL/CLPDAT')
    check('cursor begins at first key', record('READ')['tables'][1]['rows'][0][1], '1')
    first.call('STRCMTCTL')
    native(first, check, 0, 3, 1)
    check('three incoming iterations update exact decimal in caller transaction', amount(first), '9007199254740992.05')
    check('Resource return does not commit', amount(second), '9007199254740992.02')
    check('Resource CLJOB2 preserves cursor position', record('READ')['tables'][1]['rows'][0][1], '2')
    record('CLOSE')
    first.call('ROLLBACK')
    check('explicit caller rollback undoes CLJOB2 SQL', amount(first), '9007199254740992.02')
    first.call('STRCMTCTL')
    native(first, check, 1, 3, 3)
    check('literal temporaries retain caller variable while SQL uses same transaction', amount(first), '9007199254740992.05')
    check('literal return also does not commit', amount(second), '9007199254740992.02')
    first.call('COMMIT')
    check('explicit caller commit publishes CLJOB2 SQL', amount(second), '9007199254740992.05')
    first.call('STRCMTCTL')
    native(first, check, 0, 0, 1)
    check('zero incoming iterations send no SQL update', amount(first), '9007199254740992.05')
    first.call('ROLLBACK')
    for mode, label in [(2, 'foreign frame'), (3, 'wrong explicit width'), (4, 'unchanged128-visit ceiling')]:
        failed = fresh()
        failed.call('CALL', 'PGM(QGPL/CLCALL)', f'PARM({mode} 3)', succeeds=False)
        check(label + ' rejects acceptance without a data update', amount(second), '9007199254740992.05')
        failed.close()
    first.call('L400BNDSRV', 'SRVPGM(QGPL/CLPSRV)', f'CONTRACT({contract})', 'ACTION(*REVOKE)')
    revoked = fresh()
    revoked.call('CALL', 'PGM(QGPL/CLCALL)', 'PARM(0 3)', succeeds=False)
    check('revoked administrative admission prevents execution', amount(second), '9007199254740992.05')
    revoked.close()
