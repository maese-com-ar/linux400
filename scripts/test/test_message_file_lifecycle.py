#!/usr/bin/env python3
"""Existing MSGF1..3 copy/integrity in private synthetic own-UID runtimes."""
import argparse,hashlib,json,os,subprocess
from pathlib import Path
from command_schema import command_schema
from local_runtime_fixture import PrivateRuntime

ATTR='user.l400.message_file'
def attrs(p):return {n:os.getxattr(p,n) for n in os.listxattr(p)}
def snapshot(p):return p.read_bytes(),attrs(p)
def restore_attrs(p,values):
    for n in set(os.listxattr(p))-set(values):os.removexattr(p,n)
    for n,v in values.items():os.setxattr(p,n,v)
def rows(response):
    t=response['tables'][0];return [dict(zip(t['columns'],row)) for row in t['rows']]

def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--bin-dir',type=Path,required=True);parser.add_argument('--evidence',type=Path,required=True)
    args=parser.parse_args()
    if args.evidence.exists():parser.error('Preserve existing evidence')
    b=args.bin_dir.resolve();report={'result':'FAIL','scope':'Original R02/R06/F05 existing MSGF formats1..3 copy/integrity. Only ownUID synthetic runtime roots; owner/grants/corruption changes are labelled fixtures. No real user data, migration/adoption, host/NSS/security/access/credentials/container/install/remote changes. No protectedARM64/full/foreignUID/PG/ISO/Oracle acceptance.','checks':[],'binaries_sha256':{n:hashlib.sha256((b/n).read_bytes()).hexdigest() for n in ['l400-runtime','l400-bootstrap','l400cmd','clc','c400c','libl400.a']}}
    rt=None
    def check(label,condition):
        report['checks'].append({'label':label,'status':'PASS' if condition else 'FAIL'});print(('PASS ' if condition else 'FAIL ')+label,flush=True)
        if not condition:raise AssertionError(label)
    try:
      with PrivateRuntime(b) as rt:
        call=rt.call;root=rt.root/'QGPL'
        def copy(name,target,*extra,success=True):return call('CPYOBJ',f'OBJ(QGPL/{name})','OBJTYPE(*MSGF)',f'TOOBJ(QGPL/{target})',*extra,success=success)
        def integrity(name,*extra,success=True):return call('CHKOBJINT',f'OBJ(QGPL/{name})','OBJTYPE(*MSGF)',*extra,success=success)
        call('CRTMSGQ','MSGQ(QGPL/RESULTS)')
        raw_formats=[b'{ "version": 1, "definitions": [{"id":"APP0001","kind":"*INFO","text":"LEGACYSECRET"}] }',b'{"version":2,"definitions":[{"id":"APP0001","kind":"*INFO","text":"SECRET {1}","parameters":1}]}',b'{"version":3,"definitions":[{"id":"APP0001","kind":"*DIAG","text":"SECRET {1}","parameters":1,"severity":99}]}']
        copies={}
        for i,raw in enumerate(raw_formats):
            name=f'FILE{i}';target=f'COPY{i}';p=root/name
            call('CRTMSGF',f'MSGF(QGPL/{name})',"TEXT('Message catalog α')")
            os.setxattr(p,ATTR,raw) # labelled valid legacy/current fixture, not migration
            call('GRTOBJAUT',f'OBJ(QGPL/{name})','OBJTYPE(*MSGF)','USER(*PUBLIC)','AUT(*USE)')
            before=snapshot(p);info=integrity(name)
            check(f'format{i+1} integrity metadata authorities content with no secret text',info['tables'][0]['columns']==['CHECK','RESULT','DETAIL'] and len(info['tables'][0]['rows'])==3 and all(row[1]=='OK' for row in info['tables'][0]['rows']) and 'SECRET' not in info['message'] and 'catalog α' not in info['message'])
            copy(name,target,'OBJID('+os.getxattr(p,'user.l400.id').decode()+')');q=root/target
            check(f'format{i+1} exact raw bytes whitespace version text and definitions preserved',os.getxattr(q,ATTR)==raw and os.getxattr(q,'user.l400.text')==before[1]['user.l400.text'] and rows(call('DSPMSGD',f'MSGF(QGPL/{target})'))==rows(call('DSPMSGD',f'MSGF(QGPL/{name})')))
            check(f'format{i+1} new ID private grants current owner empty600 carrier',os.getxattr(q,'user.l400.id')!=before[1]['user.l400.id'] and os.getxattr(q,'user.l400.owner_uid')==str(os.getuid()).encode() and os.getxattr(q,'user.l400.auth')==b'*PUBLIC:*EXCLUDE' and q.stat().st_mode&0o7777==0o600 and q.stat().st_size==0 and 'user.l400.toolchain.manifest' not in os.listxattr(q))
            arguments=[] if i==0 else ['ARG1(world)']
            sent=rows(call('SNDPGMMSG','TOMSGQ(QGPL/RESULTS)',f'MSGF(QGPL/{target})','MSGID(APP0001)',f'KEY(MSGF{i})',*arguments))[0]
            received=rows(call('DSPMSG','MSGQ(QGPL/RESULTS)','MSGKEY('+sent['NUMBER']+')'))[0]
            check(f'format{i+1} copied MSGF resolves live template and severity',received['SEV']==('99' if i==2 else '0') and received['TEXT']==('LEGACYSECRET' if i==0 else 'SECRET world'))
            call('ADDMSGD',f'MSGF(QGPL/{target})','MSGID(APP0002)','MSGTYPE(*INFO)','MSG(independent)')
            check(f'format{i+1} add to copy independent source remains exact legacy bytes',len(rows(call('DSPMSGD',f'MSGF(QGPL/{target})')))==2 and snapshot(p)==before and json.loads(os.getxattr(q,ATTR))['version']==3)
            saved=snapshot(q);copy(name,target,success=False);copy(name,f'NO{i}','DATA(*NO)',success=False)
            check(f'format{i+1} collision and DATA NO preserve namespaces and source',snapshot(q)==saved and snapshot(p)==before and not (root/f'NO{i}').exists())
            copies[target]=saved
        check('current metadata unchanged for existing commands',all(os.getxattr(rt.root/'QSYS'/n,'user.l400.cmd.schema') == command_schema() for n in ['CPYOBJ','CHKOBJINT','CRTMSGF']))
        call('CPYOBJ','OBJ(QGPL/FILE0)','TOOBJ(QGPL/ANYCOPY)');call('CHKOBJINT','OBJ(QGPL/ANYCOPY)')
        check('default ALL selection routes MSGF lifecycle',os.getxattr(root/'ANYCOPY',ATTR)==raw_formats[0])
        before=snapshot(root/'FILE0');copy('FILE0','STALE','OBJID(stale)',success=False);integrity('FILE0','OBJID(stale)',success=False);integrity('FILE0','REPAIR(*YES)',success=False)
        check('OBJID and no repair preconditions reject without effects',snapshot(root/'FILE0')==before and not (root/'STALE').exists())
        call('CRTMSGF','MSGF(QGPL/BAD)');bad=root/'BAD';saved_attrs=attrs(bad)
        def corrupt(label):
            before=snapshot(bad);cp=copy('BAD','BADRESULT',success=False);ck=integrity('BAD',success=False)
            check(label,cp['code']!='CPF0000' and ck['code']!='CPF0000' and ck.get('tables',[])==[] and snapshot(bad)==before and not (root/'BADRESULT').exists())
        invalid=[b'',b'not json',b'x'*2001,b'{"version":4,"definitions":[]}',b'{"version":3,"version":3,"definitions":[]}',b'{"version":1,"definitions":[{"id":"APP0001","kind":"*INFO","text":"x","parameters":0}]}',b'{"version":2,"definitions":[{"id":"APP0001","kind":"*INFO","text":"x","severity":0}]}',b'{"version":3,"definitions":[{"id":"APP0001","kind":"*INFO","text":"x","severity":100}]}',b'{"version":3,"definitions":[{"id":"APP0001","kind":"*INFO","text":"no placeholder","parameters":1}]}',b'{"version":3,"definitions":[{"id":"APP0001","kind":"*OTHER","text":"x"}]}',b'{"version":3,"definitions":[{"id":"APP0001","kind":"*INFO","text":"x"},{"id":"APP0001","kind":"*INFO","text":"y"}]}']
        for i,raw in enumerate(invalid):
            os.setxattr(bad,ATTR,raw)
            try:corrupt('synthetic malformed catalog refuses no repair '+str(i))
            finally:restore_attrs(bad,saved_attrs)
        for key,raw in [('user.l400.objattr',b'SRC'),('user.l400.id',b'bad/id'),('user.l400.owner',b''),('user.l400.owner_uid',b'4294967296'),('user.l400.size',b'1'),('user.l400.created',b'0'),('user.l400.changed',b'0'),('user.l400.data.version',b'99'),('user.l400.text',b'x'*257),('user.l400.auth.manifest',b'corrupt'),('user.l400.auth.version',b'99'),('user.l400.auth',b'*PUBLIC:*ALL')]:
            os.setxattr(bad,key,raw)
            try:corrupt('synthetic catalog/authority corruption refuses '+key)
            finally:restore_attrs(bad,saved_attrs)
        os.removexattr(bad,ATTR)
        try:corrupt('missing MSGF payload is not an empty catalog')
        finally:restore_attrs(bad,saved_attrs)
        bad.write_bytes(b'not an empty carrier')
        try:corrupt('unexpected carrier content rejected')
        finally:bad.write_bytes(b'')
        held=rt.directory/'held-bad'
        for kind in ['symlink','hardlink','fifo','directory']:
            bad.rename(held)
            try:
                if kind=='symlink':bad.symlink_to(held)
                elif kind=='hardlink':os.link(held,bad)
                elif kind=='fifo':os.mkfifo(bad)
                else:bad.mkdir();restore_attrs(bad,saved_attrs)
                copy('BAD','UNSAFE',success=False);integrity('BAD',success=False)
                check('synthetic '+kind+' refuses copy and integrity',not (root/'UNSAFE').exists() and held.read_bytes()==b'' and attrs(held)==saved_attrs)
            finally:
                if kind=='directory':bad.rmdir()
                else:bad.unlink()
                held.rename(bad)
        p=root/'FILE0';saved=attrs(p)
        os.setxattr(p,'user.l400.owner',b'SYNTHETICOWNER');os.setxattr(p,'user.l400.owner_uid',b'4294967294')
        try:
            copy('FILE0','USECOPY');integrity('FILE0');call('ADDMSGD','MSGF(QGPL/FILE0)','MSGID(APP9999)','MSGTYPE(*INFO)','MSG(denied)',success=False)
            check('synthetic nonowner public USE can copy and check but not change source',os.getxattr(root/'USECOPY',ATTR)==raw_formats[0] and os.getxattr(p,ATTR)==raw_formats[0])
        finally:restore_attrs(p,saved)
        call('GRTOBJAUT','OBJ(QGPL/FILE0)','OBJTYPE(*MSGF)','USER(*PUBLIC)','AUT(*EXCLUDE)')
        os.setxattr(p,'user.l400.owner',b'SYNTHETICOWNER');os.setxattr(p,'user.l400.owner_uid',b'4294967294')
        try:
            copy('FILE0','DENIED',success=False);integrity('FILE0',success=False)
            check('synthetic revoked USE denies source',not (root/'DENIED').exists())
        finally:restore_attrs(p,saved)
        lib_saved=attrs(root)
        call('GRTOBJAUT','OBJ(QSYS/QGPL)','OBJTYPE(*LIB)','USER(*PUBLIC)','AUT(*USE)');os.setxattr(root,'user.l400.owner',b'SYNTHETICOWNER');os.setxattr(root,'user.l400.owner_uid',b'4294967294')
        try:
            copy('FILE0','LIBDENIED',success=False);integrity('FILE0')
            check('synthetic destination library USE does not grant CHANGE',not (root/'LIBDENIED').exists())
        finally:restore_attrs(root,lib_saved)
        call('CPYOBJ','OBJ(QGPL/FILE1)','OBJTYPE(*MSGF)','TOOBJ(QTEMP/TEMPMSG)');call('CHKOBJINT','OBJ(QTEMP/TEMPMSG)','OBJTYPE(*MSGF)')
        check('session QTEMP copy resolves templates',rows(call('DSPMSGD','MSGF(QTEMP/TEMPMSG)'))==rows(call('DSPMSGD','MSGF(QGPL/FILE1)')))
        rt.compile_member('MSGFCL','PGM\nCPYOBJ OBJ(QGPL/FILE1) OBJTYPE(*MSGF) TOOBJ(QGPL/CLMSGF)\nCHKOBJINT OBJ(QGPL/CLMSGF) OBJTYPE(*MSGF)\nENDPGM\n');call('CALL','PGM(QGPL/MSGFCL)')
        check('compiled CL copies and checks MSGF via service',os.getxattr(root/'CLMSGF',ATTR)==raw_formats[1])
        c='#include <stdio.h>\n#include <string.h>\nextern unsigned int l400_command_buffer(const unsigned char*,unsigned int);\nstatic unsigned int cmd(const char*s){return l400_command_buffer((const unsigned char*)s,strlen(s));}\nint main(void){if(cmd("CPYOBJ OBJ(QGPL/FILE2) OBJTYPE(*MSGF) TOOBJ(QGPL/CMSGF)")||cmd("CHKOBJINT OBJ(QGPL/CMSGF) OBJTYPE(*MSGF)"))return 1;puts("MSGF-COPY-C-OK");return 0;}\n'
        rt.compile_member('MSGFC',c,'C');result=call('CALL','PGM(QGPL/MSGFC)')
        check('actual C command ABI copies and checks MSGF', 'MSGF-COPY-C-OK' in result['message'] and os.getxattr(root/'CMSGF',ATTR)==raw_formats[2])
        cli=subprocess.run([str(b/'l400cmd'),'CPYOBJ','OBJ(QGPL/FILE0)','OBJTYPE(*MSGF)','TOOBJ(QGPL/CLIMSGF)'],env=dict(rt.env,L400_RUNTIME_SOCKET=str(rt.endpoint)),capture_output=True,text=True)
        check('actual terminal command client uses same lifecycle',cli.returncode==0 and os.getxattr(root/'CLIMSGF',ATTR)==raw_formats[0])
        audits=[json.loads(p.read_text()) for p in (rt.root/'.catalog-audit').glob('*.json')]
        check('copy publication retains CPYOBJ caller journal records',sum(x['command']=='CPYOBJ' for x in audits)>=8)
        rt.stop();rt.start()
        for name,saved in copies.items():integrity(name);check(name+' restart preserves exact bytes attributes and ID',snapshot(root/name)==saved)
        report['result']='PASS'
    except BaseException as error:
        report['error']=repr(error);raise
    finally:
        if rt is not None:report['runtime_log']=rt.runtime_log;report['operations']=rt.calls
        args.evidence.parent.mkdir(parents=True,exist_ok=True);args.evidence.write_text(json.dumps(report,indent=2)+'\n')
if __name__=='__main__':main()
