"""Real authorized batch CALL, job-local PostgreSQL and active-job evidence."""
from contextlib import closing
from pathlib import Path
import time
import uuid


def worker_count(active):
    # Match only the bootstrapped role of this worker on the disposable database.
    identifier = uuid.UUID(hex=active['SESSION_ID']).hex
    return ("SELECT count(*) FROM pg_stat_activity WHERE datname=current_database() "
            "AND usename='l400_' || datid::text || '_j_" + identifier + "'")


def sql_observation(active):
    return worker_count(active) + " AND state='active' AND query='SELECT pg_sleep(5)'"


def exercise(session, check, capture=None, completed_capture=None, *, host_seconds=30):
    def literal(text):
        return "'" + text.replace("'", "''") + "'"

    session.call('CRTPF', 'FILE(QGPL/BATCHDB)', 'FIELDS(ID:INT,VALUE:INT)', 'KEY(ID)')
    session.write('QGPL/BATCHDB', {'ID': '1', 'VALUE': '0'})
    session.call('CRTSRCPF', 'FILE(QGPL/BATCHSRC)')
    session.call('ADDPFM', 'FILE(QGPL/BATCHSRC)', 'MBR(BATCHDB)', 'SRCTYPE(C)')
    document = session.call('L400SRC', 'OP(READ)', 'FILE(QGPL/BATCHSRC)', 'MBR(BATCHDB)', structured=True)
    revision = document['tables'][0]['rows'][0][1]
    source = r'''
#include <stdint.h>
#include <string.h>
#include <stdio.h>
#include <stdlib.h>
#include <unistd.h>
extern uint32_t l400_command_buffer(const unsigned char *,uint32_t);
static int command(const char *s) {
 return l400_command_buffer((const unsigned char *)s,(uint32_t)strlen(s));
}
int main(int argc, char **argv) {
 if (!getenv("L400_RUNTIME_FD") || getenv("L400_RUNTIME_SOCKET") || getuid()==0) return 10;
 printf("BATCHDB-NATIVE uid=%lu pid=%lu\n",(unsigned long)getuid(),(unsigned long)getpid());
 fflush(stdout);
 if(argc==2 && !strcmp(argv[1],"NATIVE")) {
   puts("BATCHDB-NATIVE-WAIT");
   fflush(stdout);
   sleep(5);
   return 14;
 }
 if(command("RUNSQL SQL('UPDATE qgpl.batchdb SET value=41 WHERE id=1')")) return 11;
 if(command("RUNSQL SQL('SELECT pg_sleep(5)')")) return 12;
 if(argc==2 && !strcmp(argv[1],"HOLD")) sleep(5);
 if(command("RUNSQL SQL('UPDATE qgpl.batchdb SET value=value+1 WHERE id=1')")) return 13;
 puts("BATCHDB-POSTGRES-OK");
 return 0;
}
'''
    session.call('L400SRC', 'OP(WRITE)', 'FILE(QGPL/BATCHSRC)', 'MBR(BATCHDB)',
                 'CONTENT('+literal(source)+')', 'REVISION('+revision+')')
    session.call('CRTPGM', 'PGM(QGPL/BATCHPG)', 'SRCFILE(QGPL/BATCHSRC)', 'SRCMBR(BATCHDB)')
    from installed_jobs_probe import current_caller, require_idle
    original = current_caller(session)
    session.call('HLDJOBQ', 'JOBQ(QBATCH)')
    submitted_at = time.monotonic()
    submitted = session.call('SBMJOB', 'CMD(CALL PGM(QGPL/BATCHPG))', 'JOB(DBDEMO)')
    number = int(submitted['message'].split()[1])
    check('open and failed SQL transactions cannot change or submit queued work',
          require_idle(session, str(number), program='BATCHPG'))
    check('job control preserves the submitting job and its database connection',
          current_caller(session), original)
    # The wall-clock execution probe starts at release. Account separately
    # for the intentional hold while testing the caller's transaction gate.
    started = time.monotonic()
    session.call('RLSJOBQ', 'JOBQ(QBATCH)')

    def rows(command, *args):
        table = session.call(command, *args, structured=True)['tables'][0]
        return [dict(zip(table['columns'], row)) for row in table['rows']]

    active = None
    deadline = started + 20
    while time.monotonic() < deadline:
        found = [r for r in rows('WRKACTJOB') if r['NUMBER'] == str(number) and r['STATE'] == 'Running']
        if found:
            active = found[0]
            break
        time.sleep(.05)
    check('actual PostgreSQL batch job appears Running in WRKACTJOB', active is not None)
    check('active batch preserves authenticated submitting UID', active['UID'], str(session.info['uid']))
    check('active job has real worker PID', int(active['PID']) > 0)
    check('active process observations match current boot/start identity',active['PROCESS_OBSERVATION'],'CURRENT')
    check('actual native virtual memory observed',int(active['VIRTUAL_KIB'])>0)
    check('process CPU and RSS are nonnegative real observations',int(active['CPU_MS'])>=0 and int(active['RSS_KIB'])>=0)

    console = capture(number) if capture else None
    if console is not None:
        check('real WRKACTJOB console displays active native job at both widths', console['state'] == 'Running' and len(console['captures']) == 2)
        check('console and active service report same native PID', str(console['pid']), active['PID'])
        check('WRKJOB shows lifecycle observations without promising SQL settlement at both widths',
              [(p['width'], p['height']) for p in console['lifecycle']], [(80, 24), (132, 27)])
    qualified = f"{number:06}/{active['USER']}/{active['NAME']}"
    subsystem = next(row for row in rows('WRKSBS') if row['SBS'] == 'QSYS/QBATCHSBS')
    scope = ["SBS(QSYS/QBATCHSBS)", "USER(*CURRENT)", f"OBJID('{subsystem['OBJID']}')"]
    filtered = rows('WRKACTJOB', *scope, f'JOB({qualified})', 'SEQ(*CPU)')
    check('active worker resolves through pinned subsystem, account and qualified job',
          len(filtered) == 1 and filtered[0]['PID'] == active['PID'])
    check('mismatched job name cannot select an active worker',
          not rows('WRKACTJOB', *scope, f"JOB({number}/{active['USER']}/OTHER)", 'SEQ(*STG)'))
    session.call('WRKACTJOB', 'SBS(QSYS/QBATCHSBS)', 'OBJID(wrong)', succeeds=False)
    history = None
    while time.monotonic() < deadline:
        history = rows('WRKJOB', f'JOB({number})')[0]
        if history['STATE'] in ('Completed', 'Failed', 'Interrupted', 'Cancelled'):
            break
        time.sleep(.05)
    elapsed = time.monotonic() - started
    check('native PostgreSQL batch completes', history['STATE'], 'Completed')
    check('host and worker capture the configured batch execution limit',
          [history['HOST_EXECUTION_SECONDS'], history['EFFECTIVE_EXECUTION_SECONDS']],
          [str(host_seconds), str(host_seconds)])
    check('ordinary batch finishes within 30 seconds of queue release', elapsed < 30)
    check('completed batch did not inherit or replace its caller session',
          bool(history['SESSION_ID']) and history['SESSION_ID'] != original[0]
          and current_caller(session) == original)
    log = session.call('DSPJOBLOG', f'JOB({number})')['message']
    check('job log proves native execution and PostgreSQL calls',
          'BATCHDB-NATIVE uid=' in log and 'BATCHDB-POSTGRES-OK' in log)
    table = session.call('DSPPFM', 'FILE(QGPL/BATCHDB)', structured=True)['tables'][0]
    check('batch PostgreSQL effects survive its completion',
          any(row[table['columns'].index('VALUE')] == '42' for row in table['rows']))
    check('completed batch no longer appears in WRKACTJOB',
          all(r['NUMBER'] != str(number) for r in rows('WRKACTJOB')))
    check('completed job does not reuse live process measurements',history['PROCESS_OBSERVATION']=='NOT_APPLICABLE' and history['CPU_MS'] is None and history['RSS_KIB'] is None)
    if completed_capture:
        completed=completed_capture(number)
        check('actual active panel excludes completed job while user history retains it',completed['active_absent'] and completed['history_present'])
    check('actual PostgreSQL worker session context is captured',active['DATABASE_CONTEXT'],'POSTGRESQL')
    return {'number': number, 'held_seconds': started - submitted_at,
            'elapsed_seconds': elapsed, 'active_job': active,
            'console': console, 'completed_job': history, 'job_log': log, 'database_result': table,
            'host_seconds': host_seconds, 'scope': 'native service integration on a disposable host database'}


