#!/usr/bin/env python3
"""Authenticated stored runtime status; no host/proc/sysfs metric collection."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
import time
from command_schema import command_schema, stale_command_schema
from local_runtime_fixture import PrivateRuntime

C_SOURCE = r'''#include "@HEADER@"
#include <stdint.h>
#include <stdio.h>
#include <string.h>
extern void l400_wrksyssts(void);
extern uint32_t l400_last_cpf_code(void);
static int command(const char *s) {
 uint32_t code=l400_command_buffer((const unsigned char*)s,(uint32_t)strlen(s));
 if(code) { unsigned char m[1024];uint32_t n=0;uint32_t st=l400_result_message(m,sizeof(m),&n);
 fprintf(stderr,"STATUS_RPC code=%u detail=%.*s\n",code,(st==0 && n<=sizeof(m))?(int)n:0,(char*)m); }
 return (int)code;
}
static int field(unsigned row,unsigned col,char *out,unsigned cap) {
 uint32_t n=0;uint32_t st=l400_result_field(0,row,col,(unsigned char*)out,cap-1,&n);
 if(st==0 && n<cap)out[n]=0;return (int)st;
}
int main(int argc,char **argv) {
 const char *mode=argc>1?argv[1]:"generic";
 if(!strcmp(mode,"failure")) { l400_wrksyssts();unsigned code=l400_last_cpf_code();
 printf("FAIL_CLOSED code=%u\n",code);return code==9898?0:60; }
 if(!strcmp(mode,"wait")) {
 if(command("SNDDTAQ DTAQ(QGPL/STSTART) MSG(ready)"))return 10;
 if(command("RCVDTAQ DTAQ(QGPL/STRELEASE) RCVFMT(*HEX) MAXLEN(1) WAIT(10)"))return 11; }
 if(!strcmp(mode,"ffi")) { l400_wrksyssts();if(l400_last_cpf_code())return 12; }
 else if(command("WRKSYSSTS"))return 13;
 int scope=0,unknown=0;char context[128]="";
 for(unsigned row=0;row<64;row++) {
 char label[128],value[128];int st=field(row,0,label,sizeof(label));if(st==2)break;if(st)return 20;
 if(!strcmp(label,"SCOPE")) { if(field(row,1,value,sizeof(value)) || strcmp(value,"AUTHENTICATED_RUNTIME"))return 21;scope=1; }
 if(!strcmp(label,"CURRENT_CONTEXT")) { if(field(row,1,context,sizeof(context)))return 22; }
 if(!strncmp(label,"HOST_",5)) { memset(value,90,sizeof(value));uint32_t n=99;
 if(l400_result_field(0,row,1,(unsigned char*)value,sizeof(value),&n)!=1 || n!=0 || value[0]!=90)return 23;unknown++; }
 }
 if(!scope || unknown!=4 || !context[0])return 24;
 printf("NATIVE_STATUS context=%s host_unknown=%d\n",context,unknown);return 0;
}
'''

def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--bin-dir',type=Path,required=True)
    parser.add_argument('--evidence',type=Path,required=True)
    args=parser.parse_args()
    if args.evidence.exists():parser.error('Preserve existing evidence')
    report={'result':'FAIL','scope':'Actual existing UID/private authenticated runtime; stored authorized job states and trusted service config only. No host CPU/memory/uptime/proc/sysfs/cgroup probe, foreign UID execution, root/security changes, PG/Oracle, ISO/full/ARM64 or physical restart acceptance. Unconfigured legacy host collector is NOT_EXECUTED.','checks':[]}
    runtime=None
    def check(label,passed):
        report['checks'].append({'label':label,'status':'PASS' if passed else 'FAIL'})
        if not passed:raise AssertionError(label)
        print('PASS',label,flush=True)
    try:
        with PrivateRuntime(args.bin_dir,batch_execution_seconds=41) as runtime:
            call=runtime.call
            def view():
                response=call('WRKSYSSTS')
                values={r[0]:r[1] for r in response['tables'][0]['rows']}
                states={r[0]:int(r[1]) for r in response['tables'][1]['rows']}
                return response,values,states
            def wait(predicate,label):
                until=time.monotonic()+8
                while not predicate():
                    if time.monotonic()>until:raise AssertionError(label)
                    time.sleep(.02)
            check('authenticated current real UID',runtime.session.info['uid']==os.getuid())
            before=(runtime.root/'.scheduler/state.json').read_bytes()
            response,values,states=view()
            check('parameterless native dispatch succeeds with authenticated runtime scope',values['SCOPE']=='AUTHENTICATED_RUNTIME' and response['session']['job_id']==runtime.session.info['job_id'])
            check('batch admission41 and interactive CALL30 remain distinct actual limits',values['BATCH_HOST_EXECUTION_SECONDS']=='41' and values['CURRENT_CALL_ELAPSED_SECONDS']=='30')
            check('empty stored view is scoped and has no fabricated live processes',values['VISIBLE_STORED_JOBS']=='0' and sum(states.values())==0 and 'STORED_STATE' in response['tables'][1]['columns'])
            check('all four unavailable host measurements are explicit SQLNULL values',all(values[k] is None for k in ['HOST_CPU_LOAD','HOST_MEMORY_TOTAL_BYTES','HOST_MEMORY_AVAILABLE_BYTES','HOST_UPTIME_SECONDS']))
            check('status read leaves scheduler bytes unchanged', (runtime.root/'.scheduler/state.json').read_bytes()==before)
            check('parameterless F4 contract and current schema retained',runtime.metadata('WRKSYSSTS')==[] and os.getxattr(runtime.root/'QSYS/WRKSYSSTS','user.l400.cmd.schema') == command_schema())
            for arg in ['SCOPE(*HOST)','PID(1)','USER(*ALL)']:
                bad=call('WRKSYSSTS',arg,success=False)
                check('unsupported parameters rejected before status publication: '+arg,not bad.get('tables'))
            source=C_SOURCE.replace('@HEADER@',str(Path(__file__).resolve().parents[2]/'libl400/include/l400_runtime.h'))
            runtime.compile_member('STATUSC',source,'C')
            runtime.compile_member('STATUSCL','PGM\nWRKSYSSTS\nENDPGM\n')
            for mode in ['generic','ffi']:
                done=call('CALL','PGM(QGPL/STATUSC)',f'PARM({mode})')
                check('C '+mode+' uses same authenticated service and cachedNULL host fields','NATIVE_STATUS context=INTERACTIVE host_unknown=4' in done['message'] and done['session']['job_id']==runtime.session.info['job_id'])
            done=call('CALL','PGM(QGPL/STATUSCL)')
            check('generated CL exported wrapper prints authenticated runtime status','AUTHENTICATED_RUNTIME' in done['message'] and 'MemTotal:' not in done['message'] and 'Carga CPU' not in done['message'])
            env=dict(runtime.env,L400_RUNTIME_SOCKET=str(runtime.endpoint),L400_USER='QSECOFR',L400_RUN_DIR=str(runtime.directory/'forged-status'))
            done=subprocess.run([str(runtime.binaries/'l400cmd'),'WRKSYSSTS'],env=env,capture_output=True,text=True,timeout=10)
            check('configured CLI reads service scope instead of ambient identity/loader or host',done.returncode==0 and 'AUTHENTICATED_RUNTIME' in done.stdout and 'MemTotal:' not in done.stdout)
            call('CRTDTAQ','DTAQ(QGPL/STSTART)');call('CRTDTAQ','DTAQ(QGPL/STRELEASE)')
            call('HLDJOBQ','JOBQ(QBATCH)')
            numbers=[call('SBMJOB','CMD(CALL PGM(QGPL/STATUSC) PARM(wait))',f'JOB(STS{i})')['message'].split()[1] for i in range(2)]
            response,values,states=view()
            check('two held queue submissions are counted as stored Queued only',values['VISIBLE_STORED_JOBS']=='2' and states['Queued']==2 and sum(states.values())==2)
            call('RLSJOBQ','JOBQ(QBATCH)')
            wait(lambda:runtime.state()['jobs'][numbers[0]]['state']=='Running','first stored Running')
            def ready():
                table=call('DSPDTAQ','DTAQ(QGPL/STSTART)')['tables'][0]
                return dict(zip(table['columns'],table['rows'][0]))['COUNT']=='1'
            wait(ready,'event ready')
            before=(runtime.root/'.scheduler/state.json').read_bytes();response,values,states=view()
            check('active finite C and queued peer reported as stored states without process sample',states['Running']==1 and states['Queued']==1 and sum(states.values())==2 and values['CURRENT_CONTEXT']=='INTERACTIVE')
            check('status does not change reservations,dispatch or durable state', (runtime.root/'.scheduler/state.json').read_bytes()==before)
            call('HLDJOBQ','JOBQ(QBATCH)');call('SNDDTAQ','DTAQ(QGPL/STRELEASE)','DATAHEX(01)')
            wait(lambda:runtime.state()['jobs'][numbers[0]]['state']=='Completed','first complete')
            log=(runtime.root/'.scheduler/logs'/(numbers[0]+'.log')).read_text()
            check('batch native status inherits captured service context','NATIVE_STATUS context=BATCH host_unknown=4' in log)
            response,values,states=view()
            check('completed history and pending job remain separate stored counters',states['Completed']==1 and states['Queued']==1 and sum(states.values())==2)
            call('ENDJOB',f'JOB({numbers[1]})','OPTION(*CNTRLD)')
            response,values,states=view()
            check('cancelled pending job is retained as history without replay',states['Completed']==1 and states['Cancelled']==1 and sum(states.values())==2)
            # Direct configured C-wrapper failure: new process with no inherited runtimeFD.
            executable=runtime.directory/'status-direct'
            src=runtime.directory/'status-direct.c';src.write_text(source)
            built=subprocess.run(['cc',str(src),'-I',str(Path(__file__).resolve().parents[2]/'libl400/include'),str(runtime.binaries/'libl400.a'),'-lm','-ldl','-lpthread','-o',str(executable)],env=runtime.env,capture_output=True,text=True,timeout=40)
            check('direct C-wrapper fixture compiles from current cached SDK',built.returncode==0)
            env=dict(runtime.env,L400_RUNTIME_SOCKET=str(runtime.directory/'missing.sock'))
            env.pop('L400_RUNTIME_FD',None)
            done=subprocess.run([str(executable),'failure'],env=env,capture_output=True,text=True,timeout=10)
            report['configured_failure']={'exit':done.returncode,'stdout':done.stdout,'stderr':done.stderr}
            check('configured missing transport preserves9898 and never falls back to legacy host collector',done.returncode==0 and 'FAIL_CLOSED code=9898' in done.stdout and 'MemTotal:' not in done.stdout and 'Carga CPU' not in done.stdout)
            cmd=runtime.root/'QSYS/WRKSYSSTS';identity=os.getxattr(cmd,'user.l400.id')
            with stale_command_schema(cmd, b'85'):
                bad=call('WRKSYSSTS',success=False)
                check('stale compiled command rejected without automatic metadata repair',not bad.get('tables') and os.getxattr(cmd,'user.l400.cmd.schema')==b'85')
            runtime.stop();runtime.start()
            response,values,states=view()
            check('daemon restart retains terminal stored counts without relaunch',states['Completed']==1 and states['Cancelled']==1 and sum(states.values())==2)
            check('status preserves command identity through restart',os.getxattr(cmd,'user.l400.id')==identity)
            check('body labels stored observations and absent host metrics','stored' in response['message'].lower() and 'host' in response['message'].lower())
            report['result']='PASS'
    except Exception as error:report['error']=repr(error)
    finally:
        if runtime is not None:report.update(commands=runtime.calls,runtime_log=runtime.runtime_log[-32768:])
        args.evidence.parent.mkdir(parents=True,exist_ok=True);args.evidence.write_text(json.dumps(report,indent=2)+'\n')
    if report['result']!='PASS':raise SystemExit(report.get('error','FAIL'))
if __name__=='__main__':main()
