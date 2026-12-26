#!/usr/bin/env python3
"""Known pre-effect batch history refusal preserves outer result and other jobs."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
import time
from command_schema import command_schema
from local_runtime_fixture import PrivateRuntime
from runtime_interactive_jobs import log_prompt_matches

SOURCE = r'''#define _DEFAULT_SOURCE
#include "@HEADER@"
#include <stdio.h>
#include <unistd.h>
#include <string.h>
static unsigned command(const char *text) {
 unsigned code=l400_command_buffer((const unsigned char*)text,(unsigned)strlen(text));
 if(code) { unsigned char b[512]; unsigned n=0; unsigned s=l400_result_message(b,sizeof(b),&n);
 fprintf(stderr,"HISTORY_RPC=%u %.*s\n",code,(!s&&n<=sizeof(b))?(int)n:0,b); }
 return code;
}
int main(int argc,char **argv) {
 if(argc!=3)return 30;
 FILE *f=fopen(argv[1],"w");if(!f)return 31;fputs("CHILD_READY",f);fclose(f);
 for(unsigned i=0;access(argv[2],F_OK);i++) {if(i>=10000)return 32;usleep(1000);}
 if(command("DSPLIBL"))return 33;
 puts("LAST_PAIR_OK");
 unsigned code=command("CRTLIB LIB(NOEFFECT)");
 if(code!=9898)return 34;
 puts("QUOTA_REFUSED_9898");return 7;
}
'''
NEXT = r'''#include "@HEADER@"
#include <stdio.h>
#include <string.h>
int main(void) {
 const char *s="DSPJOBLOG JOB(1) FROM(16382) MAXENT(3)";
 if(l400_command_buffer((const unsigned char*)s,(unsigned)strlen(s)))return 40;
 unsigned char b[32];unsigned n=0;
 if(l400_result_field(0,2,0,b,sizeof(b),&n)||n!=5||memcmp(b,"16384",5))return 41;
 if(l400_result_field(0,2,1,b,sizeof(b),&n)||n!=1||b[0]!='1')return 42;
 if(l400_result_field(0,2,4,b,sizeof(b),&n)||n!=7||memcmp(b,"CPF0001",7))return 43;
 memset(b,90,sizeof(b));n=99;
 if(l400_result_field(0,0,4,b,sizeof(b),&n)!=1||n||b[0]!=90)return 44;
 puts("NEXT_HISTORY_OK");return 0;
}
'''


def private_write(path, data):
    fd = os.open(path, os.O_WRONLY | os.O_CREAT | os.O_EXCL | os.O_NOFOLLOW, 0o600)
    with os.fdopen(fd, 'wb') as stream:
        stream.write(data)
        stream.flush()
        os.fsync(stream.fileno())


def seed(runtime, number):
    directory = runtime.root / '.scheduler/logs'
    header = directory / (number + '.events.json')
    original = json.loads(header.read_bytes())
    assert original['version'] == 1 and len(original['events']) == 1
    assert original['events'][0] == dict(sequence=1, request=1, command='CALL', depth=0, code=None, reference=None)
    events = original['events'][:]
    for index in range(8190):
        request = 2 * index + 2
        event = dict(sequence=request, request=request, command='DSPLIBL', depth=1, code=None, reference=None)
        events.append(event)
        events.append(dict(event, sequence=request + 1, code='CPF0000'))
    pages = []
    paths = []
    for index in range(15):
        payload = json.dumps(dict(version=1, job=int(number), session=original['session'], number=index, events=events[index * 1024:(index + 1) * 1024]), separators=(',', ':')).encode()
        path = directory / f'{number}.events.page-{index:04}.json'
        private_write(path, payload)
        paths.append(path)
        pages.append({'sha256': hashlib.sha256(payload).hexdigest()})
    original.update(version=2, events=events[15 * 1024:], pages=pages)
    temporary = directory / 'synthetic-near-quota.tmp'
    private_write(temporary, json.dumps(original, separators=(',', ':')).encode())
    os.replace(temporary, header)
    return header, paths


def wait_for(predicate, description, seconds=40):
    end = time.monotonic() + seconds
    while True:
        value = predicate()
        if value:
            return value
        if time.monotonic() >= end:
            raise AssertionError(description)
        time.sleep(.01)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--bin-dir', type=Path, required=True)
    parser.add_argument('--evidence', type=Path, required=True)
    args = parser.parse_args()
    if args.evidence.exists():
        parser.error('Preserve existing evidence')
    report = {'result': 'FAIL', 'checks': [], 'cases': [], 'scope': 'Actual current UID/private runtime and real C RPCs, unchanged default CALL limits. Explicit synthetic valid history places a paused owned fixture at the existing16k quota;8190 seeded pairs are synthetic, not actual executed commands. A separate corrupt page must retain the uncertainty barrier. No host probes/proc/permissions/foreignUID/PG/Oracle/ISO/full/powerloss acceptance.'}
    header_source = str(Path(__file__).resolve().parents[2] / 'libl400/include/l400_runtime.h')

    def check(label, value):
        report['checks'].append({'label': label, 'status': 'PASS' if value else 'FAIL'})
        if not value:
            raise AssertionError(label)
        print('PASS', label, flush=True)

    try:
        for corrupt in [False, True]:
            with PrivateRuntime(args.bin_dir) as runtime:
                case = {'kind': 'corrupt_page' if corrupt else 'known_quota', 'synthetic_resolved_pairs': 8190}
                report['cases'].append(case)
                try:
                    check(case['kind'] + ' authenticated existing UID', runtime.session.info['uid'] == os.getuid())
                    runtime.compile_member('QUOTAC', SOURCE.replace('@HEADER@', header_source), 'C')
                    runtime.compile_member('NEXTC', NEXT.replace('@HEADER@', header_source), 'C')
                    runtime.call('HLDJOBQ', 'JOBQ(QBATCH)')
                    marker, gate = runtime.directory / 'child-ready', runtime.directory / 'parent-ready'
                    command = f"CMD(CALL PGM(QGPL/QUOTAC) PARM('{marker}' '{gate}'))"
                    number = runtime.call('SBMJOB', command, 'JOB(QUOTAONE)')['message'].split()[1]
                    next_number = runtime.call('SBMJOB', 'CMD(CALL PGM(QGPL/NEXTC))', 'JOB(NEXTONE)')['message'].split()[1]
                    check(case['kind'] + ' both jobs queued under existing single slot', runtime.state()['jobs'][number]['state'] == 'Queued' and runtime.state()['jobs'][next_number]['state'] == 'Queued')
                    runtime.call('RLSJOBQ', 'JOBQ(QBATCH)')
                    wait_for(marker.exists, 'owned native child marker', 10)
                    check(case['kind'] + ' barrier follows actual durable CALL intent', runtime.state()['jobs'][number]['state'] == 'Running' and runtime.state()['jobs'][next_number]['state'] == 'Queued')
                    header, paths = seed(runtime, number)
                    page_bytes = paths[0].read_bytes()
                    page_hashes = {p.name: hashlib.sha256(p.read_bytes()).hexdigest() for p in paths}
                    before_header = header.read_bytes()
                    if corrupt:
                        paths[0].write_bytes(page_bytes + b' ')
                    private_write(gate, b'continue')
                    terminal = {'Completed', 'Failed', 'Interrupted', 'Ended', 'Cancelled'}
                    wait_for(lambda: runtime.state()['jobs'][number]['state'] in terminal, 'first native job terminal')
                    state = runtime.state()
                    log = runtime.root / f'.scheduler/logs/{number}.log'
                    case.update(job=state['jobs'][number], next_job=state['jobs'][next_number], output=log.read_text() if log.exists() else '', header_version=json.loads(header.read_bytes())['version'])
                    if corrupt:
                        check('corrupt history remains Interrupted and uncertain', state['jobs'][number]['state'] == 'Interrupted' and 'uncertain' in case['output'])
                        check('corrupt history blocks pending job without starting it', state['jobs'][next_number]['state'] == 'Queued' and not (runtime.root / f'.scheduler/logs/{next_number}.log').exists())
                        check('corrupt page preserved without repair or partial history commit', paths[0].read_bytes() == page_bytes + b' ' and header.read_bytes() == before_header)
                        check('no forbidden effect or successful last pair after corrupt intent', not (runtime.root / 'NOEFFECT').exists() and 'LAST_PAIR_OK' not in case['output'])
                    else:
                        check('known quota settles Failed Exit7 instead of Interrupted', state['jobs'][number]['state'] == 'Failed' and state['jobs'][number]['result'] == {'Exit': 7})
                        check('last permitted pair executes and following effect is refused', 'LAST_PAIR_OK' in case['output'] and 'QUOTA_REFUSED_9898' in case['output'] and 'capacity reached' in case['output'] and not (runtime.root / 'NOEFFECT').exists())
                        wait_for(lambda: runtime.state()['jobs'][next_number]['state'] in terminal, 'next native job terminal')
                        state = runtime.state()
                        next_output = (runtime.root / f'.scheduler/logs/{next_number}.log').read_text()
                        case.update(next_job=state['jobs'][next_number], next_output=next_output)
                        check('next actual C job and getters complete without recovery acknowledgement', state['jobs'][next_number]['state'] == 'Completed' and next_output.count('NEXT_HISTORY_OK') == 1)
                        tail = runtime.call('DSPJOBLOG', f'JOB({number})', 'FROM(16382)', 'MAXENT(3)')['tables'][0]['rows']
                        check('last pair and reserved outer result retain exact request links', tail == [['16382','16382','DSPLIBL','1',None,None],['16383','16382','DSPLIBL','1','CPF0000',None],['16384','1','CALL','0','CPF0001',None]])
                        check('all immutable committed pages remain byte-identical', all(hashlib.sha256(p.read_bytes()).hexdigest() == page_hashes[p.name] for p in paths))
                        final_header = json.loads(header.read_bytes())
                        check('absolute quota remains16x1024 without rejected command intent', len(final_header['pages']) == 15 and len(final_header['events']) == 1024 and all(e['command'] != 'CRTLIB' for e in final_header['events']))
                        metadata = runtime.metadata('DSPJOBLOG')
                        check('current job log prompt preserves batch defaults and interactive selectors',
                              os.getxattr(runtime.root / 'QSYS/DSPJOBLOG', 'user.l400.cmd.schema') == command_schema()
                              and log_prompt_matches(metadata))
                        explicit = runtime.call('DSPJOBLOG', 'TYPE(*BATCH)', f'JOB({number})',
                                                'FROM(16382)', 'MAXENT(3)')
                        check('explicit batch scope returns the same final page at quota',
                              explicit['tables'][0]['rows'] == tail)
                        env = dict(runtime.env, L400_RUNTIME_SOCKET=str(runtime.endpoint))
                        env.pop('L400_RUNTIME_FD', None)
                        cli = subprocess.run([str(runtime.binaries / 'l400cmd'), 'DSPJOBLOG', f'JOB({number})', 'FROM(16384)', 'MAXENT(1)'], env=env, capture_output=True, text=True, timeout=10)
                        check('configured CLI shows terminal CPF result', cli.returncode == 0 and '16384 req=1 depth=0 CALL CPF0001' in cli.stdout)
                        final_bytes = header.read_bytes()
                        runtime.stop()
                        runtime.start()
                        restored = runtime.call('DSPJOBLOG', f'JOB({number})', 'FROM(16382)', 'MAXENT(3)')['tables'][0]['rows']
                        check('restart retains terminal records without replay or RCVJOB', restored == tail and runtime.state()['jobs'][number]['state'] == 'Failed' and runtime.state()['jobs'][next_number]['state'] == 'Completed' and header.read_bytes() == final_bytes and log.read_text().count('LAST_PAIR_OK') == 1)
                finally:
                    runtime.stop()
                    case['commands'] = runtime.calls
                    case['runtime_log'] = runtime.runtime_log[-32768:]
        report['result'] = 'PASS'
    except Exception as error:
        report['error'] = repr(error)
    args.evidence.parent.mkdir(parents=True, exist_ok=True)
    args.evidence.write_text(json.dumps(report, indent=2) + '\n')
    if report['result'] != 'PASS':
        raise SystemExit(report.get('error', 'FAIL'))


if __name__ == '__main__':
    main()