def deadline_settlement(mode, job, log):
    """Check a persisted outcome against its observed boundary. Never settle a job here."""
    seconds = {'nativecut': '4', 'deadline': '1', 'sqlcut': '4'}[mode]
    if job['EFFECTIVE_EXECUTION_SECONDS'] != seconds or job['DATABASE_CONTEXT'] != 'POSTGRESQL':
        raise ValueError('Missing classified PostgreSQL deadline')
    status = log.partition('\n')[0]
    header, _, history = log.rpartition('\nCommand history:\n')
    identity = f"BATCHDB-NATIVE uid={job['UID']} pid={job['PID']}"
    if (not job['PID'] or 'BATCHDB-POSTGRES-OK' in log
            or not history.startswith('1 req=1 depth=0 CALL INTENT\n')
            or not history.rstrip().endswith(' depth=0 CALL CPF0001')):
        raise ValueError('Missing original CALL or terminal failure')
    if mode == 'nativecut' and (header.splitlines().count(identity) != 1
                               or 'BATCHDB-NATIVE-WAIT' not in header.splitlines()
                               or 'RUNSQL' in history):
        raise ValueError('Missing the native-only wait before the deadline')
    if job['STATE'] == 'Failed':
        if (mode == 'sqlcut' or job['RESULT'] != 'Signal(9)'
                or status != 'CPF0001 CALL stopped: elapsed execution deadline exceeded; check committed effects'):
            raise ValueError('Missing elapsed native kill or unexpected loss of the active RPC')
        return 'Failed'
    # A deadline can be observed between RPCs or before the in-flight
    # response is sent. Only the latter must keep the original reservation.
    if (mode == 'nativecut' or job['STATE'] != 'Interrupted' or job['RESULT'] != 'Interrupted'
            or status != ('CPF0001 Private CALL cancelled before result delivery '
                          '(elapsed execution deadline exceeded). Check committed effects. No replay.')):
        raise ValueError('Missing deadline at the unacknowledged service boundary')
    if (header.splitlines().count(identity) != 1 or 'BATCHDB-NATIVE-WAIT' in header
            or ' depth=1 RUNSQL INTENT' not in history):
        raise ValueError('Missing private SQL command or original worker')
    if mode == 'sqlcut' and (history.count(' depth=1 RUNSQL INTENT') != 2
                             or history.count(' depth=1 RUNSQL CPF0000') != 1
                             or history.count(' depth=1 RUNSQL CPF0001') != 1):
        raise ValueError('Expected one successful write and one cancelled SQL wait')
    return 'Interrupted'


