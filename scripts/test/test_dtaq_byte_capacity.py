#!/usr/bin/env python3
"""Aggregate live-payload byte capacity in isolated authenticated sled fixtures."""
import argparse
from concurrent.futures import ThreadPoolExecutor
import copy
import hashlib
import json
import os
from pathlib import Path
import shlex
import shutil
import struct
import subprocess
from command_schema import command_schema
from local_runtime_fixture import PrivateRuntime
from test_dtaq_capacity import attrs, restore_attrs
from test_runtime_database import Session

ATTR = 'user.l400.dtaq.maxbytes'
COUNT = 'user.l400.dtaq.maxentries'


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('--bin-dir', type=Path, required=True)
    p.add_argument('--cobol-toolchain-root', type=Path)
    p.add_argument('--evidence', type=Path, required=True)
    args = p.parse_args()
    if args.evidence.exists():
        p.error('Preserve existing evidence')
    b = args.bin_dir.resolve()
    report = {'result':'FAIL','scope':'MAXBYTES shared live-payload bytes within existing sled FIFO1/keyed2, explicit MAXENTRIES bounds observation. Actual private own-UID runtime/CLI/alias/C/CL/cachedCOBOL/concurrency/TUI/restart/cold same-domain backup only; no physical/global/per-profile quota, IBM SIZE equivalence, user data/migration, host/NSS/security/access/credentials/containers or full/ARM64/PG/ISO/Oracle qualification.','checks':[],'operations':[]}
    rt = None

    def check(label, ok):
        report['checks'].append({'label':label,'status':'PASS' if ok else 'FAIL'})
        print(('PASS ' if ok else 'FAIL ')+label,flush=True)
        if not ok:
            raise AssertionError(label)

    def run(argv, env):
        done = subprocess.run(list(map(str,argv)),env=env,text=True,capture_output=True,timeout=35)
        report['operations'].append({'argv':list(map(str,argv)),'exit':done.returncode,'stdout':done.stdout,'stderr':done.stderr})
        return done

    def row(response):
        t=response['tables'][0]
        return dict(zip(t['columns'],t['rows'][0]))

    try:
        with PrivateRuntime(b) as rt:
            call=rt.call;lib=rt.root/'QGPL'
            (rt.root/'.dtaq-entry-limit-fixture').write_bytes(b'private own-UID entry limit fixture')
            params=rt.metadata('CRTDTAQ');declared=[x for x in params if x['PARAMETER']=='MAXBYTES']
            check('current schema exposes optional INT byte budget without a default',len(declared)==1 and declared[0]['TYPE']=='INT' and declared[0]['DEFAULT']=='' and declared[0]['REQUIRED']=='false' and os.getxattr(rt.root/'QSYS/CRTDTAQ','user.l400.cmd.schema') == command_schema())
            check('shared prompt preserves explicit bytes and omits absent bytes','MAXBYTES(5)' in rt.prompted('CRTDTAQ',DTAQ='QGPL/FIFO',MAXENTRIES=3,MAXBYTES=5) and not any(x.startswith('MAXBYTES(') for x in rt.prompted('CRTDTAQ',DTAQ='QGPL/OLD')))
            for value in ['0','-1','8388609','18446744073709551616','x','1.5',"''"]:
                call('CRTDTAQ','DTAQ(QGPL/BAD)','MAXENTRIES(3)',f'MAXBYTES({value})',success=False)
                check('invalid byte budget leaves no object '+value,not (lib/'BAD').exists())
            for extra in [[],['MAXENTRIES(0)'],['MAXENTRIES(4097)'],['MAXENTRIES(3)','MAXLEN(0)'],['MAXENTRIES(3)','MAXBYTES(2)']]:
                call('CRTDTAQ','DTAQ(QGPL/BAD)','MAXBYTES(5)',*extra,success=False)
                check('missing count or invalid combined limits create no object '+repr(extra),not (lib/'BAD').exists())

            def view(name='FIFO',*extra):
                return call('DSPDTAQ',f'DTAQ(QGPL/{name})',*extra)
            def count(name='FIFO',*extra):
                return int(row(view(name,*extra))['COUNT'])
            def send(name,value,*extra,success=True):
                return call('SNDDTAQ',f'DTAQ(QGPL/{name})',"DATAHEX('"+value+"')",*extra,success=success)
            def receive(name='FIFO',*extra,success=True):
                return call('RCVDTAQ',f'DTAQ(QGPL/{name})','RCVFMT(*HEX)',*extra,success=success)
            def drain():
                while count():
                    receive('FIFO','MAXLEN(4)')

            for name,extra in [('FIFO',[]),('KEYED',['SEQ(*KEYED)','KEYLEN(2)'])]:
                call('CRTDTAQ',f'DTAQ(QGPL/{name})','MAXLEN(4)','MAXENTRIES(3)','MAXBYTES(5)',*extra)
                check(name+' persists canonical paired capacity without changing data format',os.getxattr(lib/name,ATTR)==b'5' and os.getxattr(lib/name,COUNT)==b'3' and os.getxattr(lib/name,'user.l400.data.version')==(b'2' if extra else b'1') and row(view(name))['MAX_BYTES']=='5')
            call('CRTDTAQ','DTAQ(QGPL/OLD)','MAXLEN(4)','MAXENTRIES(3)')
            for _ in range(3):send('OLD','010203')
            check('count-only legacy accepts nine live bytes and is never adopted',count('OLD')==3 and ATTR not in attrs(lib/'OLD') and 'MAX_BYTES' not in row(view('OLD')))
            call('CRTDTAQ','DTAQ(QGPL/MAXIMUM)','MAXENTRIES(4096)','MAXBYTES(8388608)','MAXLEN(64512)')
            check('maximum product byte budget remains distinct from count and entry length',row(view('MAXIMUM'))['MAX_BYTES']=='8388608' and row(view('MAXIMUM'))['MAX_ENTRIES']=='4096' and row(view('MAXIMUM'))['MAX_ENTRY_LENGTH']=='64512')
            send('FIFO','00ff8001');before=view()
            send('FIFO','aabb',success=False)
            call('SNDDTAQ','DTAQ(QGPL/FIFO)',"MSG('é')",success=False)
            check('aggregate budget rejects binary or UTF8 payloads before effect while a count slot remains',view()==before and count()==1)
            receive('FIFO','MAXLEN(3)',success=False)
            receive('FIFO','MAXLEN(4)','OBJID(stale)',success=False)
            send('FIFO','aabb',success=False)
            check('failed receive capacity and identity cannot release bytes',view()==before)
            send('FIFO','aa');send('FIFO','')
            records=view()['tables'][1]['rows']
            check('exact byte boundary accepts one byte and empty FIFO only uses count',len(records)==3 and sum(int(x[1]) for x in records)==5 and int(records[1][0])==int(records[0][0])+1)
            send('FIFO','',success=False)
            check('explicit entry cap bounds empty messages even with zero added bytes',count()==3)
            check('successful consume releases only its actual payload bytes',row(receive('FIFO','MAXLEN(4)'))['DATA_HEX']=='00ff8001')
            send('FIFO','01020304')
            check('freed bytes permit exact refill without allocating rejected IDs',int(view()['tables'][1]['rows'][-1][0])==int(records[-1][0])+1)
            drain()
            for key,value in [('0001','00ff8001'),('0002','aa')]:send('KEYED',value,f'KEYHEX({key})')
            send('KEYED','bb','KEYHEX(0003)',success=False)
            check('payload byte budget is shared across keys while COUNT remains selected',count('KEYED','KEYHEX(0001)')==1 and count('KEYED','KEYHEX(0002)')==1 and count('KEYED')==0 and row(view('KEYED'))['MAX_BYTES']=='5')
            before=view('KEYED','KEYHEX(0001)')
            receive('KEYED','KEYHEX(0001)','MAXLEN(4)','PEEK(*YES)')
            receive('KEYED','KEYHEX(0001)','MAXLEN(3)',success=False)
            send('KEYED','bb','KEYHEX(0003)',success=False)
            check('peek and failed keyed receive preserve byte usage and selected head',view('KEYED','KEYHEX(0001)')==before)
            receive('KEYED','KEYHEX(0001)','MAXLEN(4)');send('KEYED','bbbb','KEYHEX(0003)')
            check('one key consumption releases bytes available to another key',[row(receive('KEYED','KEYHEX(0000)','KEYORDER(GE)','MAXLEN(4)'))['DATA_HEX'] for _ in range(2)]==['aa','bbbb'])
            key='42'*256
            call('CRTDTAQ','DTAQ(QGPL/LONGKEY)','SEQ(*KEYED)','KEYLEN(256)','MAXENTRIES(2)','MAXBYTES(1)')
            send('LONGKEY','ff',f'KEYHEX({key})')
            send('LONGKEY','00',f'KEYHEX({key})',success=False)
            check('256 key bytes do not consume the one-byte payload budget',count('LONGKEY',f'KEYHEX({key})')==1 and row(receive('LONGKEY',f'KEYHEX({key})','PEEK(*YES)','MAXLEN(1)'))['DATA_HEX']=='ff')
            send('FIFO','00ff8001');send('FIFO','aa')
            for raw in [b'0',b'8388609',b'05',b'+5',b' 5',b'5 ',b'\xff',b'4']:
                os.setxattr(lib/'FIFO',ATTR,raw)
                try:
                    call('DSPDTAQ','DTAQ(QGPL/FIFO)',success=False);send('FIFO','01',success=False);receive('FIFO','MAXLEN(4)',success=False)
                    check('corrupt or overbudget definition refuses without repair '+repr(raw),os.getxattr(lib/'FIFO',ATTR)==raw)
                finally:os.setxattr(lib/'FIFO',ATTR,b'5')
            os.removexattr(lib/'FIFO',COUNT)
            try:
                call('DSPDTAQ','DTAQ(QGPL/FIFO)',success=False);receive('FIFO','MAXLEN(4)',success=False)
                check('a byte definition without bounded count is rejected without adoption',COUNT not in attrs(lib/'FIFO'))
            finally:os.setxattr(lib/'FIFO',COUNT,b'3')
            check('restoring only synthetic metadata retains original bytes without clearing poison',row(receive('FIFO','MAXLEN(4)'))['DATA_HEX']=='00ff8001' and row(receive('FIFO','MAXLEN(4)'))['DATA_HEX']=='aa')
            saved=attrs(lib/'FIFO');call('GRTOBJAUT','OBJ(QGPL/FIFO)','OBJTYPE(*DTAQ)','USER(*PUBLIC)','AUT(*USE)')
            os.setxattr(lib/'FIFO','user.l400.owner',b'SYNTHETICOWNER');os.setxattr(lib/'FIFO','user.l400.owner_uid',b'4294967294')
            try:
                send('FIFO','01',success=False);receive('FIFO','MAXLEN(4)',success=False)
                check('byte budget preserves independent CHANGE authority',count()==0)
            finally:restore_attrs(lib/'FIFO',saved)
            cmd=rt.root/'QSYS/CRTDTAQ';saved=attrs(cmd);os.setxattr(cmd,'user.l400.cmd.schema',b'81')
            try:
                call('CRTDTAQ','DTAQ(QGPL/STALE)','MAXENTRIES(3)','MAXBYTES(5)',success=False)
                check('new byte configuration requires current CMD schema without repair',not (lib/'STALE').exists() and os.getxattr(cmd,'user.l400.cmd.schema')==b'81')
            finally:restore_attrs(cmd,saved)
            alias=rt.directory/'CRTDTAQ';alias.symlink_to(b/'l400cmd');env=dict(rt.env,L400_RUNTIME_SOCKET=str(rt.endpoint))
            done=run([alias,'DTAQ(QGPL/ALIASQ)','MAXENTRIES(3)','MAXBYTES(1)'],env)
            check('actual packaged-style alias configures a byte budget',done.returncode==0 and os.getxattr(lib/'ALIASQ',ATTR)==b'1')
            send('ALIASQ','01');done=run([b/'l400cmd','snddtaq','DTAQ(QGPL/ALIASQ)','DATAHEX(02)'],env)
            check('actual lowercase CLI byte-full rejection preserves first entry',done.returncode!=0 and row(receive('ALIASQ','MAXLEN(4)'))['DATA_HEX']=='01')
            rt.compile_member('BYTECL',"""PGM
DCL VAR(&CAUGHT) TYPE(*INT) LEN(4) VALUE(0)
CRTDTAQ DTAQ(QGPL/CLQ) MAXENTRIES(3) MAXBYTES(1) MAXLEN(4)
SNDDTAQ DTAQ(QGPL/CLQ) DATAHEX(01)
SNDDTAQ DTAQ(QGPL/CLQ) DATAHEX(02)
MONMSG MSGID(CPF0001) EXEC(CHGVAR VAR(&CAUGHT) VALUE(1))
IF COND(&CAUGHT *NE 1) THEN(SNDPGMMSG MSG('byte rejection missing') MSGTYPE(*ESCAPE))
RCVDTAQ DTAQ(QGPL/CLQ) RCVFMT(*HEX) MAXLEN(4)
SNDDTAQ DTAQ(QGPL/CLQ) DATAHEX(02)
SNDPGMMSG MSG('BYTE_CL_OK')
ENDPGM
""")
            done=call('CALL','PGM(QGPL/BYTECL)')
            check('compiled CL monitors byte-full without count-full and refills after receive','BYTE_CL_OK' in done['message'] and row(receive('CLQ','MAXLEN(4)'))['DATA_HEX']=='02')
            c=r'''#include <stdio.h>
#include <string.h>
extern unsigned int l400_command_buffer(const unsigned char*,unsigned int);
extern unsigned int l400_result_hex_field(unsigned int,unsigned int,unsigned int,unsigned char*,unsigned int,unsigned int*);
int main(void){const unsigned char full[]="SNDDTAQ DTAQ(QGPL/FIFO) DATAHEX(01)";const unsigned char read[]="RCVDTAQ DTAQ(QGPL/FIFO) RCVFMT(*HEX) MAXLEN(4)";unsigned char raw[5]={0xcc,0xcc,0xcc,0xcc,0xcc};unsigned int n=99;
if(!l400_command_buffer(full,sizeof(full)-1))return 1;
if(l400_result_hex_field(0,0,4,raw,4,&n)!=2||n||raw[0]!=0xcc)return 2;
if(l400_command_buffer(read,sizeof(read)-1))return 3;
for(int i=0;i<3;i++)if(l400_result_hex_field(0,0,4,raw,4,&n)||n!=4||memcmp(raw,"\0\xff\x80\x01",4)||raw[4]!=0xcc)return 4;
puts("BYTE_C_CACHED_OK");return 0;}
'''
            rt.compile_member('BYTEC',c,'C');send('FIFO','00ff8001');send('FIFO','aa');done=call('CALL','PGM(QGPL/BYTEC)')
            check('actual C byte-full clears result and one receive supports repeated cached decode with canary','BYTE_C_CACHED_OK' in done['message'] and count()==1)
            drain()
            if args.cobol_toolchain_root:
                root=args.cobol_toolchain_root.resolve();libs=str(root/'usr/lib/x86_64-linux-gnu')
                cobenv={'COBC':str(root/'usr/bin/cobc'),'COB_CONFIG_DIR':str(root/'usr/share/gnucobol/config'),'COB_COPY_DIR':str(root/'usr/share/gnucobol/copy'),'COB_CFLAGS':'-std=gnu17 -I'+str(root/'usr/include'),'COB_LIBS':'-L'+libs+' -Wl,-rpath,'+libs+' -lcob','LD_LIBRARY_PATH':libs}
                wrapper=rt.directory/'cobol-wrapper';wrapper.write_text('#!/bin/sh\n'+'\n'.join('export '+k+'='+shlex.quote(v) for k,v in cobenv.items())+'\nexec '+shlex.quote(str(b/'cob400c'))+' "$@"\n');wrapper.chmod(0o700)
                rt.stop();cfg=json.loads(rt.config.read_text());cfg['cobol']=str(wrapper);rt.config.write_text(json.dumps(cfg));rt.start()
                content='''identification division.
program-id. bytecbl.
data division.
working-storage section.
01 command-text pic x(100).
01 command-size binary-long unsigned.
01 result-code binary-long unsigned.
procedure division.
 move "SNDDTAQ DTAQ(QGPL/FIFO) DATAHEX(01)" to command-text
 compute command-size = function length(function trim(command-text))
 call static "l400_command_buffer" using by reference command-text
     by value command-size returning result-code
 if result-code = 0 move 1 to return-code goback end-if
 move "RCVDTAQ DTAQ(QGPL/FIFO) RCVFMT(*HEX) MAXLEN(4)" to command-text
 compute command-size = function length(function trim(command-text))
 call static "l400_command_buffer" using by reference command-text
     by value command-size returning result-code
 if result-code not = 0 move 2 to return-code goback end-if
 display "BYTE_COBOL_OK"
 move 0 to return-code
 goback.
'''
                call('ADDPFM','FILE(QGPL/CTXSRC)','MBR(BYTECBL)','SRCTYPE(CBL)');rev=call('L400SRC','OP(READ)','FILE(QGPL/CTXSRC)','MBR(BYTECBL)')['tables'][0]['rows'][0][1]
                call('L400SRC','OP(WRITE)','FILE(QGPL/CTXSRC)','MBR(BYTECBL)',f'REVISION({rev})',"CONTENT('"+content.replace("'","''")+"')")
                call('CRTCBLPGM','PGM(QGPL/BYTECBL)','SRCFILE(QGPL/CTXSRC)','SRCMBR(BYTECBL)');send('FIFO','00ff8001');send('FIFO','aa');done=call('CALL','PGM(QGPL/BYTECBL)')
                check('actual cached GnuCOBOL CALL observes shared byte-full and single receive','BYTE_COBOL_OK' in done['message'] and count()==1);drain()
            else:report['cobol']='NOT_EXECUTED: no cached toolchain supplied'
            call('CRTDTAQ','DTAQ(QGPL/RACE)','MAXENTRIES(32)','MAXBYTES(10)','MAXLEN(4)')
            def producer(n):
                peer=Session(rt.endpoint);accepted=0
                try:
                    for i in range(20):
                        payload=json.dumps({'version':1,'command':'SNDDTAQ','arguments':['DTAQ(QGPL/RACE)',f'DATAHEX({bytes([n,i]).hex()})'],'structured':True}).encode();peer.socket.sendall(struct.pack('!I',len(payload))+payload)
                        response=json.loads(peer.receive(struct.unpack('!I',peer.receive(4))[0]))
                        if response['code']=='CPF0000':accepted+=1
                        elif 'MAXBYTES reached; no mutation' not in response['message']:raise AssertionError(response)
                finally:peer.close()
                return accepted
            with ThreadPoolExecutor(max_workers=8) as pool:accepted=sum(pool.map(producer,range(8)))
            rows=view('RACE')['tables'][1]['rows']
            check('eight authenticated producers160sends admit exactly five two-byte entries under ten-byte budget',accepted==5 and len(rows)==5 and sum(int(x[1]) for x in rows)==10)
            check('155 byte-full rejections assign no sequence gaps',all(int(y[0])==int(x[0])+1 for x,y in zip(rows,rows[1:])))
            receive('RACE','MAXLEN(4)');send('RACE','ffff')
            check('consuming two bytes releases exactly that budget without resetting allocator',count('RACE')==5 and int(view('RACE')['tables'][1]['rows'][-1][0])==int(rows[-1][0])+1)
            done=run([b/'examples/dtaq_entry_limit_probe',rt.endpoint,rt.root,'3','5'],rt.env)
            check('actual TestBackend80/132 renders independent entry count and byte limits',done.returncode==0 and len([x for x in done.stdout.splitlines() if x.startswith('PASS')])==4)
            send('FIFO','00ff8001');send('FIFO','aa')
            send('KEYED','00ff8001','KEYHEX(0001)');send('KEYED','aa','KEYHEX(0002)')
            names=['FIFO','KEYED','OLD','LONGKEY'];ids={name:row(view(name))['ID'] for name in names}
            rt.stop();rt.start();send('FIFO','01',success=False);send('KEYED','01','KEYHEX(0003)',success=False)
            check('restart retains full byte budgets and all original payloads',count()==2 and count('KEYED','KEYHEX(0000)','KEYORDER(GE)')==2 and row(view())['MAX_BYTES']=='5')
            rt.stop();source=rt.root;packages={};captures={}
            def operation(verb,*values,success=True):
                done=run([b/'l400-dtaq-backup',verb,*values],rt.env)
                if (done.returncode==0)!=success:raise AssertionError(report['operations'][-1])
                return json.loads(done.stdout) if success else done.stderr
            for name in names:
                path=rt.directory/(name+'.bin');captured=operation('capture','--root',source,'--queue','QGPL/'+name,'--output',path);captures[name]=captured;packages[name]=path
                check(name+' cold capture and staged verification preserve complete component',operation('verify','--input',path,'--sha256',captured['sha256'])==captured)
                raw=path.read_bytes();length=struct.unpack('!Q',raw[8:16])[0];manifest=json.loads(raw[16:16+length]);expected=None if name=='OLD' else list(b'1' if name=='LONGKEY' else b'5')
                check(name+' existing manifest1 carries byte budget only when configured',manifest['format']==1 and manifest['catalog'][1]['attributes'].get(ATTR)==expected)
            raw=packages['FIFO'].read_bytes();length=struct.unpack('!Q',raw[8:16])[0];manifest=json.loads(raw[16:16+length]);physical=raw[16+length:];bad=rt.directory/'bad-bytes.bin'
            for value in [b'05',b'0',b'8388609',b'4',None]:
                changed=copy.deepcopy(manifest)
                if value is None:changed['catalog'][1]['attributes'].pop(COUNT)
                else:changed['catalog'][1]['attributes'][ATTR]=list(value)
                encoded=json.dumps(changed,separators=(',',':')).encode();bad.write_bytes(raw[:8]+struct.pack('!Q',len(encoded))+encoded+physical);bad.chmod(0o600)
                operation('verify','--input',bad,'--sha256',hashlib.sha256(bad.read_bytes()).hexdigest(),success=False)
                check('matching outer checksum cannot hide bad byte bound or missing count '+repr(value),True)
            target=rt.directory/'restored';target.mkdir(mode=0o700)
            for library in ['QSYS','QGPL']:shutil.copytree(source/library,target/library,copy_function=shutil.copy2,ignore=lambda parent,names:[n for n in names if Path(parent)==source/'QGPL' and n in packages])
            for name in names:check(name+' fresh same-domain restore keeps complete summary',operation('restore','--root',target,'--input',packages[name],'--sha256',captures[name]['sha256'])==captures[name])
            rt.root=target;lib=target/'QGPL';rt.start()
            for name in names:check(name+' restored ID and configured-or-absent bytes stay unchanged',row(view(name))['ID']==ids[name] and ((ATTR not in attrs(lib/name)) if name=='OLD' else os.getxattr(lib/name,ATTR)==(b'1' if name=='LONGKEY' else b'5')))
            send('FIFO','01',success=False);send('KEYED','01','KEYHEX(0003)',success=False);send('LONGKEY','00',f'KEYHEX({key})',success=False)
            check('restored byte limits reject before insertion even when count slots remain',count()==2 and count('KEYED','KEYHEX(0000)','KEYORDER(GE)')==2)
            check('restored binary receive returns original bytes',row(receive('FIFO','MAXLEN(4)'))['DATA_HEX']=='00ff8001');send('FIFO','01020304')
            check('restored consumption releases exact bytes and permits refill',count()==2 and row(view())['MAX_BYTES']=='5')
            receive('OLD','MAXLEN(4)');send('OLD','01020304')
            check('restored count-only legacy remains without adopting a byte budget',ATTR not in attrs(lib/'OLD') and count('OLD')==3)
            report['result']='PASS'
    except BaseException as error:
        report['error']=repr(error);raise
    finally:
        if rt is not None:report['commands']=rt.calls;report['runtime_log']=rt.runtime_log
        report['binaries_sha256']={n:hashlib.sha256((b/n).read_bytes()).hexdigest() for n in ['l400-bootstrap','l400-runtime','l400cmd','l400-dtaq-backup','clc','c400c','cob400c','libl400.a','examples/dtaq_entry_limit_probe']}
        args.evidence.parent.mkdir(parents=True,exist_ok=True);args.evidence.write_text(json.dumps(report,indent=2)+'\n')


if __name__=='__main__':main()
