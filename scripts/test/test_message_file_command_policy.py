#!/usr/bin/env python3
"""Current MSGF command catalog/USE gates in private own-UID fixtures."""
import argparse,hashlib,json,os,subprocess
from pathlib import Path
from command_schema import command_schema
from local_runtime_fixture import PrivateRuntime

def attrs(p):return {n:os.getxattr(p,n) for n in os.listxattr(p)}
def restore(p,values):
    for n in set(os.listxattr(p))-set(values):os.removexattr(p,n)
    for n,v in values.items():os.setxattr(p,n,v)
def snapshot(root):return {str(p.relative_to(root)):(p.is_dir(),b'' if p.is_dir() else p.read_bytes(),attrs(p)) for p in [root,*sorted(root.rglob('*'))]}

def main():
    parser=argparse.ArgumentParser(description=__doc__);parser.add_argument('--bin-dir',type=Path,required=True);parser.add_argument('--evidence',type=Path,required=True);args=parser.parse_args()
    if args.evidence.exists():parser.error('Preserve existing evidence')
    b=args.bin_dir.resolve();report={'result':'FAIL','scope':'Original R04/F04 and R06/F05 CRTMSGF ADDMSGD DSPMSGD current QSYS command/USE gates. All mutations of command schema/type/owner/grants/paths are synthetic ownUID fixtures. No real users/NSS/host/security/access/credentials/install/containers/remote changes; no ARM64/full/foreignUID/PG/ISO/Oracle qualification.','checks':[],'commands':[],'binaries_sha256':{n:hashlib.sha256((b/n).read_bytes()).hexdigest() for n in ['l400-runtime','l400-bootstrap','l400cmd','clc','c400c','libl400.a']}};rt=None
    def check(label,ok):
        report['checks'].append({'label':label,'status':'PASS' if ok else 'FAIL'});print(('PASS ' if ok else 'FAIL ')+label,flush=True)
        if not ok:raise AssertionError(label)
    def run(argv,env):
        p=subprocess.run(list(map(str,argv)),env=env,capture_output=True,text=True,timeout=25);report['commands'].append({'argv':list(map(str,argv)),'exit':p.returncode,'stdout':p.stdout,'stderr':p.stderr});return p
    try:
      with PrivateRuntime(b) as rt:
        call=rt.call;lib=rt.root/'QGPL';qsys=rt.root/'QSYS'
        call('CRTMSGF','MSGF(QGPL/DEFS)');call('ADDMSGD','MSGF(QGPL/DEFS)','MSGID(APP0001)','MSGTYPE(*INFO)',"MSG('secret {1}')",'PARMS(1)','SEV(30)')
        operations=[('CRTMSGF',['MSGF(QGPL/CREATED)'],lambda x:(lib/'CREATED').is_file()),('ADDMSGD',['MSGF(QGPL/DEFS)','MSGID(APP0002)','MSGTYPE(*INFO)','MSG(added)'],lambda x:len(call('DSPMSGD','MSGF(QGPL/DEFS)')['tables'][0]['rows'])==2),('DSPMSGD',['MSGF(QGPL/DEFS)'],lambda x:len(x['tables'][0]['rows'])==2)]
        def denied(command,arguments,message=None):
            before=snapshot(lib);response=call(command,*arguments,success=False)
            return response['code']=='CPF0001' and response.get('tables',[])==[] and bool(response.get('session')) and snapshot(lib)==before and (message is None or message in response['message'])
        def public(command,authority):
            call('GRTOBJAUT',f'OBJ(QSYS/{command})','OBJTYPE(*CMD)','USER(*PUBLIC)',f'AUT({authority})');p=qsys/command;os.setxattr(p,'user.l400.owner',b'SYNTHETICOWNER');os.setxattr(p,'user.l400.owner_uid',b'4294967294')
        for command,arguments,effect in operations:
            p=qsys/command;saved=attrs(p)
            os.setxattr(p,'user.l400.cmd.schema',b'81')
            try:check(command+' stale schema refuses without repair or MSGF effects',denied(command,arguments,'Command definition differs') and os.getxattr(p,'user.l400.cmd.schema')==b'81')
            finally:restore(p,saved)
            public(command,'*EXCLUDE')
            try:check(command+' synthetic CMD USE exclusion refuses',denied(command,arguments,'unauthorized'))
            finally:restore(p,saved)
            public(command,'*USE')
            try:check(command+' current CMD USE sufficient separately from object rights',effect(call(command,*arguments)))
            finally:restore(p,saved)
        check('all three retain shared command metadata and prompt fields',all(os.getxattr(qsys/n,'user.l400.cmd.schema') == command_schema() and rt.metadata(n) for n,_,_ in operations))
        denied_ops=[('CRTMSGF',['MSGF(QGPL/NEVER)']),('ADDMSGD',['MSGF(QGPL/DEFS)','MSGID(APP0003)','MSGTYPE(*INFO)','MSG(never)']),('DSPMSGD',['MSGF(QGPL/DEFS)'])]
        for command,arguments in denied_ops:
            cmd=qsys/command;saved=attrs(cmd)
            for key,value in [('objtype',b'*PGM'),('cmd.text',b'tampered'),('cmd.authority',b'*ALL'),('cmd.status',b'tampered'),('cmd.params',b'tampered'),('id',b'bad/id')]:
                os.setxattr(cmd,'user.l400.'+key,value)
                try:check(command+' synthetic metadata mismatch '+key+' refuses',denied(command,arguments) and os.getxattr(cmd,'user.l400.'+key)==value)
                finally:restore(cmd,saved)
            os.removexattr(cmd,'user.l400.cmd.schema')
            try:check(command+' missing schema is not adopted',denied(command,arguments) and 'user.l400.cmd.schema' not in os.listxattr(cmd))
            finally:restore(cmd,saved)
            held=rt.directory/('held-'+command)
            for kind in ['symlink','hardlink','fifo','directory','missing']:
                cmd.rename(held)
                try:
                    if kind=='symlink':cmd.symlink_to(held)
                    elif kind=='hardlink':os.link(held,cmd)
                    elif kind=='fifo':os.mkfifo(cmd)
                    elif kind=='directory':cmd.mkdir()
                    check(command+' synthetic '+kind+' refuses promptly without effects',denied(command,arguments))
                finally:
                    if kind=='directory':cmd.rmdir()
                    elif kind!='missing':cmd.unlink()
                    held.rename(cmd)
        saved=attrs(qsys);os.setxattr(qsys,'user.l400.objtype',b'*FILE')
        try:check('QSYS type required for all3 before dispatch',all(denied(c,a) for c,a in denied_ops))
        finally:restore(qsys,saved)
        call('GRTOBJAUT','OBJ(QSYS/QSYS)','OBJTYPE(*LIB)','USER(*PUBLIC)','AUT(*EXCLUDE)');os.setxattr(qsys,'user.l400.owner',b'SYNTHETICOWNER');os.setxattr(qsys,'user.l400.owner_uid',b'4294967294')
        try:check('synthetic QSYS USE revocation denies all3',all(denied(c,a) for c,a in denied_ops))
        finally:restore(qsys,saved)
        held=rt.directory/'held-qsys';qsys.rename(held);qsys.symlink_to(held,target_is_directory=True)
        try:check('symbolic QSYS cannot bypass current MSGF CMD lookup',all(denied(c,a) for c,a in denied_ops))
        finally:qsys.unlink();held.rename(qsys)
        msgf=lib/'DEFS';saved=attrs(msgf);call('GRTOBJAUT','OBJ(QGPL/DEFS)','OBJTYPE(*MSGF)','USER(*PUBLIC)','AUT(*USE)');os.setxattr(msgf,'user.l400.owner',b'SYNTHETICOWNER');os.setxattr(msgf,'user.l400.owner_uid',b'4294967294')
        try:
            check('valid CMD does not replace MSGF CHANGE; USE display remains allowed',denied('ADDMSGD',denied_ops[1][1]) and bool(call('DSPMSGD','MSGF(QGPL/DEFS)')['tables']))
        finally:restore(msgf,saved)
        saved=attrs(lib);call('GRTOBJAUT','OBJ(QSYS/QGPL)','OBJTYPE(*LIB)','USER(*PUBLIC)','AUT(*USE)');os.setxattr(lib,'user.l400.owner',b'SYNTHETICOWNER');os.setxattr(lib,'user.l400.owner_uid',b'4294967294')
        try:check('current CRTMSGF CMD does not grant library CHANGE',denied('CRTMSGF',['MSGF(QGPL/NOLIB)']))
        finally:restore(lib,saved)
        rt.compile_member('MSGGUARD','PGM\nADDMSGD MSGF(QGPL/DEFS) MSGID(APP0003) MSGTYPE(*INFO) MSG(fromcl)\nENDPGM\n')
        c='#include <stdio.h>\nextern unsigned int l400_command_buffer(const unsigned char*,unsigned int);\nint main(void){const unsigned char c[]="ADDMSGD MSGF(QGPL/DEFS) MSGID(APP0004) MSGTYPE(*INFO) MSG(fromc)";puts(l400_command_buffer(c,sizeof(c)-1)?"MSGF-C-DENIED":"MSGF-C-OK");return 0;}\n'
        rt.compile_member('MSGGUARDC',c,'C');cmd=qsys/'ADDMSGD';saved=attrs(cmd);alias=rt.directory/'ADDMSGD';alias.symlink_to(b/'l400cmd');env=dict(rt.env,L400_RUNTIME_SOCKET=str(rt.endpoint));args_cli=['MSGF(QGPL/DEFS)','MSGID(APP0005)','MSGTYPE(*INFO)','MSG(fromcli)'];os.setxattr(cmd,'user.l400.cmd.schema',b'81')
        try:
            before=snapshot(lib);p=run([b/'l400cmd','addmsgd',*args_cli],env)
            check('lowercase CLI shares current CMD gate',p.returncode!=0 and 'Command definition differs' in p.stdout+p.stderr and snapshot(lib)==before)
            p=run([alias,*args_cli],env);check('packaged style alias cannot bypass MSGF CMD gate',p.returncode!=0 and snapshot(lib)==before)
            call('CALL','PGM(QGPL/MSGGUARD)',success=False);check('precompiled CL rechecks current CMD without mutation',snapshot(lib)==before)
            result=call('CALL','PGM(QGPL/MSGGUARDC)');check('actual C command ABI observes denial', 'MSGF-C-DENIED' in result['message'] and snapshot(lib)==before)
            rt.stop();rt.start();check('restart keeps stale CMD without adoption or repair',denied('ADDMSGD',args_cli) and os.getxattr(cmd,'user.l400.cmd.schema')==b'81')
        finally:restore(cmd,saved)
        call('CALL','PGM(QGPL/MSGGUARD)');result=call('CALL','PGM(QGPL/MSGGUARDC)');p=run([alias,*args_cli],env)
        check('explicit fixture restoration restores CL C alias execution',p.returncode==0 and 'MSGF-C-OK' in result['message'] and len(call('DSPMSGD','MSGF(QGPL/DEFS)')['tables'][0]['rows'])==5)
        report['result']='PASS'
    except BaseException as error:report['error']=repr(error);raise
    finally:
        if rt is not None:report['runtime_log']=rt.runtime_log;report['operations']=rt.calls
        args.evidence.parent.mkdir(parents=True,exist_ok=True);args.evidence.write_text(json.dumps(report,indent=2)+'\n')
if __name__=='__main__':main()