def queue_budget(session):
    table = session.call('WRKOBJ', 'OBJ(QSYS/QBATCH)', 'OBJTYPE(*JOBQ)', structured=True)['tables'][0]
    queue_id = table['rows'][0][table['columns'].index('ID')]
    return ['SCOPE(*JOBQ)', 'OBJ(QSYS/QBATCH)', f'OBJID({queue_id})']


def verify_sql_cut(monitor, admin, number, row):
    # Require the real worker's query and committed write before its deadline.
    limit = time.monotonic() + 10
    while time.monotonic() < limit:
        active = row(number)
        if active['STATE'] == 'Running' and active['PID'] and admin(sql_observation(active)) == '1':
            result = monitor.call('STRSQL', 'SELECT value FROM qgpl.batchdb WHERE id=1', structured=True)
            if result['tables'][0]['rows'] == [['41']]:
                return active
        if active['STATE'] in ('Completed', 'Failed', 'Interrupted', 'Cancelled'):
            break
        time.sleep(.1)
    raise AssertionError('Missing the live SQL wait or its preceding worker commit')


def verify_worker_gone(active, admin):
    limit = time.monotonic() + 2
    while admin(worker_count(active)) != '0' or Path('/proc', active['PID']).exists():
        if time.monotonic() > limit:
            raise TimeoutError('Cancelled SQL backend or native process remains active')
        time.sleep(.1)


def verify_log_display(job, log, observation):
    """Reconstruct the fixture's complete log from two real WRKJOB views."""
    result = job['RESULT']
    if (job['STATE'] != 'Interrupted' or result not in ('Interrupted', 'InterruptedAcknowledged')
            or observation['result'] != result
            or any(str(observation[key.lower()]) != job[key] for key in ('NUMBER', 'UID', 'PID'))):
        raise ValueError('Job identity or interruption result changed in the console')
    pending = result == 'Interrupted'
    help_text = ' '.join(observation['help'])
    if ('RCVJOB' in help_text) != pending or ('already acknowledged' in help_text) == pending:
        raise ValueError('Console offers recovery inconsistent with the recorded result')
    captures = observation['captures']
    if [(c['width'], c['height']) for c in captures] != [(80, 24), (132, 27)]:
        raise ValueError('Missing interrupted job geometry')
    for capture in captures:
        width, height = capture['width'], capture['height']
        first, last = capture['pages']
        for page in (first, last):
            if (len(page) != height-1 or any(len(line) != width for line in page)
                    or f"WRKJOB Number {job['NUMBER']} " not in page[0] or 'Tab: Log ' not in page[1]):
                raise ValueError('Wrong job, tab or terminal area')
        # Viewport excludes the header, borders, help bar and refresh status.
        # Home and End overlap on the short synthetic log. Compare every
        # displayed word in order to the independently requested DSPJOBLOG.
        start, end = ([row[1:-1].rstrip() for row in page[5:-7]] for page in (first, last))
        overlap = next((n for n in range(len(start), 0, -1) if start[-n:] == end[:n]), 0)
        if ' '.join(start + end[overlap:]).split() != log.split():
            raise ValueError('Lost, duplicated or stale log content in WRKJOB')


