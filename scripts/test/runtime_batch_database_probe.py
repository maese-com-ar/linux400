"""Real authorized batch CALL, job-local PostgreSQL and active-job evidence."""
import time


def exercise(session, check, capture=None):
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
    return {'number': number, 'elapsed_seconds': elapsed, 'active_job': active,
            'console': console, 'completed_job': history, 'job_log': log, 'database_result': table,
            'scope': 'native cloud service integration; not execution inside ISO; CALL limit unchanged'}
