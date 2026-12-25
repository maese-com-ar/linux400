"""Exercise persistent scheduled work and its real, countable FIFO effect."""
from contextlib import closing
import time

from installed_toolchain_probe import source
from order_report_probe import job, records, rows, wait_job
from test_runtime_database import Session

POST = r'''#include <l400_runtime.h>
int main(void) {
    const unsigned char command[] = "SNDDTAQ DTAQ(QGPL/TICKQ) MSG(ONCE)";
    return l400_command_buffer(command, sizeof(command)-1) != 0;
}
'''
LONG = '''#include <unistd.h>
int main(void) { sleep(40); return 0; }
'''
QUEUE = 'DTAQ(QGPL/TICKQ)'


def count(session):
    return int(records(session, 'DSPDTAQ', QUEUE)[0]['COUNT'])


def current_caller(session):
    pid, = rows(session, 'SELECT pg_backend_pid()')
    return session.call('SESSION')['session']['job_id'], int(pid[0])


def require_idle(session, pending, program='TICK'):
    # Earlier committed history and read-only inspection remain usable.
    # Never implicitly settle the caller's transaction to publish a job.
    session.call('STRCMTCTL')
    transaction = rows(session, 'SELECT pg_current_xact_id()::text')
    before = job(session, pending)
    numbers = {record['NUMBER'] for record in records(session, 'WRKUSRJOB')}
    for command, args in (
            ('SBMJOB', [f'CMD(CALL PGM(QGPL/{program}))', 'JOB(BLOCKED)', 'JOBQ(QBATCH)']),
            ('L400CRTCLS', ['CLS(QGPL/BLOCKCLS)']),
            ('L400CRTJOBD', ['JOBD(QGPL/BLOCKJOB)', 'CLS(QGPL/BLOCKCLS)']),
            ('CHGJOB', [f'JOB({pending})', 'JOBPTY(9)']),
            ('HLDJOB', [f'JOB({pending})']),
            ('RLSJOB', [f'JOB({pending})']),
            ('ENDJOB', [f'JOB({pending})'])):
        reply = session.call(command, *args, succeeds=False)
        if 'idle SQL job' not in reply['message']:
            raise AssertionError('The transaction must reject batch publication before dispatch')
    if rows(session, 'SELECT pg_current_xact_id()::text') != transaction:
        raise AssertionError('A refused batch request closed the original transaction')
    session.sql('SELECT 1/0', succeeds=False)
    denial = session.call('ENDJOB', f'JOB({pending})', succeeds=False)
    if 'idle SQL job' not in denial['message']:
        raise AssertionError('An aborted transaction cannot cancel a queued job')
    session.sql('SELECT 1', succeeds=False)
    session.call('ROLLBACK')
    session.call('L400DSPCLS', 'CLS(QGPL/BLOCKCLS)', succeeds=False)
    session.call('L400DSPJOBD', 'JOBD(QGPL/BLOCKJOB)', succeeds=False)
    after = job(session, pending)
    return (all(before[k] == after[k] for k in ('NUMBER', 'STATE', 'JOBPTY', 'PID'))
            and numbers == {record['NUMBER'] for record in records(session, 'WRKUSRJOB')})