def exercise_lifecycle(session, check, connect, admin, outcomes, *, capture_log):
    """Existing native DB program under captured bounds and detached submission."""
    def row(number):
        table=monitor.call('WRKJOB',f'JOB({number})',structured=True)['tables'][0]
        return dict(zip(table['columns'],table['rows'][0]))
    def terminal(number):
        deadline=time.monotonic()+18
        while time.monotonic()<deadline:
            current=row(number)
            if current['STATE'] in ('Completed','Failed','Ended','Interrupted','Cancelled'):
                return current
            time.sleep(.2)
        raise TimeoutError('bounded batch lifecycle')
    from installed_jobs_probe import current_caller
    original = current_caller(session)
    session.call('L400CRTCLS','CLS(QGPL/SHORTCLS)','CPUSEC(1)','MEMMB(64)','TIMEOUT(1)')
    session.call('L400CRTJOBD','JOBD(QGPL/SHORTJOB)','CLS(QGPL/SHORTCLS)','CURLIB(QGPL)','INLLIBL(QGPL QSYS)')
    session.call('STRCMTCTL')
    session.call('L400DSPCLS', 'CLS(QGPL/SHORTCLS)')
    session.call('L400DSPJOBD', 'JOBD(QGPL/SHORTJOB)')
    for command, spec in [('L400DLTCLS', 'CLS(QGPL/SHORTCLS)'), ('L400DLTJOBD', 'JOBD(QGPL/SHORTJOB)'),
                          ('L400REVCLS', 'CLS(QGPL/SHORTCLS)'), ('L400REVJOBD', 'JOBD(QGPL/SHORTJOB)')]:
        denial = session.call(command, spec, succeeds=False)
        if 'idle SQL job' not in denial['message']:
            raise AssertionError('Definition mutation reached the catalog inside a transaction')
    session.call('ROLLBACK')
    check('batch definitions retain their SQL owner and separate inspection from publication',
          current_caller(session), original)
    session.call('L400CRTCLS', 'CLS(QGPL/SQLCUT)', 'CPUSEC(1)', 'MEMMB(64)', 'TIMEOUT(4)')
    session.call('L400CRTJOBD', 'JOBD(QGPL/SQLCUTJOB)', 'CLS(QGPL/SQLCUT)', 'CURLIB(QGPL)', 'INLLIBL(QGPL QSYS)')
    budget_args = queue_budget(session)
    # In addition to the original one-second race, independently require both
    # outcomes with a native-only worker and an observed, active SQL RPC.
    for mode in ['nativecut', 'deadline', 'sqlcut', 'disconnect', 'end']:
        # A dedicated observer stays within the unchanged interactive history bound.
        monitor=connect()
        # A one-second budget includes association and native CALL preparation.
        # It promises cancellation, not completion of the first SQL command.
        # Preserve a known committed baseline here; ENDJOB below separately
        # requires observing the worker's own first commit before termination.
        baseline = '41' if mode in ('nativecut', 'deadline') else '0'
        monitor.call('RUNSQL',f"SQL('UPDATE qgpl.batchdb SET value={baseline} WHERE id=1')")
        submitter=connect()
        args=['CMD(CALL PGM(QGPL/BATCHPG))',f'JOB({mode.upper()})']
        if mode == 'deadline':
            args.append('JOBD(QGPL/SHORTJOB)')
        if mode == 'nativecut':
            args[0] = "CMD(CALL PGM(QGPL/BATCHPG) PARM('NATIVE'))"
        if mode in ('nativecut', 'sqlcut'):
            args.append('JOBD(QGPL/SQLCUTJOB)')
        if mode=='end': args[0]="CMD(CALL PGM(QGPL/BATCHPG) PARM('HOLD'))"
        started=time.monotonic()
        number=int(submitter.call('SBMJOB',*args)['message'].split()[1])
        # Every case closes the original submitting session. The job remains durable.
        submitter.close()
        live = verify_sql_cut(monitor, admin, number, row) if mode == 'sqlcut' else None
        if mode=='end':
            limit = time.monotonic() + 10
            while time.monotonic() < limit:
                current = row(number)
                if current['STATE'] == 'Running':
                    break
                time.sleep(.2)
            else:
                raise TimeoutError(f"Native batch did not start ({current['STATE']})")
            query = sql_observation(current)
            limit = time.monotonic() + 10
            while time.monotonic() < limit:
                value = monitor.call('STRSQL', 'SELECT value FROM qgpl.batchdb WHERE id=1', structured=True)
                if value['tables'][0]['rows'] == [['41']]:
                    break
                time.sleep(.2)
            else:
                raise TimeoutError(f"First committed effect missing ({row(number)['STATE']})")
            while admin(query) != '1':
                if time.monotonic() > limit:
                    raise TimeoutError('native batch SQL wait')
                time.sleep(.1)
            denial = monitor.call('HLDJOB', f'JOB({number})', succeeds=False)
            check('HLDJOB cannot claim suspension while the service is executing SQL',
                  denial['code'] == 'CPF0001' and 'Service work active' in denial['message']
                  and row(number)['STATE'] == 'Running')
            # Only the native HOLD branch sleeps again after the RPC returns.
            # Wait for the idle boundary and require a real hold acknowledgment.
            limit = time.monotonic() + 9
            state = activity = None
            while time.monotonic() < limit:
                if admin(query) == '0':
                    detail = monitor.call('WRKJOB', f'JOB({number})', structured=True)['tables']
                    state = dict(zip(detail[0]['columns'], detail[0]['rows'][0]))['STATE']
                    activity = dict(detail[1]['rows'])['SERVICE_WORK']
                    if state != 'Running':
                        raise AssertionError(f'Native HOLD branch finished before suspension ({state})')
                    if activity == 'IDLE_AT_SAMPLE':
                        break
                time.sleep(.2)
            else:
                raise TimeoutError(f'Native worker did not return from SQL ({state}, {activity})')
            monitor.call('HLDJOB',f'JOB({number})')
            check('actual DB batch can be held before ENDJOB',row(number)['STATE'],'RunningHeld')
            monitor.call('ENDJOB',f'JOB({number})','OPTION(*IMMED)')
        final=terminal(number)
        # Retain the terminal job, log and exact SQL response before any
        # assertion: a short deadline may expire before the first SQL effect.
        query=monitor.call('STRSQL','SELECT value FROM qgpl.batchdb WHERE id=1',structured=True)
        value=query['message']
        result_rows=query['tables'][0]['rows']
        outcome={'mode':mode,'job':final,'database_result':value,
                 'database_rows':result_rows,'committed_baseline':baseline,
                 'elapsed_seconds':time.monotonic()-started,
                 'log':monitor.call('DSPJOBLOG',f'JOB({number})')['message']}
        outcomes.append(outcome)
        print('BATCH_LIFECYCLE_OBSERVATION', repr(outcome), flush=True)
        if live:
            outcome['active_sql'] = live
            check('deadline took effect on the observed SQL worker',
                  (final['SESSION_ID'], final['PID']), (live['SESSION_ID'], live['PID']))
        expected = {'disconnect': 'Completed', 'end': 'Ended'}.get(mode)
        if expected is None:
            expected = deadline_settlement(mode, final, outcome['log'])
            outcome['settlement'] = expected
            verify_worker_gone(final, admin)
        check(f'actual DB batch {mode} terminal state',final['STATE'],expected)
        active=monitor.call('WRKACTJOB',structured=True)['tables'][0]
        check(f'actual DB batch {mode} absent from active jobs',all(r[0]!=str(number) for r in active['rows']))
        check(f'actual DB batch {mode} clears live metrics',final['PROCESS_OBSERVATION']=='NOT_APPLICABLE' and final['CPU_MS'] is None)
        if mode in ('nativecut', 'deadline', 'sqlcut'):
            check(f'{mode} preserves the exact committed SQL value', result_rows, [['41']])
            outcome['worker_first_commit_proved'] = live is not None
            if expected == 'Interrupted':
                outcome.update(before_review=final, log_before_review=outcome['log'])
                if mode == 'sqlcut':
                    outcome['console_before'] = capture_log(number)
                    verify_log_display(final, outcome['log'], outcome['console_before'])
                outcome['job'] = reconcile_interrupted(monitor, connect, check, final, budget_args, 'BATCHDB-NATIVE')
                outcome['log'] = monitor.call('DSPJOBLOG', f'JOB({number})')['message']
                check(f'{mode} retains the interrupted PID exactly once after operator review',
                      outcome['log'].count(f"pid={final['PID']}") == 1 and 'InterruptedAcknowledged' in outcome['log'])
                if mode == 'sqlcut':
                    outcome['console_after'] = capture_log(number)
                    verify_log_display(outcome['job'], outcome['log'], outcome['console_after'])
                    check('both WRKJOB displays distinguish the SQL interruption from its review',
                          outcome['console_before']['help'] != outcome['console_after']['help'])
                query = monitor.call('STRSQL', 'SELECT value FROM qgpl.batchdb WHERE id=1', structured=True)
                check(f'{mode} review never repeats a database effect', query['tables'][0]['rows'], result_rows)
        else:
            check(f'actual DB batch {mode} committed effects remain visible',result_rows,[[str(42 if mode=='disconnect' else 41)]])
            outcome['worker_first_commit_proved'] = True
        monitor.close()
    return outcomes


