#!/usr/bin/env python3
"""Discover own durable session observations using the actual UID and private runtime."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
import time
from command_schema import command_schema
from local_runtime_fixture import PrivateRuntime
from test_runtime_database import Session

C_SOURCE = r'''#include "@HEADER@"
#include <string.h>
#include <stdio.h>
int main(void) { const char *s="L400DSPSESSIONLOG SESSION(*ALL)";
unsigned int code=l400_command_buffer((const unsigned char*)s,(unsigned int)strlen(s));
if(code) { unsigned char message[1024]; unsigned int length=0;
unsigned int status=l400_result_message(message,sizeof(message),&length);
fprintf(stderr,"NATIVE_RPC code=%u detail=%.*s\n",code,(status==0 && length<=sizeof(message))?(int)length:0,(const char*)message);return 7; }
puts("D05BZ_PRIVATE_PAYLOAD");return 0; }
'''

def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--bin-dir', type=Path, required=True)
    parser.add_argument('--evidence', type=Path, required=True)
    args = parser.parse_args()
    if args.evidence.exists():
        parser.error('Preserve existing evidence')
    report = {'result':'FAIL','scope':'Actual existing NSS UID, private authenticated runtime, own session discovery and C command observations across close/reconnect/daemon restart. Cold OPEN and different stored UID/profile are synthetic fixture records, not physical crash or real foreign UID execution. No new account/permission, cgroups, PG/Oracle, ARM64, ISO, production or external service.','checks':[]}
    runtime = None
    def check(label, passed):
        report['checks'].append({'label':label,'status':'PASS' if passed else 'FAIL'})
        if not passed:
            raise AssertionError(label)
        print('PASS',label,flush=True)
    try:
        with PrivateRuntime(args.bin_dir) as runtime:
            call = runtime.call
            def inventory(*extra, success=True):
                response = call('L400DSPSESSIONLOG','SESSION(*ALL)',*extra,success=success)
                if not success:
                    return response
                table = response['tables'][0]
                return response,[dict(zip(table['columns'],row)) for row in table['rows']]
            uid,profile = runtime.session.info['uid'],runtime.session.info['profile']
            original_id = runtime.session.info['job_id']
            check('actual authenticated UID and NSS profile',uid==os.getuid() and profile==__import__('pwd').getpwuid(uid).pw_name.upper())
            response,rows = inventory()
            check('first own history is discoverable without a filesystem-supplied ID',len(rows)==1 and rows[0]['SESSION']==original_id and rows[0]['CLOSURE']=='OPEN')
            check('inventory has explicit observation counters and no process columns',list(rows[0])==['SESSION','UID','PROFILE','CLOSURE','EVENTS','PENDING','CLASS','MATCHES'] and 'not prove liveness' in response['message'])
            check('current query intent is pending observation, not a receipt',int(rows[0]['PENDING'])==1 and int(rows[0]['EVENTS'])>=1)
            metadata = runtime.metadata('L400DSPSESSIONLOG')
            check('current schema prompt documents own inventory and fresh row ordinal',os.getxattr(runtime.root/'QSYS/L400DSPSESSIONLOG','user.l400.cmd.schema') == command_schema() and '*ALL' in metadata[0]['VALUES'] and 'row ordinal' in metadata[1]['VALUES'])
            source = C_SOURCE.replace('@HEADER@',str(Path(__file__).resolve().parents[2]/'libl400/include/l400_runtime.h'))
            runtime.compile_member('HISTC',source,'C')
            called = call('CALL','PGM(QGPL/HISTC)')
            check('native C completes in the authenticated interactive job',called['session']['job_id']==original_id and 'D05BZ_PRIVATE_PAYLOAD' in called['message'])
            peer=Session(runtime.endpoint)
            peer_id=peer.info['job_id']
            peer.call('DSPCMD','CMD(L400DSPSESSIONLOG)',structured=True)
            peer.close()
            deadline=time.monotonic()+5
            while True:
                response,rows=inventory()
                matching=[row for row in rows if row['SESSION']==peer_id]
                if matching and matching[0]['CLOSURE']=='CLOSED':
                    break
                if time.monotonic()>deadline:
                    raise AssertionError('own peer history did not close')
                time.sleep(.01)
            check('closed own peer remains discoverable beside current OPEN history',len(rows)==2 and matching[0]['CLOSURE']=='CLOSED')
            check('discovery exposes only current stored UID/profile',all(row['UID']==str(uid) and row['PROFILE']==profile for row in rows))
            events=call('L400DSPSESSIONLOG',f'SESSION({peer_id})')['tables'][0]
            check('selected discovered ID opens the existing event view',any(row[2]=='DSPCMD' for row in events['rows']))
            _,tail=inventory('FROM(2)')
            check('fresh ordinal pagination uses deterministic SESSION order',len(tail)==1 and tail[0]['SESSION']==sorted(row['SESSION'] for row in rows)[1])
            _,empty=inventory('FROM(999999)')
            check('positive ordinal past the end is empty without mutation',empty==[])
            for fields in [('FROM(0)',),('FROM(-1)',),('FROM(18446744073709551616)',),('CLASS(*BOGUS)',),('USER(OTHER)',)]:
                rejected=inventory(*fields,success=False)
                check('invalid inventory contract rejected: '+str(fields),not rejected.get('tables'))
            command=runtime.root/'QSYS/L400DSPSESSIONLOG'
            command_id=os.getxattr(command,'user.l400.id')
            os.setxattr(command,'user.l400.cmd.schema',b'85')
            rejected=inventory(success=False)
            check('inventory rejects stale compiled CMD without silently repairing',not rejected.get('tables') and os.getxattr(command,'user.l400.cmd.schema')==b'85')
            runtime.stop()
            subprocess.run([str(runtime.binaries/'l400-bootstrap'),'--root',str(runtime.root),'--quiet'],env=runtime.env,capture_output=True,check=True)
            runtime.start()
            check('explicit bootstrap upgrades metadata preserving command identity',os.getxattr(command,'user.l400.cmd.schema') == command_schema() and os.getxattr(command,'user.l400.id')==command_id)
            response,rows=inventory()
            candidates=[row['SESSION'] for row in rows if row['CLOSURE']=='CLOSED']
            selected=None
            for ident in candidates:
                view=call('L400DSPSESSIONLOG',f'SESSION({ident})')
                if any(row[2]=='CALL' for row in view['tables'][0]['rows']):
                    selected=ident;events=view;break
            check('after reconnect discover and select native history entirely through commands',selected==original_id)
            check('nested native command observations retain depth and resolved CPF',any(row[2]=='L400DSPSESSIONLOG' and row[3]=='1' and row[4]=='CPF0000' for row in events['tables'][0]['rows']))
            check('durable command observations do not store C payload', 'D05BZ_PRIVATE_PAYLOAD' not in json.dumps(events))
            path=runtime.root/'.interactive-logs'/(selected+'.json')
            before=path.read_bytes()
            call('L400DSPSESSIONLOG',f'SESSION({selected})','CLASS(*ERROR)')
            check('historical read preserves exact closed header bytes',path.read_bytes()==before)
            runtime.stop()
            cold=json.loads(path.read_text());cold['closure']=None;path.write_text(json.dumps(cold))
            runtime.start()
            response,rows=inventory()
            check('cold synthetic OPEN stays observation and never becomes RUNNING',next(row for row in rows if row['SESSION']==selected)['CLOSURE']=='OPEN' and 'not prove liveness' in response['message'] and not any('PID' in row for row in rows))
            check('restart preserves original C observations without replay',any(row[2]=='CALL' for row in call('L400DSPSESSIONLOG',f'SESSION({selected})')['tables'][0]['rows']))
            runtime.stop()
            foreign=dict(cold,uid=uid+100000,profile='SYNTHETIC')
            path.write_text(json.dumps(foreign))
            runtime.start()
            _,rows=inventory()
            check('synthetic different stored owner is omitted, not treated as another real UID test',selected not in [row['SESSION'] for row in rows])
            rejected=call('L400DSPSESSIONLOG',f'SESSION({selected})',success=False)
            check('omitted ID cannot bypass exact historical owner boundary',not rejected.get('tables'))
            runtime.stop();path.write_bytes(before);runtime.start()
            link=runtime.directory/'history-hardlink'
            os.link(path,link)
            rejected=inventory(success=False)
            check('unsafe hardlinked history fails closed without partial rows',not rejected.get('tables') and path.read_bytes()==before)
            link.unlink()
            response,rows=inventory()
            check('explicit fresh query works after removing only its synthetic extra link',selected in [row['SESSION'] for row in rows])
            report['result']='PASS'
    except Exception as error:
        report['error']=repr(error)
    finally:
        if runtime is not None:
            report['commands']=runtime.calls
            report['runtime_log']=runtime.runtime_log[-32768:]
        args.evidence.parent.mkdir(parents=True,exist_ok=True)
        args.evidence.write_text(json.dumps(report,indent=2)+'\n')
    if report['result']!='PASS':
        raise SystemExit(report.get('error','FAIL'))

if __name__=='__main__':
    main()