def exercise_jobs(runtime, socket, check):
    with runtime(), closing(Session(socket)) as admin:
        admin.socket.settimeout(90)
        admin.call('CRTDTAQ', QUEUE)
        admin.call('CRTSRCPF', 'FILE(QGPL/TICKSRC)')
        for member, code in [('TICK', POST), ('LONGBATCH', LONG)]:
            source(admin, member, 'C', code, file='TICKSRC')
            admin.call('CRTPGM', f'PGM(QGPL/{member})', 'SRCFILE(QGPL/TICKSRC)', f'SRCMBR({member})')

        def submit(name, *options, program='TICK'):
            result = admin.call('SBMJOB', f'CMD(CALL PGM(QGPL/{program}))', f'JOB({name})',
                                'JOBQ(QBATCH)', *options)
            return result['message'].split()[1]

        def scheduled(name, at, missed):
            return submit(name, f'AT({at})', 'TIMEZONE(Etc/UTC)', 'FOLD(*REJECT)',
                          f'MISSED({missed})', 'GRACE(0)')

        original = current_caller(admin)
        admin.call('HLDJOBQ', 'JOBQ(QBATCH)')
        admin.call('CHGJOBQ', 'JOBQ(QBATCH)', 'MAXACT(1)')
        suspended = submit('INTERRUPT', 'JOBPTY(50)', program='LONGBATCH')
        check('active and aborted SQL prevent batch changes without settling the caller transaction',
              require_idle(admin, suspended) and original == current_caller(admin))
        admin.call('CHGJOB', f'JOB({suspended})', 'JOBPTY(1)')
        admin.call('HLDJOB', f'JOB({suspended})')
        future = scheduled('FUTURE', '2038-01-01T12:00:00', '*RUNONCE')
        overdue = scheduled('OVERDUE', '2020-12-01T12:00:00', '*RUNONCE')
        skipped = scheduled('SKIPPED', '2020-12-01T12:00:00', '*SKIP')
        missed = wait_job(admin, skipped, 'Cancelled', seconds=20)
        check('missed calendar job skipped without a process or queue effect',
              missed['RESULT'] == 'Missed' and not missed['PID'] and count(admin) == 0)
        if current_caller(admin) != original:
            raise AssertionError('Batch submission must retain the same SQL job and PostgreSQL backend')
        due = job(admin, future)
        check('scheduled UTC occurrence retained with its zone and deadline',
              due['STATE'] == 'Queued' and due['TIMEZONE'] == 'Etc/UTC'
              and int(due['DUE_UTC']) == 2145960000 and len(due['TZ_DIGEST']) == 64)
    with runtime(), closing(Session(socket)) as admin:
        original = current_caller(admin)
        held = job(admin, suspended)
        check('queue, held job, priority and scheduled deadline survived restart',
              held['STATE'] == 'Held' and held['JOBPTY'] == '1' and job(admin, overdue)['STATE'] == 'Queued'
              and job(admin, future)['DUE_UTC'] == due['DUE_UTC'] and count(admin) == 0)
        admin.call('RLSJOB', f'JOB({suspended})')
        admin.call('RLSJOBQ', 'JOBQ(QBATCH)')
        running = wait_job(admin, suspended, 'Running', seconds=25)
        admin.call('HLDJOB', f'JOB({suspended})')
        check('running job holds its single slot while suspended',
              running['PID'] and job(admin, suspended)['STATE'] == 'RunningHeld'
              and job(admin, overdue)['STATE'] == 'Queued' and count(admin) == 0)
        admin.call('RLSJOB', f'JOB({suspended})')
        wait_job(admin, suspended, 'Running', seconds=10)
        admin.call('ENDJOB', f'JOB({suspended})', 'OPTION(*IMMED)')
        ended = wait_job(admin, suspended, 'Ended')
        completed = wait_job(admin, overdue)
        check('ended worker frees the slot for exactly one late execution',
              'Signal' in ended['RESULT'] and completed['SESSION_ID'] and count(admin) == 1)
        execution = completed['SESSION_ID']
        check('batch control retains its SQL caller and runs the batch in a separate session',
              current_caller(admin) == original and execution != original[0])
    with runtime(), closing(Session(socket)) as admin:
        check('second restart retains all terminal outcomes and never replays the queue effect',
              job(admin, skipped)['RESULT'] == 'Missed' and job(admin, suspended)['STATE'] == 'Ended'
              and job(admin, overdue)['SESSION_ID'] == execution and count(admin) == 1)
        admin.call('ENDJOB', f'JOB({future})')
        check('the future occurrence cancels without running', job(admin, future)['STATE'] == 'Cancelled')
        check('the native batch delivered the original FIFO message',
              'ONCE' in admin.call('RCVDTAQ', QUEUE, 'WAIT(0)')['message'] and count(admin) == 0)
        start = time.monotonic()
        admin.call('RCVDTAQ', QUEUE, 'WAIT(1)', succeeds=False)
        check('empty FIFO times out without replaying a message', time.monotonic() - start >= .9 and count(admin) == 0)