def verify_lifecycle_recovery(session, check, outcomes, *, capture_log):
    for outcome in outcomes:
        number=outcome['job']['NUMBER']
        table=session.call('WRKJOB',f'JOB({number})',structured=True)['tables'][0]
        restored=dict(zip(table['columns'],table['rows'][0]))
        check(f"{outcome['mode']} durable terminal history survives runtime restart",restored,outcome['job'])
        check(f"{outcome['mode']} job log survives runtime restart",
              session.call('DSPJOBLOG',f'JOB({number})')['message'],outcome['log'])
        if outcome['mode'] == 'sqlcut':
            observation = capture_log(number)
            outcome['console_restarted'] = observation
            verify_log_display(restored, outcome['log'], observation)
            check('SQL interruption review matches both original WRKJOB displays after restart',
                  observation, outcome['console_after'])


def reconcile_interrupted(observer, connect, check, interrupted, budget_args, marker='LONGJOB'):
    """The disposable operator must explicitly review the interrupted attempt."""
    number = interrupted['NUMBER']
    target = f'JOB({number})'
    with closing(connect()) as operator:
        def current():
            table = operator.call('WRKJOB', target, structured=True)['tables'][0]
            return dict(zip(table['columns'], table['rows'][0]))

        def reserved():
            table = operator.call('L400DSPBUD', *budget_args, structured=True)['tables'][0]
            return table['rows'][0][table['columns'].index('RESERVED_ASMB')]

        check('interrupted SQL attempt retains its class reservation',
              interrupted['STATE'] == interrupted['RESULT'] == 'Interrupted' and reserved() == '64')
        log = operator.call('DSPJOBLOG', target)['message']
        check('operator sees the original PID before reconciling the cancelled worker',
              f'{marker} uid=' in log and f"pid={interrupted['PID']}" in log)
        operator.call('RCVJOB', target, succeeds=False)
        observer.call('RCVJOB', target, 'CONFIRM(*YES)', succeeds=False)
        check('missing confirmation and SQL-bound recovery leave the interruption pending',
              current() == interrupted and reserved() == '64')
        operator.call('RCVJOB', target, 'CONFIRM(*YES)')
        acknowledged = current()
        check('reviewed recovery updates only the result and never requeues the attempt',
              acknowledged, dict(interrupted, RESULT='InterruptedAcknowledged'))
        operator.call('RCVJOB', target, 'CONFIRM(*YES)', succeeds=False)
        check('the interrupted worker cannot be acknowledged twice',
              current() == acknowledged and reserved() == '0')
        return acknowledged


