#!/usr/bin/env python3
"""Own history discovery by existing event classes, then exact-session inspection."""
import argparse
import json
import os
from pathlib import Path
import subprocess
import time
from command_schema import command_schema, stale_command_schema
from local_runtime_fixture import PrivateRuntime
from test_runtime_database import Session

C_SOURCE = r'''#include "@HEADER@"
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
static int field(unsigned row,unsigned col,char *out,unsigned cap) {
 unsigned n=0;unsigned st=l400_result_field(0,row,col,(unsigned char*)out,cap-1,&n);
 if(!st && n<cap)out[n]=0;return (int)st;
}
int main(void) {
 const char *s="L400DSPSESSIONLOG SESSION(*ALL) CLASS(*ERROR)";
 if(l400_command_buffer((const unsigned char*)s,(unsigned)strlen(s)))return 10;
 int found=0;
 for(unsigned row=0;row<128;row++) {
  char id[128],cl[128],count[128];int st=field(row,0,id,sizeof(id));
  if(st==2)break;if(st)return 11;
  if(field(row,6,cl,sizeof(cl)) || strcmp(cl,"*ERROR"))return 12;
  if(field(row,7,count,sizeof(count)) || strtoul(count,0,10)==0)return 13;
  if(!strcmp(id,"@SESSION@"))found=1;
 }
 if(!found)return 14;puts("HISTORY_TRIAGE_C");return 0;
}
'''


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--bin-dir', type=Path, required=True)
    parser.add_argument('--evidence', type=Path, required=True)
    args = parser.parse_args()
    if args.evidence.exists():
        parser.error('Preserve existing evidence')
    report = {'result': 'FAIL', 'scope': 'Actual existing UID and private runtime; own classified interactive history discovery, selection and query. Synthetic cold unresolved/OPEN and different stored owner are not process liveness, physical crash, effect receipts or actual foreign UID tests. No host/proc or alternate metrics, new access, root/security change, remote service, PG/Oracle, ISO/full/ARM64 or production.', 'checks': []}
    runtime = None

    def check(label, passed):
        report['checks'].append({'label': label, 'status': 'PASS' if passed else 'FAIL'})
        if not passed:
            raise AssertionError(label)
        print('PASS', label, flush=True)

    try:
        with PrivateRuntime(args.bin_dir) as runtime:
            call = runtime.call

            def inventory(class_='*ALL', *extra, success=True):
                response = call('L400DSPSESSIONLOG', 'SESSION(*ALL)', f'CLASS({class_})', *extra, success=success)
                if not success:
                    return response
                table = response['tables'][0]
                return response, [dict(zip(table['columns'], row)) for row in table.get('rows', [])]

            uid, profile = runtime.session.info['uid'], runtime.session.info['profile']
            check('authenticated actual current UID and NSS profile', uid == os.getuid() and profile == __import__('pwd').getpwuid(uid).pw_name.upper())
            response, rows = inventory('*ERROR')
            check('native filtered discovery accepts existing CLASS and empty matching view', rows == [] and 'CLASS(*ERROR)' in response['message'])
            good = Session(runtime.endpoint)
            good_id = good.info['job_id']
            good.call('DSPCMD', 'CMD(L400DSPSESSIONLOG)', structured=True)
            good.close()
            bad = Session(runtime.endpoint)
            bad_id = bad.info['job_id']
            bad.call('DSPCMD', 'CMD(L400DSPSESSIONLOG)', structured=True)
            failed = bad.call('DSPCMD', 'CMD(NOSUCHCMD)', succeeds=False, structured=True)
            bad.close()
            check('real authenticated peer records a failed command', failed['code'] != 'CPF0000')
            until = time.monotonic() + 5
            while True:
                response, rows = inventory('*ERROR')
                selected = [row for row in rows if row['SESSION'] == bad_id]
                if selected and selected[0]['CLOSURE'] == 'CLOSED':
                    break
                if time.monotonic() > until:
                    raise AssertionError('closed error peer not discoverable')
                time.sleep(.01)
            check('error triage discovers failed peer and omits information-only peer', good_id not in [row['SESSION'] for row in rows] and selected[0]['MATCHES'] == '1')
            check('first six inventory columns retained with explicit CLASS and MATCHES appended', list(selected[0]) == ['SESSION', 'UID', 'PROFILE', 'CLOSURE', 'EVENTS', 'PENDING', 'CLASS', 'MATCHES'] and selected[0]['CLASS'] == '*ERROR')
            check('filtered discovery exposes only current stored UID and profile', all(row['UID'] == str(uid) and row['PROFILE'] == profile for row in rows))
            path = runtime.root / '.interactive-logs' / (bad_id + '.json')
            before = path.read_bytes()
            exact = call('L400DSPSESSIONLOG', f'SESSION({bad_id})', 'CLASS(*ERROR)')
            event_table = exact['tables'][0]
            check('selected discovered ID opens matching classified failure without request replay', len(event_table['rows']) == 1 and event_table['rows'][0][4] == failed['code'] and event_table['rows'][0][2] == 'DSPCMD')
            check('discovery and selection preserve exact closed history bytes', path.read_bytes() == before)
            _, infos = inventory('*INFO')
            check('information triage is distinct and finds both successful peers', {good_id, bad_id}.issubset({row['SESSION'] for row in infos}))
            _, intents = inventory('*INTENT')
            check('resolved intent triage uses same semantics as exact event view', next(row for row in intents if row['SESSION'] == bad_id)['MATCHES'] == '3')
            _, pending = inventory('*PENDING')
            check('current query intent remains pending observation while closed peers are resolved', runtime.session.info['job_id'] in {row['SESSION'] for row in pending} and bad_id not in {row['SESSION'] for row in pending})
            _, empty = inventory('*ERROR', 'FROM(999999)')
            check('positive filtered ordinal past end returns empty', empty == [])
            for fields in [('CLASS', '*SEV00'), ('FROM', '0'), ('USER', 'OTHER')]:
                rejected = inventory(fields[1], success=False) if fields[0] == 'CLASS' else inventory('*ERROR', f'{fields[0]}({fields[1]})', success=False)
                check('invalid filtered contract rejected: ' + str(fields), not rejected.get('tables'))
            metadata = runtime.metadata('L400DSPSESSIONLOG')
            check('current command schema parameter names and permitted CLASS values remain', os.getxattr(runtime.root / 'QSYS/L400DSPSESSIONLOG', 'user.l400.cmd.schema') == command_schema() and [row['PARAMETER'] for row in metadata] == ['SESSION', 'FROM', 'CLASS'] and all(value in metadata[2]['VALUES'] for value in ['*ALL', '*INFO', '*ERROR', '*PENDING', '*INTENT']))
            source = C_SOURCE.replace('@HEADER@', str(Path(__file__).resolve().parents[2] / 'libl400/include/l400_runtime.h')).replace('@SESSION@', bad_id)
            runtime.compile_member('TRIAGEC', source, 'C')
            result = call('CALL', 'PGM(QGPL/TRIAGEC)')
            check('native C discovers error peer using cached class and matching count', 'HISTORY_TRIAGE_C' in result['message'] and result['session']['job_id'] == runtime.session.info['job_id'])
            runtime.compile_member('TRIAGECL', 'PGM\nL400DSPSESSIONLOG SESSION(*ALL) CLASS(*ERROR)\nENDPGM\n')
            call('CALL', 'PGM(QGPL/TRIAGECL)')
            events = call('L400DSPSESSIONLOG', 'CLASS(*INFO)')['tables'][0]['rows']
            check('compiled CL invokes classified discovery in same authenticated nested context', any(row[2] == 'L400DSPSESSIONLOG' and row[3] == '1' and row[4] == 'CPF0000' for row in events))
            env = dict(runtime.env, L400_RUNTIME_SOCKET=str(runtime.endpoint), L400_USER='QSECOFR')
            env.pop('L400_RUNTIME_FD', None)
            cli = subprocess.run([str(runtime.binaries / 'l400cmd'), 'L400DSPSESSIONLOG', 'SESSION(*ALL)', 'CLASS(*ERROR)'], env=env, capture_output=True, text=True, timeout=10)
            check('configured CLI class triage uses authenticated identity despite ambient USER', cli.returncode == 0 and 'CLASS(*ERROR)' in cli.stdout)
            command = runtime.root / 'QSYS/L400DSPSESSIONLOG'
            command_id = os.getxattr(command, 'user.l400.id')
            with stale_command_schema(command, b'85'):
                rejected = inventory('*ERROR', success=False)
                check('filtered discovery rejects stale compiled definition without repair', not rejected.get('tables') and os.getxattr(command, 'user.l400.cmd.schema') == b'85')
            link = runtime.directory / 'synthetic-triage-hardlink'
            os.link(path, link)
            rejected = inventory('*ERROR', success=False)
            check('unsafe historical file fails entire classified view without partial rows', not rejected.get('tables') and path.read_bytes() == before)
            link.unlink()
            runtime.stop()
            good_path = runtime.root / '.interactive-logs' / (good_id + '.json')
            good_before = good_path.read_bytes()
            cold = json.loads(good_before)
            sequence = len(cold['events']) + 1
            cold['events'].append({'sequence': sequence, 'request': sequence, 'command': 'CALL', 'depth': 0, 'code': None, 'reference': None})
            cold['closure'] = None
            good_path.write_text(json.dumps(cold))
            runtime.start()
            response, pending = inventory('*PENDING')
            old = next(row for row in pending if row['SESSION'] == good_id)
            check('synthetic cold unresolved history is discoverable without claiming process liveness', old['MATCHES'] == '1' and old['PENDING'] == '1' and old['CLOSURE'] == 'OPEN' and 'not prove liveness' in response['message'])
            exact = call('L400DSPSESSIONLOG', f'SESSION({good_id})', 'CLASS(*PENDING)')['tables'][0]['rows']
            check('selected unresolved observation remains without inferred outcome or replay', len(exact) == 1 and exact[0][2] == 'CALL' and exact[0][4] is None)
            runtime.stop()
            good_path.write_bytes(good_before)
            foreign = json.loads(before)
            foreign.update(uid=uid + 100000, profile='SYNTHETIC')
            path.write_text(json.dumps(foreign))
            runtime.start()
            _, rows = inventory('*ERROR')
            check('synthetic different stored owner is omitted from filtered discovery', bad_id not in {row['SESSION'] for row in rows})
            denied = call('L400DSPSESSIONLOG', f'SESSION({bad_id})', 'CLASS(*ERROR)', success=False)
            check('exact classified selection cannot bypass omitted historical owner', not denied.get('tables'))
            runtime.stop()
            path.write_bytes(before)
            runtime.start()
            _, rows = inventory('*ERROR')
            check('daemon restart preserves classified failures without changing historical bytes', bad_id in {row['SESSION'] for row in rows} and path.read_bytes() == before)
            _, pending = inventory('*PENDING')
            check('restored resolved fixture no longer qualifies as pending', good_id not in {row['SESSION'] for row in pending})
            check('current compiled command ID survives restart and triage', os.getxattr(command, 'user.l400.id') == command_id)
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
