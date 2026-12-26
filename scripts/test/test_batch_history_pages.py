#!/usr/bin/env python3
"""Batch command history crosses a sealed page, stays queryable and never replays."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
import time
from command_schema import command_schema, stale_command_schema
from local_runtime_fixture import PrivateRuntime
from runtime_interactive_jobs import log_prompt_matches

C_SOURCE = r'''#include "@HEADER@"
#include <stdio.h>
#include <stdint.h>
#include <string.h>
static int command(const char *s) {
 unsigned code=l400_command_buffer((const unsigned char*)s,(unsigned)strlen(s));
 if(code) { unsigned char msg[512];unsigned n=0;unsigned status=l400_result_message(msg,sizeof(msg),&n);
 fprintf(stderr,"HISTORY_RPC code=%u detail=%.*s\n",code,(!status && n<=sizeof(msg))?(int)n:0,msg); }
 return (int)code;
}
static int field(unsigned row,unsigned col,char *out,unsigned cap) {
 unsigned n=0;int status=l400_result_field(0,row,col,(unsigned char*)out,cap-1,&n);
 if(!status && n<cap)out[n]=0;return status;
}
int main(int argc,char **argv) {
 if(argc>2 && !strcmp(argv[1],"verify")) {
  char cmd[128],seq[32],value[32];snprintf(cmd,sizeof(cmd),"DSPJOBLOG JOB(%s) FROM(1024) MAXENT(2)",argv[2]);
  if(command(cmd))return 20;
  if(field(0,0,seq,sizeof(seq)) || strcmp(seq,"1024"))return 21;
  unsigned n=99;memset(value,90,sizeof(value));
  if(l400_result_field(0,0,4,(unsigned char*)value,sizeof(value),&n)!=1 || n || value[0]!=90)return 22;
  if(field(1,0,seq,sizeof(seq)) || strcmp(seq,"1025"))return 23;
  if(field(1,1,value,sizeof(value)) || strcmp(value,"1024"))return 24;
  if(field(1,4,value,sizeof(value)) || strcmp(value,"CPF0000"))return 25;
  puts("PAGE_RESULT_LINK_OK");return 0;
 }
 for(unsigned i=0;i<520;i++) {
  if(command("DSPLIBL")) { fprintf(stderr,"PAGE_LOOP_FAILED step=%u\n",i+1);return 7; }
 }
 puts("PAGE_LOOP_DONE_520");return 0;
}
'''


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--bin-dir', type=Path, required=True)
    parser.add_argument('--evidence', type=Path, required=True)
    args = parser.parse_args()
    if args.evidence.exists():
        parser.error('Preserve existing evidence')
    report = {'result': 'FAIL', 'scope': 'Actual existing UID/private runtime, C520 nested commands under unchanged default CALL resource/time limits; bounded history pages and queries. Synthetic corrupt/hardlinked files, no physical crash/powerloss/foreignUID/host metrics/proc/permissions/PG/Oracle/ISO/full/ARM64 acceptance.', 'checks': []}
    runtime = None

    def check(label, passed):
        report['checks'].append({'label': label, 'status': 'PASS' if passed else 'FAIL'})
        if not passed:
            raise AssertionError(label)
        print('PASS', label, flush=True)

    try:
        with PrivateRuntime(args.bin_dir) as runtime:
            call = runtime.call
            check('authenticated actual current UID', runtime.session.info['uid'] == os.getuid())
            source = C_SOURCE.replace('@HEADER@', str(Path(__file__).resolve().parents[2] / 'libl400/include/l400_runtime.h'))
            runtime.compile_member('PAGELOOP', source, 'C')
            call('HLDJOBQ', 'JOBQ(QBATCH)')
            number = call('SBMJOB', 'CMD(CALL PGM(QGPL/PAGELOOP))', 'JOB(HISTORYPG)')['message'].split()[1]
            call('RLSJOBQ', 'JOBQ(QBATCH)')
            deadline = time.monotonic() + 40
            while True:
                state = runtime.state()['jobs'][number]
                if state['state'] in ['Completed', 'Failed', 'Interrupted', 'Ended', 'Cancelled']:
                    break
                if time.monotonic() > deadline:
                    raise AssertionError('batch history job did not reach terminal state under existing finite CALL policy')
                time.sleep(.02)
            output_path = runtime.root / '.scheduler/logs' / (number + '.log')
            report['batch_job'] = state
            report['batch_output'] = output_path.read_text() if output_path.exists() else ''
            check('C520 nested commands complete beyond old1024 event limit', state['state'] == 'Completed' and report['batch_output'].count('PAGE_LOOP_DONE_520') == 1)
            header_path = runtime.root / '.scheduler/logs' / (number + '.events.json')
            page_path = runtime.root / '.scheduler/logs' / (number + '.events.page-0000.json')
            header_before = header_path.read_bytes()
            header = json.loads(header_before)
            page_before = page_path.read_bytes()
            check('history2 lazily seals one page with SHA and bounded active header', header['version'] == 2 and len(header['pages']) == 1 and len(header['events']) <= 1024 and hashlib.sha256(page_before).hexdigest() == header['pages'][0]['sha256'])
            first = call('DSPJOBLOG', f'JOB({number})')
            check('bounded page remains within1MiB transport frame', len(json.dumps(first).encode()) < 1024 * 1024)
            rows = first['tables'][0]['rows']
            check('default keeps1024 row legacy page and advertises next sequence', len(rows) == 1024 and rows[0][0] == '1' and rows[-1][0] == '1024' and 'next FROM(1025)' in first['message'])
            tail = call('DSPJOBLOG', f'JOB({number})', 'FROM(1025)', 'MAXENT(128)')
            check('tail page is available without truncating archived history', tail['tables'][0]['rows'][0][0] == '1025' and 'next FROM(' not in tail['message'])
            all_rows = rows + tail['tables'][0]['rows']
            check('all520 DSPLIBL results and outer CALL result remain observed', sum(row[2] == 'DSPLIBL' and row[4] == 'CPF0000' for row in all_rows) == 520 and any(row[2] == 'CALL' and row[3] == '0' and row[4] == 'CPF0000' for row in all_rows))
            cross = call('DSPJOBLOG', f'JOB({number})', 'FROM(1024)', 'MAXENT(2)')['tables'][0]['rows']
            check('intent and result retain request link across physical page boundary', len(cross) == 2 and cross[0][0] == '1024' and cross[0][4] is None and cross[1][0] == '1025' and cross[1][1] == '1024' and cross[1][4] == 'CPF0000')
            selected = call('CALL', 'PGM(QGPL/PAGELOOP)', f"PARM('verify' '{number}')")
            check('native C getters read selected cross-page rows and NULL cache', 'PAGE_RESULT_LINK_OK' in selected['message'])
            runtime.compile_member('PAGECL', f'PGM\nDSPJOBLOG JOB({number}) FROM(1025) MAXENT(128)\nENDPGM\n')
            call('CALL', 'PGM(QGPL/PAGECL)')
            check('compiled CL accepts same bounded DSPJOBLOG parameters', True)
            metadata = runtime.metadata('DSPJOBLOG')
            check('current F4 includes interactive selectors and keeps the 1024-event batch page',
                  os.getxattr(runtime.root / 'QSYS/DSPJOBLOG', 'user.l400.cmd.schema') == command_schema()
                  and log_prompt_matches(metadata))
            explicit = call('DSPJOBLOG', 'TYPE(*BATCH)', f'JOB({number})', 'FROM(1024)', 'MAXENT(2)')
            check('explicit batch scope returns the same intent and result across pages',
                  explicit['tables'][0]['rows'] == cross)
            env = dict(runtime.env, L400_RUNTIME_SOCKET=str(runtime.endpoint))
            env.pop('L400_RUNTIME_FD', None)
            cli = subprocess.run([str(runtime.binaries / 'l400cmd'), 'DSPJOBLOG', f'JOB({number})', 'FROM(1025)', 'MAXENT(2)'], env=env, capture_output=True, text=True, timeout=10)
            check('configured CLI exposes selected event sequence without new rendering path', cli.returncode == 0 and '1025 req=1024' in cli.stdout and 'next FROM(1027)' in cli.stdout)
            empty = call('DSPJOBLOG', f'JOB({number})', 'FROM(999999)', 'MAXENT(1)')
            check('positive sequence past end returns no fabricated rows', empty['tables'][0].get('rows', []) == [])
            for field in ['FROM(0)', 'FROM(18446744073709551616)', 'MAXENT(0)', 'MAXENT(1025)', 'MAXENT(-1)', 'USER(OTHER)']:
                denied = call('DSPJOBLOG', f'JOB({number})', field, success=False)
                check('invalid bounded query rejected: ' + field, not denied.get('tables'))
            check('all selected queries preserve exact job header/page bytes', header_path.read_bytes() == header_before and page_path.read_bytes() == page_before)
            page_path.write_bytes(page_before + b' ')
            bad = call('DSPJOBLOG', f'JOB({number})', 'FROM(1025)', 'MAXENT(1)', success=False)
            check('corrupt off-selected-page digest fails without partial rows', not bad.get('tables') and page_path.read_bytes() == page_before + b' ')
            page_path.write_bytes(page_before)
            alias = runtime.directory / 'synthetic-history-page-link'
            os.link(page_path, alias)
            bad = call('DSPJOBLOG', f'JOB({number})', success=False)
            check('unsafe hardlinked page rejected without changing header', not bad.get('tables') and header_path.read_bytes() == header_before)
            alias.unlink()
            command = runtime.root / 'QSYS/DSPJOBLOG'
            identity = os.getxattr(command, 'user.l400.id')
            with stale_command_schema(command, b'86'):
                bad = call('DSPJOBLOG', f'JOB({number})', success=False)
                check('stale compiled CMD86 rejected without automatic repair', not bad.get('tables') and os.getxattr(command, 'user.l400.cmd.schema') == b'86')
            runtime.stop()
            runtime.start()
            restored = call('DSPJOBLOG', f'JOB({number})', 'FROM(1024)', 'MAXENT(2)')
            check('daemon restart keeps pages/result binding and never replays completed job', restored['tables'][0]['rows'] == cross and runtime.state()['jobs'][number]['state'] == 'Completed' and output_path.read_text().count('PAGE_LOOP_DONE_520') == 1)
            check('query/restart preserve job history bytes and command identity', header_path.read_bytes() == header_before and page_path.read_bytes() == page_before and os.getxattr(command, 'user.l400.id') == identity)
            report['result'] = 'PASS'
    except Exception as error:
        report['error'] = repr(error)
    finally:
        if runtime is not None:
            report['commands'] = runtime.calls
            report['runtime_log'] = runtime.runtime_log[-32768:]
        args.evidence.parent.mkdir(parents=True, exist_ok=True)
        args.evidence.write_text(json.dumps(report, indent=2) + '\n')
    if report['result'] != 'PASS':
        raise SystemExit(report.get('error', 'FAIL'))


if __name__ == '__main__':
    main()