def exercise_long(session, check, connect, admin, outcomes):
    """Opt-in45s host, finite native execution and unchanged per-query limits."""
    def literal(text):
        return "'"+text.replace("'","''")+"'"
    session.call('CRTPF','FILE(QGPL/LONGDB)','FIELDS(ID:INT,VALUE:INT)','KEY(ID)')
    session.write('QGPL/LONGDB',{'ID':'1','VALUE':'0'})
    session.call('ADDPFM','FILE(QGPL/BATCHSRC)','MBR(LONGJOB)','SRCTYPE(C)')
    revision=session.call('L400SRC','OP(READ)','FILE(QGPL/BATCHSRC)','MBR(LONGJOB)',structured=True)['tables'][0]['rows'][0][1]
    source=r'''
#include <stdint.h>
#include <string.h>
#include <stdlib.h>
#include <unistd.h>
#include <stdio.h>
extern uint32_t l400_command_buffer(const unsigned char *,uint32_t);
static int command(const char *s) { return l400_command_buffer((const unsigned char *)s,(uint32_t)strlen(s)); }
int main(int argc,char **argv) {
 if(argc!=2 || getuid()==0 || !getenv("L400_RUNTIME_FD")) return 10;
 if(command("RUNSQL SQL('UPDATE qgpl.longdb SET value=51 WHERE id=1')")) return 11;
 printf("LONGJOB uid=%lu pid=%lu\n",(unsigned long)getuid(),(unsigned long)getpid());fflush(stdout);
 if(!strcmp(argv[1],"COMPLETE")) {
  sleep(33);
  if(command("RUNSQL SQL('UPDATE qgpl.longdb SET value=52 WHERE id=1')")) return 12;
  puts("LONGJOB-COMPLETE");return 0;
 }
 sleep(31);
 if(command("RUNSQL SQL('SELECT pg_sleep(5)')")) return 13;
 if(command("RUNSQL SQL('UPDATE qgpl.longdb SET value=53 WHERE id=1')")) return 14;
 return 0;
}
'''
    session.call('L400SRC','OP(WRITE)','FILE(QGPL/BATCHSRC)','MBR(LONGJOB)',
                 'CONTENT('+literal(source)+')','REVISION('+revision+')')
    session.call('CRTPGM','PGM(QGPL/LONGPG)','SRCFILE(QGPL/BATCHSRC)','SRCMBR(LONGJOB)')
    def row(observer,number):
        table=observer.call('WRKJOB',f'JOB({number})',structured=True)['tables'][0]
        return dict(zip(table['columns'],table['rows'][0]))
    def wait(observer,number,states,seconds=10):
        limit=time.monotonic()+seconds
        while time.monotonic()<limit:
            current=row(observer,number)
            if current['STATE'] in states:return current
            if current['STATE'] in ('Completed','Failed','Ended','Interrupted','Cancelled'):
                break
            time.sleep(.2)
        detail = observer.call('WRKJOB', f'JOB({number})', structured=True)['tables']
        observed = dict(detail[1]['rows']) if len(detail) == 2 else {}
        print('BATCH_LONG_STATE', current['STATE'], current['RESULT'], observed, flush=True)
        raise TimeoutError(f"Long batch expected {states}, observed {current['STATE']} with {current['RESULT']}")
    # Classified long jobs now participate in the existing declared-AS admission budget.
    session.call('L400CRTCLS','CLS(QGPL/LONGCLS)','CPUSEC(1)','MEMMB(64)','TIMEOUT(45)')
    session.call('L400CRTJOBD','JOBD(QGPL/LONGDESC)','CLS(QGPL/LONGCLS)','CURLIB(QGPL)','INLLIBL(QGPL QSYS)')
    budget_args = queue_budget(session)
    from installed_jobs_probe import current_caller
    original = current_caller(session)
    session.call('STRCMTCTL')
    initial = session.call('L400DSPBUD', *budget_args, structured=True)['tables']
    denial = session.call('L400CHGBUD', *budget_args, 'ASMB(128)', 'CONFIRM(*YES)', succeeds=False)
    check('a queue budget cannot be published inside the caller transaction',
          'idle SQL job' in denial['message'])
    session.call('ROLLBACK')
    check('rejected budget preserves the prior limits and reservations',
          session.call('L400DSPBUD', *budget_args, structured=True)['tables'], initial)
    session.call('L400CHGBUD',*budget_args,'ASMB(128)','CONFIRM(*YES)')
    refusal = session.call('SBMJOB','CMD(CALL PGM(QGPL/LONGPG) PARM(COMPLETE))',succeeds=False)
    check('budgeted queue rejects unclassified long job before execution',
          'idle SQL job' not in refusal['message'] and 'budget' in refusal['message'].lower())
    check('budget admission keeps the original SQL job and connection', current_caller(session), original)
    for mode in ['COMPLETE','CANCELSQL']:
        observer=connect();submitter=connect()
        observer.call('RUNSQL',"SQL('UPDATE qgpl.longdb SET value=0 WHERE id=1')")
        number=int(submitter.call('SBMJOB',f"CMD(CALL PGM(QGPL/LONGPG) PARM('{mode}'))",'JOB(LONGJOB)','JOBD(QGPL/LONGDESC)')['message'].split()[1])
        submitter.close()
        active=wait(observer,number,['Running'])
        check(f'{mode} captures its actual PostgreSQL session',active['DATABASE_CONTEXT'],'POSTGRESQL')
        check(f'{mode} captures finite host budget',active['HOST_EXECUTION_SECONDS'],'45')
        check(f'{mode} effective budget independent of client socket',active['EFFECTIVE_EXECUTION_SECONDS'],'45')
        budget=observer.call('L400DSPBUD',*budget_args,structured=True)['tables'][0]
        used=dict(zip(budget['columns'],budget['rows'][0]))
        check(f'{mode} reserves declared class AS in budgeted queue',used['RESERVED_ASMB'],'64')
        limit=time.monotonic()+5
        while '51' not in observer.sql('SELECT value FROM qgpl.longdb WHERE id=1'):
            if time.monotonic()>limit:raise TimeoutError('native first DB effect')
            time.sleep(.5)
        committed=time.monotonic()
        # No busy polling/history expansion. Execution itself is33s/31s+SQL5s.
        time.sleep(30.5)
        table=observer.call('WRKACTJOB',structured=True)['tables'][0]
        matches=[dict(zip(table['columns'],r)) for r in table['rows'] if r[table['columns'].index('NUMBER')]==str(number)]
        check(f'{mode} appears in actual WRKACTJOB beyond30s',len(matches),1)
        active=matches[0]
        check(f'{mode} native worker remains active beyond30s after committed SQL',active['STATE'],'Running')
        check(f'{mode} process identity still current beyond30s',active['PROCESS_OBSERVATION'],'CURRENT')
        print('PASS beyond30s',mode,number,flush=True)
        cancelled=None
        if mode=='CANCELSQL':
            query = sql_observation(active)
            limit=time.monotonic()+5
            while admin(query)!='1':
                if time.monotonic()>limit:raise TimeoutError('bounded batch SQL wait')
                time.sleep(.1)
            started=time.monotonic()
            observer.call('ENDJOB',f'JOB({number})','OPTION(*IMMED)')
            # In-flight service work has no normal local RPC return. A
            # signal, even with database cancellation, is not an Ended receipt.
            final=wait(observer,number,['Interrupted'])
            cancelled=time.monotonic()-started
            check('ENDJOB interrupts native batch and its actual SQL wait promptly',cancelled<2.5)
            verify_worker_gone(active, admin)
            check('actual long batch SQL backend and worker have exited',
                  final['SESSION_ID'] == active['SESSION_ID'] and final['PID'] == active['PID'])
        else:
            final=wait(observer,number,['Completed'])
        elapsed=time.monotonic()-committed
        check(f'{mode} duration actually exceeds30s',elapsed>30)
        read = 'SELECT value FROM qgpl.longdb WHERE id=1'
        snapshot = observer.call('STRSQL', read, structured=True)
        value = snapshot['message']
        expected = [['52' if mode == 'COMPLETE' else '51']]
        check(f'{mode} committed DB state is preserved', snapshot['tables'][0]['rows'], expected)
        check(f'{mode} terminal metrics are not current',final['PROCESS_OBSERVATION'],'NOT_APPLICABLE')
        table=observer.call('WRKACTJOB',structured=True)['tables'][0]
        check(f'{mode} terminal job leaves actual WRKACTJOB',all(r[table['columns'].index('NUMBER')]!=str(number) for r in table['rows']))
        # Keep the original result even if operator review fails. The caller
        # serializes this same list on the failure path.
        record = {'mode': mode, 'job': final, 'elapsed_after_first_commit': elapsed,
                  'cancel_seconds': cancelled, 'database_result': value,
                  'log': observer.call('DSPJOBLOG', f'JOB({number})')['message']}
        outcomes.append(record)
        if mode == 'CANCELSQL':
            record.update(before_review=final, log_before_review=record['log'])
            check('operator cancellation is distinct from an elapsed SQL deadline',
                  record['log'].partition('\n')[0],
                  'CPF0001 Private CALL cancelled before result delivery '
                  '(explicit cancellation requested). Check committed effects. No replay.')
            record['job'] = reconcile_interrupted(observer, connect, check, final, budget_args)
            record['log'] = observer.call('DSPJOBLOG', f'JOB({number})')['message']
            check('operator review retains the original native output exactly once',
                  record['log'].count(f"pid={final['PID']}") == 1
                  and 'InterruptedAcknowledged' in record['log'])
            check('operator reconciliation preserves the single committed database effect',
                  observer.call('STRSQL', read, structured=True)['tables'][0]['rows'], expected)
        budget=observer.call('L400DSPBUD',*budget_args,structured=True)['tables'][0]
        used=dict(zip(budget['columns'],budget['rows'][0]))
        check(f'{mode} releases declared reservation only after completion or operator review',used['RESERVED_ASMB'],'0')
        observer.close()
    return outcomes


