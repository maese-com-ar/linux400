"""Real authorized batch CALL, job-local PostgreSQL and active-job evidence."""
import time


def exercise(session, check, capture=None, completed_capture=None):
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
int main(void) {
 if (!getenv("L400_RUNTIME_FD") || getenv("L400_RUNTIME_SOCKET") || getuid()==0) return 10;
 printf("BATCHDB-NATIVE uid=%lu pid=%lu\n",(unsigned long)getuid(),(unsigned long)getpid());
 fflush(stdout);
 if(command("RUNSQL SQL('UPDATE qgpl.batchdb SET value=41 WHERE id=1')")) return 11;
 if(command("RUNSQL SQL('SELECT pg_sleep(5)')")) return 12;
 if(command("RUNSQL SQL('UPDATE qgpl.batchdb SET value=value+1 WHERE id=1')")) return 13;
 puts("BATCHDB-POSTGRES-OK");
 return 0;
}
'''
    session.call('L400SRC', 'OP(WRITE)', 'FILE(QGPL/BATCHSRC)', 'MBR(BATCHDB)',
                 'CONTENT('+literal(source)+')', 'REVISION('+revision+')')
    session.call('CRTPGM', 'PGM(QGPL/BATCHPG)', 'SRCFILE(QGPL/BATCHSRC)', 'SRCMBR(BATCHDB)')
    started = time.monotonic()
    submitted = session.call('SBMJOB', 'CMD(CALL PGM(QGPL/BATCHPG))', 'JOB(DBDEMO)')
    number = int(submitted['message'].split()[1])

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
    history = None
    while time.monotonic() < deadline:
        history = rows('WRKJOB', f'JOB({number})')[0]
        if history['STATE'] in ('Completed', 'Failed', 'Interrupted', 'Cancelled'):
            break
        time.sleep(.05)
    elapsed = time.monotonic() - started
    check('native PostgreSQL batch completes within unchanged 30s boundary', history['STATE'], 'Completed')
    check('batch finishes before 30 seconds', elapsed < 30)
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
    return {'number': number, 'elapsed_seconds': elapsed, 'active_job': active,
            'console': console, 'completed_job': history, 'job_log': log, 'database_result': table,
            'scope': 'native cloud service integration; not execution inside ISO; CALL limit unchanged'}


def exercise_lifecycle(session, check, connect, outcomes=None):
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
    session.call('L400CRTCLS','CLS(QGPL/SHORTCLS)','CPUSEC(1)','MEMMB(64)','TIMEOUT(1)')
    session.call('L400CRTJOBD','JOBD(QGPL/SHORTJOB)','CLS(QGPL/SHORTCLS)','CURLIB(QGPL)','INLLIBL(QGPL QSYS)')
    if outcomes is None:
        outcomes = []
    for mode, expected in [('deadline','Failed'),('disconnect','Completed'),('end','Ended')]:
        # A dedicated observer stays within the unchanged interactive history bound.
        monitor=connect()
        # A one-second budget includes association and native CALL preparation.
        # It promises cancellation, not completion of the first SQL command.
        # Preserve a known committed baseline here; ENDJOB below separately
        # requires observing the worker's own first commit before termination.
        baseline = '41' if mode == 'deadline' else '0'
        monitor.call('RUNSQL',f"SQL('UPDATE qgpl.batchdb SET value={baseline} WHERE id=1')")
        submitter=connect()
        args=['CMD(CALL PGM(QGPL/BATCHPG))',f'JOB({mode.upper()})']
        if mode=='deadline': args.append('JOBD(QGPL/SHORTJOB)')
        started=time.monotonic()
        number=int(submitter.call('SBMJOB',*args)['message'].split()[1])
        # Every case closes the original submitting session. The job remains durable.
        submitter.close()
        if mode=='end':
            limit=time.monotonic()+10
            while time.monotonic()<limit:
                current=row(number)
                if current['STATE']=='Running' and '41' in monitor.sql('SELECT value FROM qgpl.batchdb WHERE id=1'):
                    break
                time.sleep(.2)
            else: raise TimeoutError('native batch first committed DB effect')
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
        check(f'actual DB batch {mode} terminal state',final['STATE'],expected)
        active=monitor.call('WRKACTJOB',structured=True)['tables'][0]
        check(f'actual DB batch {mode} absent from active jobs',all(r[0]!=str(number) for r in active['rows']))
        check(f'actual DB batch {mode} clears live metrics',final['PROCESS_OBSERVATION']=='NOT_APPLICABLE' and final['CPU_MS'] is None)
        if mode == 'deadline':
            check('one-second captured budget ends the native attempt with explicit elapsed deadline',
                  final['EFFECTIVE_EXECUTION_SECONDS']=='1' and final['RESULT']=='Signal(9)' and
                  'elapsed execution deadline exceeded' in outcome['log'])
            check('one-second cancellation preserves the preexisting committed SQL baseline',result_rows,[[baseline]])
            outcome['worker_first_commit_proved'] = False
        else:
            check(f'actual DB batch {mode} committed effects remain visible',result_rows,[[str(42 if mode=='disconnect' else 41)]])
            outcome['worker_first_commit_proved'] = True
        monitor.close()
    return outcomes


def verify_lifecycle_recovery(session, check, outcomes):
    for outcome in outcomes:
        number=outcome['job']['NUMBER']
        table=session.call('WRKJOB',f'JOB({number})',structured=True)['tables'][0]
        restored=dict(zip(table['columns'],table['rows'][0]))
        check(f"{outcome['mode']} durable terminal history survives runtime restart",restored,outcome['job'])
        check(f"{outcome['mode']} job log survives runtime restart",
              session.call('DSPJOBLOG',f'JOB({number})')['message'],outcome['log'])


def exercise_long(session, check, connect, admin):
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
            time.sleep(.5)
        raise TimeoutError('long batch state')
    # Classified long jobs now participate in the existing declared-AS admission budget.
    session.call('L400CRTCLS','CLS(QGPL/LONGCLS)','CPUSEC(1)','MEMMB(64)','TIMEOUT(45)')
    session.call('L400CRTJOBD','JOBD(QGPL/LONGDESC)','CLS(QGPL/LONGCLS)','CURLIB(QGPL)','INLLIBL(QGPL QSYS)')
    objects=session.call('WRKOBJ','OBJ(QSYS/QBATCH)','OBJTYPE(*JOBQ)',structured=True)['tables'][0]
    queue_id=objects['rows'][0][objects['columns'].index('ID')]
    budget_args=['SCOPE(*JOBQ)','OBJ(QSYS/QBATCH)',f'OBJID({queue_id})']
    session.call('L400CHGBUD',*budget_args,'ASMB(128)','CONFIRM(*YES)')
    session.call('SBMJOB','CMD(CALL PGM(QGPL/LONGPG) PARM(COMPLETE))',succeeds=False)
    check('budgeted queue rejects unclassified long job before execution',True)
    outcomes=[]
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
            query="SELECT count(*) FROM pg_stat_activity WHERE datname='linux400' AND state='active' AND query='SELECT pg_sleep(5)'"
            limit=time.monotonic()+5
            while admin(query)!='1':
                if time.monotonic()>limit:raise TimeoutError('bounded batch SQL wait')
                time.sleep(.1)
            started=time.monotonic()
            observer.call('ENDJOB',f'JOB({number})','OPTION(*IMMED)')
            final=wait(observer,number,['Ended'])
            cancelled=time.monotonic()-started
            check('ENDJOB interrupts native batch and its actual SQL wait promptly',cancelled<2.5)
            limit=time.monotonic()+2
            while admin(query)!='0':
                if time.monotonic()>limit:raise TimeoutError('cancelled SQL backend remains active')
                time.sleep(.1)
            check('actual long batch SQL query cancelled without replay',True)
        else:
            final=wait(observer,number,['Completed'])
        elapsed=time.monotonic()-committed
        check(f'{mode} duration actually exceeds30s',elapsed>30)
        value=observer.sql('SELECT value FROM qgpl.longdb WHERE id=1')
        check(f'{mode} committed DB state is preserved',str(52 if mode=='COMPLETE' else 51) in value)
        check(f'{mode} terminal metrics are not current',final['PROCESS_OBSERVATION'],'NOT_APPLICABLE')
        table=observer.call('WRKACTJOB',structured=True)['tables'][0]
        check(f'{mode} terminal job leaves actual WRKACTJOB',all(r[table['columns'].index('NUMBER')]!=str(number) for r in table['rows']))
        outcomes.append({'mode':mode,'job':final,'elapsed_after_first_commit':elapsed,'cancel_seconds':cancelled,
                         'database_result':value,'log':observer.call('DSPJOBLOG',f'JOB({number})')['message']})
        budget=observer.call('L400DSPBUD',*budget_args,structured=True)['tables'][0]
        used=dict(zip(budget['columns'],budget['rows'][0]))
        check(f'{mode} releases declared reservation only after terminal outcome',used['RESERVED_ASMB'],'0')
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
