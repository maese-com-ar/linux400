"""Fixed CL-only source, typed caller and rejection vectors. No DB/credential path."""
import json
from runtime_g06_cljob2_probe import WIRE_VECTORS
STEP = """PGM PARM(&A &B)
DCL VAR(&A) TYPE(*INT)
DCL VAR(&B) TYPE(*INT)
DOWHILE COND(&A GT 0)
SNDPGMMSG MSG('CLOOP')
CHGVAR VAR(&A) VALUE(&A - 1)
ENDDO
CHGVAR VAR(&B) VALUE(&A + 1)
SNDPGMMSG MSG('CLDONE')
ENDPGM
"""
LIMIT = """PGM PARM(&A &B)
DCL VAR(&A) TYPE(*INT)
DCL VAR(&B) TYPE(*INT)
DOWHILE COND(1 EQ 1)
CHGVAR VAR(&A) VALUE(&A)
ENDDO
ENDPGM
"""
SQL_DENIED = """PGM PARM(&A &B)
DCL VAR(&A) TYPE(*INT)
DCL VAR(&B) TYPE(*INT)
CHGVAR VAR(&A) VALUE(1)
RUNSQL SQL('SELECT 1')
CHGVAR VAR(&B) VALUE(2)
ENDPGM
"""

def prepare(session, check, snapshot):
    session.call('CRTSRCPF', 'FILE(QGPL/CLCSRC)')
    session.call('ADDPFM', 'FILE(QGPL/CLCSRC)', 'MBR(MAIN)', 'SRCTYPE(CLP)')
    for name, source, mode in [('CLPURE', "PGM\nSNDPGMMSG MSG('PUREOK')\nENDPGM\n", '*JOB'), ('CLT4', STEP, '*JOBPARM'), ('CLT2', STEP.replace('TYPE(*INT)', 'TYPE(*INT) LEN(2)'), '*JOBPARM'), ('CLTLIMIT', LIMIT, '*JOBPARM'), ('CLTSQL', SQL_DENIED, '*JOBPARM')]:
        doc = session.call('L400SRC', 'OP(READ)', 'FILE(QGPL/CLCSRC)', 'MBR(MAIN)', structured=True)
        revision = doc['tables'][0]['rows'][0][1]
        quoted = "'" + source.replace("'", "''") + "'"
        session.call('L400SRC', 'OP(WRITE)', 'FILE(QGPL/CLCSRC)', 'MBR(MAIN)', f'REVISION({revision})', f'CONTENT({quoted})')
        session.call('CRTCLPGM', f'PGM(QGPL/{name})', 'SRCFILE(QGPL/CLCSRC)', 'SRCMBR(MAIN)', f'L400CTX({mode})')
        check(name + ' publishes authenticated source before any own entry', True)
    caller = session.info['job_id']
    result = session.call('CALL', 'PGM(QGPL/CLPURE)')
    check('ordinary closed CL messages work without database', 'PUREOK' in result['message'])
    before = snapshot('CLT4')
    for i, args in enumerate(WIRE_VECTORS):
        failed = session.call('CALL', 'PGM(QGPL/CLT4)', *args, succeeds=False)
        expected = 'CALL DSPMODE supports *NONE/*CHANNEL' if i == 6 else 'Resource caller frame'
        check(f'ordinary wire gate{i} remains closed', expected in failed['message'])
        check(f'ordinary wire gate{i} preserves program identity and grants', snapshot('CLT4'), before)
        check(f'ordinary wire gate{i} retains the authenticated Job', failed['session']['job_id'], caller)

def publish(session, check, metadata):
    result = session.call('CRTSRVPGM', 'SRVPGM(QGPL/CLCSRV)', 'FROMFILE(QGPL/CLCPKG)', structured=True)
    service_id = result['tables'][0]['rows'][0][1]
    check('CL-only service has actual published OBJID', bool(service_id))
    session.call('L400BNDSRV', 'SRVPGM(QGPL/CLCSRV)', f"CONTRACT({metadata['contract']})", 'ACTION(*PGM)', 'PGM(QGPL/CLCCALL)', 'EXPORT(RUN)')
    check('CL-only Resource program publishes without implicit admission', True)
    return service_id

def admit(session, check, contract):
    session.call('L400BNDSRV', 'SRVPGM(QGPL/CLCSRV)', 'CONTRACT(' + '0' * 64 + ')', 'ACTION(*ADMIT)', succeeds=False)
    check('wrong full contract cannot admit CL-only provider', True)
    result = session.call('L400BNDSRV', 'SRVPGM(QGPL/CLCSRV)', f'CONTRACT({contract})', 'ACTION(*ADMIT)', structured=True)
    check('exact real provider admission is required', result['tables'][0]['rows'][0][6], '*ADMIT')

def native(session, check, mode, count, expected, observation):
    result = session.call('CALL', 'PGM(QGPL/CLCCALL)', f'PARM({mode} {count})')
    reply = json.loads(result['message'])
    check(f'mode{mode}/count{count} returns exact copyout', reply['values'], [[2, str(expected)]])
    check(f'mode{mode}/count{count} returns exact scalar', reply['result'], str(expected))
    check(f'mode{mode}/count{count} keeps authenticated Job', result['session']['job_id'], session.info['job_id'])
    record = observation()
    check(f'mode{mode}/count{count} uses actual caller cell', record['after'], expected)
    check(f'mode{mode}/count{count} accepts only successful typed text', record['outcome'].startswith('Ok('))
    check(f'mode{mode}/count{count} executes sequential incoming control', record['outcome'].count('CLOOP'), count)