def start_shutdown_batch(check,connect):
    observer=connect();submitter=connect()
    observer.call('RUNSQL',"SQL('UPDATE qgpl.longdb SET value=0 WHERE id=1')")
    number=int(submitter.call('SBMJOB',"CMD(CALL PGM(QGPL/LONGPG) PARM('COMPLETE'))",'JOB(SHUTDOWN)','JOBD(QGPL/LONGDESC)')['message'].split()[1])
    submitter.close();limit=time.monotonic()+8
    while time.monotonic()<limit:
        table=observer.call('WRKJOB',f'JOB({number})',structured=True)['tables'][0]
        row=dict(zip(table['columns'],table['rows'][0]))
        if row['STATE']=='Running' and '51' in observer.sql('SELECT value FROM qgpl.longdb WHERE id=1'):
            check('durable batch is active before runtime shutdown',True)
            observer.close();return number
        time.sleep(.5)
    raise TimeoutError('shutdown batch start')


def verify_long_recovery(session,check,outcomes,shutdown_number):
    for outcome in outcomes:
        table=session.call('WRKJOB',f"JOB({outcome['job']['NUMBER']})",structured=True)['tables'][0]
        check(f"long {outcome['mode']} history survives restart without replay",dict(zip(table['columns'],table['rows'][0])),outcome['job'])
        check(f"long {outcome['mode']} log survives restart",session.call('DSPJOBLOG',f"JOB({outcome['job']['NUMBER']})")['message'],outcome['log'])
    table=session.call('WRKJOB',f'JOB({shutdown_number})',structured=True)['tables'][0]
    job=dict(zip(table['columns'],table['rows'][0]))
    check('runtime shutdown interrupts active durable batch',job['STATE'],'Interrupted')
    check('restart retains captured45s budget without adopting new session',job['HOST_EXECUTION_SECONDS'],'45')
    check('interrupted batch cannot appear active after restart',job['PROCESS_OBSERVATION'],'NOT_APPLICABLE')
    return job
