"""Exercise operator replies and exception handling with installed CL programs."""
from concurrent.futures import ThreadPoolExecutor
from contextlib import closing
import time

from installed_toolchain_probe import source
from order_report_probe import records
from test_runtime_database import Session

QUEUE = 'MSGQ(QSYS/QSYSOPR)'
PROGRAMS = {
    'ESCAPE': """PGM
SNDPGMMSG MSGTYPE(*ESCAPE) MSGF(QGPL/APPDEF) MSGID(CPF1234) ARG1(TAPE)
SNDPGMMSG MSG(UNREACHABLE)
ENDPGM
""",
    'HANDLE': """PGM
CALL PGM(QGPL/ESCAPE)
MONMSG MSGID(CPF1234) EXEC(SNDPGMMSG MSG(CAUGHT_ONCE))
SNDPGMMSG MSG(RESUMED)
ENDPGM
""",
    'ASK': """PGM
DCL VAR(&NUMBER) TYPE(*CHAR)
DCL VAR(&REPLY) TYPE(*CHAR)
DCL VAR(&STATE) TYPE(*CHAR)
SNDPGMMSG MSG('Release order?') MSGTYPE(*INQ) TOMSGQ(QSYS/QSYSOPR) KEY(ask-order) KEYVAR(&NUMBER)
L400WAITMSG MSGQ(QSYS/QSYSOPR) MSGKEY(&NUMBER) WAIT(15) RPY(&REPLY) STATE(&STATE)
SNDPGMMSG MSG(&STATE)
SNDPGMMSG MSG(&REPLY)
ENDPGM
"""}


def exercise_messages(runtime, socket, terminal, check):
    with runtime(), closing(Session(socket)) as owner:
        owner.socket.settimeout(60)
        owner.call('CRTSRCPF', 'FILE(QGPL/OPRSRC)')
        owner.call('CRTMSGF', 'MSGF(QGPL/APPDEF)')
        owner.call('ADDMSGD', 'MSGF(QGPL/APPDEF)', 'MSGID(CPF1234)', 'MSGTYPE(*DIAG)',
                   "MSG('Stock error {1}')", 'PARMS(1)', 'SEV(45)')
        for name, code in PROGRAMS.items():
            source(owner, name, 'CLP', code, file='OPRSRC')
            owner.call('CRTCLPGM', f'PGM(QGPL/{name})', 'SRCFILE(QGPL/OPRSRC)', f'SRCMBR({name})')
        for user, level in [('OPERONE', '*CHANGE'), ('OPERTWO', '*EXCLUDE')]:
            owner.call('GRTOBJAUT', 'OBJ(QSYS/QSYSOPR)', 'OBJTYPE(*MSGQ)', f'USER({user})', f'AUT({level})')
        escaped = owner.call('CALL', 'PGM(QGPL/ESCAPE)', succeeds=False)
        check('unmonitored CL escape preserves the CPF and stops before the next statement',
              escaped['code'] == 'CPF1234' and 'Stock error TAPE' in escaped['message']
              and 'UNREACHABLE' not in escaped['message'])
        caught = owner.call('CALL', 'PGM(QGPL/HANDLE)')['message']
        check('MONMSG handles exactly one nested CPF and resumes the original job',
              caught.count('CAUGHT_ONCE') == 1 and 'RESUMED' in caught and 'UNREACHABLE' not in caught)
        with closing(terminal('operone')) as operator, closing(terminal('opertwo')) as peer, \
                ThreadPoolExecutor(max_workers=1) as workers:
            waiting = workers.submit(owner.call, 'CALL', 'PGM(QGPL/ASK)')
            deadline = time.monotonic() + 12
            while not waiting.done():
                pending = [msg for msg in records(operator, 'DSPMSG', QUEUE) if msg['TEXT'] == 'Release order?']
                if pending or time.monotonic() >= deadline:
                    break
                time.sleep(.05)
            if waiting.done():
                raise AssertionError(f'Inquiry did not wait for the operator: {waiting.result()}')
            inquiry, = pending
            key = f"MSGKEY({inquiry['NUMBER']})"
            check('QSYSOPR identifies the exact sending job and pending inquiry',
                  inquiry['STATE'] == 'PENDING' and inquiry['FROM_JOB'] == owner.info['job_id'])
            peer.call('DSPMSG', QUEUE, key, succeeds=False)
            peer.call('SNDRPY', QUEUE, key, 'RPY(NO)', 'KEY(noauth)', succeeds=False)
            check('an excluded operator cannot read, answer or unblock the sender', not waiting.done())
            for _ in range(2):
                operator.call('SNDRPY', QUEUE, key, 'RPY(PROCEED)', 'KEY(release-order)')
            operator.call('SNDRPY', QUEUE, key, 'RPY(CONFLICT)', 'KEY(release-order)', succeeds=False)
            result = waiting.result(timeout=30)['message']
            check('the authenticated operator resumes CL with exactly one answer',
                  'ANSWERED' in result and result.count('PROCEED') == 1)
    with runtime(), closing(terminal('operone')) as operator:
        row, = records(operator, 'DSPMSG', QUEUE, key)
        check('operator decision survives service restart with the original message number',
              row['STATE'] == 'ANSWERED' and row['REPLY'] == 'PROCEED')
