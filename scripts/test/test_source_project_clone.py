#!/usr/bin/env python3
"""A complete private SRC project clone/edit/build/run/restart circuit."""
import argparse,hashlib,json,os,subprocess,sys
from pathlib import Path
from command_schema import command_schema
from local_runtime_fixture import PrivateRuntime

def attrs(p):return {n:os.getxattr(p,n) for n in os.listxattr(p)}
def restore_attrs(p,v):
    for n in set(os.listxattr(p))-set(v):os.removexattr(p,n)
    for n,b in v.items():os.setxattr(p,n,b)
def tree(p):return {q.relative_to(p).as_posix():(q.read_bytes(),attrs(q)) for q in sorted(p.iterdir()) if q.is_file()}
def sha(p):return hashlib.sha256(p.read_bytes()).hexdigest()
CMAIN='#include <stdio.h>\n#include "VALUE.H"\nint main(void){puts(PROJECT_TEXT);return 0;}\n'
CBMAIN='identification division.\nprogram-id. cbapp.\ndata division.\nworking-storage section.\ncopy "VALUE.CPY".\nprocedure division.\n display book-text.\n stop run.\n'
DRIVER='PGM\nCALL PGM(CAPP)\nCALL PGM(CBAPP)\nSNDPGMMSG MSG(PROJECT-COMPLETE)\nENDPGM\n'
def main():
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('--bin-dir',type=Path,required=True);p.add_argument('--cobol-toolchain-root',type=Path,required=True);p.add_argument('--evidence',type=Path,required=True);a=p.parse_args()
    if a.evidence.exists():p.error('Preserve existing evidence')
    b=a.bin_dir.resolve();cob=a.cobol_toolchain_root.resolve();clib=cob/'usr/lib/x86_64-linux-gnu';report={'result':'FAIL','scope':'Original R02/F07 complete bounded SRC project clone,integrity,PDM/SEU80/132,independentedit,actual C/CL/cachedGnuCOBOL includes/copybook compile,CALL,restart andpublication journal. Synthetic ownUID roots only; no realuserdata,migration,foreignUID,NSS/host/security/permissions/credentials/access/install/container/remote changes; no ISO/ARM64/full/PG/Oracle acceptance.','checks':[],'commands':[],'binaries_sha256':{n:sha(b/n) for n in ['l400-runtime','l400-bootstrap','l400cmd','clc','c400c','cob400c','libl400.a','examples/source_compilation_probe']}};rt=None
    def check(label,ok):
        report['checks'].append({'label':label,'status':'PASS' if ok else 'FAIL'});print(('PASS ' if ok else 'FAIL ')+label,flush=True)
        if not ok:raise AssertionError(label)
    def run(cmd,env):
        q=subprocess.run(list(map(str,cmd)),env=env,capture_output=True,text=True,timeout=45);report['commands'].append({'argv':list(map(str,cmd)),'exit':q.returncode,'stdout':q.stdout,'stderr':q.stderr});return q
    try:
      instance=PrivateRuntime(b);instance.env.update(COBC=str(cob/'usr/bin/cobc'),COB_CONFIG_DIR=str(cob/'usr/share/gnucobol/config'),COB_COPY_DIR=str(cob/'usr/share/gnucobol/copy'),COB_CFLAGS=f'-std=gnu17 -I{cob/"usr/include"}',COB_LIBS=f'-L{clib} -Wl,-rpath,{clib} -lcob',LD_LIBRARY_PATH=str(clib))
      with instance as rt:
        rt.stop();cfg=json.loads(rt.config.read_text())
        # Existing compiler workers deliberately start with a clean environment.
        # Select the cached private GnuCOBOL through an explicit dev compiler entry.
        cobenv={k:rt.env[k] for k in ['COBC','COB_CONFIG_DIR','COB_COPY_DIR','COB_CFLAGS','COB_LIBS','LD_LIBRARY_PATH']}
        wrapper=rt.directory/'cobol-compiler';fd=os.open(wrapper,os.O_WRONLY|os.O_CREAT|os.O_EXCL,0o700)
        with os.fdopen(fd,'w') as script:script.write(f'#!{sys.executable}\nimport os,sys\nos.environ.update({cobenv!r})\nos.execv({str(b/"cob400c")!r},["cob400c",*sys.argv[1:]])\n')
        cfg['cobol']=str(wrapper);rt.config.write_text(json.dumps(cfg));rt.start();call=rt.call;lib=rt.root/'QGPL';source=lib/'PROJECT'
        report['cobol_fixture']={'configured_private_entry':str(wrapper),'sha256':sha(wrapper),'cached_sysroot':str(cob),'worker_env_filter_unchanged':True,'no_host_install_or_permissions_changed':True}
        def write(spec,name,content):
            old=call('L400SRC','OP(READ)',f'FILE({spec})',f'MBR({name})');revision=old['tables'][0]['rows'][0][1];quoted="'"+content.replace("'","''")+"'";return call('L400SRC','OP(WRITE)',f'FILE({spec})',f'MBR({name})',f'REVISION({revision})',f'CONTENT({quoted})')
        def copy(target,*extra,success=True):return call('CPYOBJ','OBJ(QGPL/PROJECT)','OBJTYPE(*FILE)',f'TOOBJ({target})',*extra,success=success)
        def integrity(spec,*extra,success=True):return call('CHKOBJINT',f'OBJ({spec})','OBJTYPE(*FILE)',*extra,success=success)
        call('CRTSRCPF','FILE(QGPL/PROJECT)',"TEXT('mixed language project')")
        for name,kind,content in [('CMAIN','C',CMAIN),('VALUE.H','H','#define PROJECT_TEXT "C-ONE"\n'),('COBMAIN','CBL',CBMAIN),('VALUE.CPY','CPY','01 book-text pic x(6) value "CB-ONE".\n'),('DRIVER','CLP',DRIVER)]:
            call('ADDPFM','FILE(QGPL/PROJECT)',f'MBR({name})',f'SRCTYPE({kind})',f"TEXT('member {name}')");write('QGPL/PROJECT',name,content)
        fd=os.open(source/'LEGACY',os.O_WRONLY|os.O_CREAT|os.O_EXCL,0o600)
        with os.fdopen(fd,'wb') as f:f.write(b'legacy without fabricated dates\n')
        before=tree(source);sourceattrs=attrs(source);info=integrity('QGPL/PROJECT')
        check('integrity validates complete project without disclosing source',len(info['tables'][0]['rows'])==3 and all(r[1]=='OK' for r in info['tables'][0]['rows']) and 'PROJECT_TEXT' not in info['message'] and 'CB-ONE' not in info['message'])
        copy('QGPL/CLONE','OBJID('+sourceattrs['user.l400.id'].decode()+')');clone=lib/'CLONE'
        check('all6members bytes type text dates and legacy absence exact',tree(clone)==before and attrs(clone/'LEGACY')=={} and os.getxattr(clone,'user.l400.text')==sourceattrs['user.l400.text'])
        check('new SRC identity private owner directory700 members600 no inherited grants',os.getxattr(clone,'user.l400.id')!=sourceattrs['user.l400.id'] and os.getxattr(clone,'user.l400.owner_uid')==str(os.getuid()).encode() and os.getxattr(clone,'user.l400.auth')==b'*PUBLIC:*EXCLUDE' and clone.stat().st_mode&0o7777==0o700 and all(q.stat().st_mode&0o7777==0o600 for q in clone.iterdir()))
        original_rev=call('L400SRC','OP(READ)','FILE(QGPL/PROJECT)','MBR(CMAIN)')['tables'][0]['rows'][0][1];copied_rev=call('L400SRC','OP(READ)','FILE(QGPL/CLONE)','MBR(CMAIN)')['tables'][0]['rows'][0][1]
        check('copied revisions bind new file identity not stale source selection',copied_rev!=original_rev)
        check('PDM lists complete clone with preserved type text and sizes',[(r[:4]) for r in call('WRKMBRPDM','FILE(QGPL/CLONE)')['tables'][0]['rows']]==[(r[:4]) for r in call('WRKMBRPDM','FILE(QGPL/PROJECT)')['tables'][0]['rows']])
        integrity('QGPL/CLONE');check('source generation remains unchanged by wholecopy and integrity',tree(source)==before and attrs(source)==sourceattrs)
        saved=tree(clone);copy('QGPL/CLONE',success=False);copy('QGPL/NODATA','DATA(*NO)',success=False);copy('QGPL/STALE','OBJID(stale)',success=False);integrity('QGPL/PROJECT','OBJID(stale)',success=False);integrity('QGPL/PROJECT','REPAIR(*YES)',success=False)
        check('collisions DATA NO staleID and repair reject without partial target',tree(clone)==saved and tree(source)==before and all(not(lib/n).exists() for n in ['NODATA','STALE']))
        call('CRTSRCPF','FILE(QGPL/EMPTY)');call('CPYOBJ','OBJ(QGPL/EMPTY)','TOOBJ(QGPL/EMPTYCOPY)');integrity('QGPL/EMPTYCOPY');check('empty source project is copied as an empty private sourcefile',list((lib/'EMPTYCOPY').iterdir())==[])
        bad=source/'BAD';fd=os.open(bad,os.O_WRONLY|os.O_CREAT|os.O_EXCL,0o600)
        with os.fdopen(fd,'wb') as f:f.write(b'valid')
        held=rt.directory/'held-member'
        def refused(label):
            current=tree(source);result=copy('QGPL/INVALID',success=False);checked=integrity('QGPL/PROJECT',success=False);check(label,result['code']!='CPF0000' and checked['code']!='CPF0000' and checked.get('tables',[])==[] and not(lib/'INVALID').exists() and tree(source)==current)
        for name,content,extra in [('oversized',b'x'*65537,None),('NUL',b'bad\0source',None),('badrecords',b'valid',('user.l400.source.records',b'bad')),('unknownmetadata',b'valid',('user.other',b'cannot silently lose')),('badtype',b'valid',('user.l400.srctype',b'bad type')),('nonUTF8',b'\xff',None)]:
            bad.write_bytes(content)
            if extra:os.setxattr(bad,*extra)
            try:refused('synthetic '+name+' rejects entire project without repair')
            finally:
                for key in os.listxattr(bad):os.removexattr(bad,key)
        bad.write_bytes(b'valid')
        for kind in ['symlink','hardlink','fifo','directory']:
            bad.rename(held)
            try:
                if kind=='symlink':bad.symlink_to(held)
                elif kind=='hardlink':os.link(held,bad)
                elif kind=='fifo':os.mkfifo(bad)
                else:bad.mkdir()
                copy('QGPL/UNSAFE',success=False);integrity('QGPL/PROJECT',success=False);check('synthetic '+kind+' member refuses wholecopy promptly',not(lib/'UNSAFE').exists() and held.read_bytes()==b'valid')
            finally:
                if kind=='directory':bad.rmdir()
                else:bad.unlink()
                held.rename(bad)
        bad.unlink()
        saved=attrs(source)
        for key,value in [('user.l400.id',b'bad/id'),('user.l400.owner',b''),('user.l400.owner_uid',b'4294967296'),('user.l400.created',b'0'),('user.l400.changed',b'0'),('user.l400.data.version',b'99'),('user.l400.text',b'x'*257),('user.l400.auth.manifest',b'bad')]:
            os.setxattr(source,key,value)
            try:
                copy('QGPL/BADMETA',success=False);integrity('QGPL/PROJECT',success=False);check('corrupt SRC catalog '+key+' refuses without adoption',not(lib/'BADMETA').exists() and os.getxattr(source,key)==value and tree(source)==before)
            finally:restore_attrs(source,saved)
        call('GRTOBJAUT','OBJ(QGPL/PROJECT)','OBJTYPE(*FILE)','USER(*PUBLIC)','AUT(*USE)');os.setxattr(source,'user.l400.owner',b'SYNTHETICOWNER');os.setxattr(source,'user.l400.owner_uid',b'4294967294')
        try:
            copy('QGPL/USECOPY');integrity('QGPL/PROJECT');call('ADDPFM','FILE(QGPL/PROJECT)','MBR(DENIED)',success=False)
            check('synthetic source USE sufficient tocopy but not modify parent',tree(lib/'USECOPY')==before and tree(source)==before)
        finally:restore_attrs(source,saved)
        call('GRTOBJAUT','OBJ(QGPL/PROJECT)','OBJTYPE(*FILE)','USER(*PUBLIC)','AUT(*EXCLUDE)');os.setxattr(source,'user.l400.owner',b'SYNTHETICOWNER');os.setxattr(source,'user.l400.owner_uid',b'4294967294')
        try:copy('QGPL/DENIED',success=False);integrity('QGPL/PROJECT',success=False);check('synthetic revoked source USE prevents copy/integrity',not(lib/'DENIED').exists())
        finally:restore_attrs(source,saved)
        lib_saved=attrs(lib);call('GRTOBJAUT','OBJ(QSYS/QGPL)','OBJTYPE(*LIB)','USER(*PUBLIC)','AUT(*USE)');os.setxattr(lib,'user.l400.owner',b'SYNTHETICOWNER');os.setxattr(lib,'user.l400.owner_uid',b'4294967294')
        try:copy('QGPL/LIBDENIED',success=False);check('destination library CHANGE stays independent',not(lib/'LIBDENIED').exists())
        finally:restore_attrs(lib,lib_saved)
        call('CRTLIB','LIB(ALT)');copy('ALT/PROJECT');check('one copy creates complete independent project in another library',tree(rt.root/'ALT/PROJECT')==before)
        def compile(libname,sourcefile='PROJECT'):
            for command,program,member in [('CRTPGM','CAPP','CMAIN'),('CRTCBLPGM','CBAPP','COBMAIN'),('CRTCLPGM','DRIVER','DRIVER')]:
                includes=[] if command=='CRTCLPGM' else [f'INCSRCFILE({libname}/{sourcefile})','INCSRCMBR('+('VALUE.H' if command=='CRTPGM' else 'VALUE.CPY')+')']
                call(command,f'PGM({libname}/{program})',f'SRCFILE({libname}/{sourcefile})',f'SRCMBR({member})','REPLACE(*YES)',*includes)
        compile('QGPL');original_result=call('CALL','PGM(QGPL/DRIVER)');check('original mixed C COBOL CL project builds and runs before clone edits',all(s in original_result['message'] for s in ['C-ONE','CB-ONE','PROJECT-COMPLETE']))
        compile('ALT');call('ADDLIBLE','LIB(ALT)','POSITION(*FIRST)');call('CHGCURLIB','CURLIB(ALT)');result=call('CALL','PGM(ALT/DRIVER)')
        check('complete cloned project builds and CALLs real C COBOL CL through current context',all(s in result['message'] for s in ['C-ONE','CB-ONE','PROJECT-COMPLETE']))
        manifest=os.getxattr(rt.root/'ALT/CAPP','user.l400.toolchain.manifest').decode();check('cloned compilation provenance refers clone namespace and new file ID','ALT/PROJECT' in manifest and os.getxattr(rt.root/'ALT/PROJECT','user.l400.id').decode() in manifest and 'QGPL/PROJECT' not in manifest)
        write('ALT/PROJECT','VALUE.H','#define PROJECT_TEXT "C-TWO"\n');write('ALT/PROJECT','VALUE.CPY','01 book-text pic x(6) value "CB-TWO".\n');compile('ALT');result=call('CALL','PGM(ALT/DRIVER)')
        check('independent header/copybook edits produce new cloned application output',all(s in result['message'] for s in ['C-TWO','CB-TWO','PROJECT-COMPLETE']) and tree(source)==before)
        check('original C and COBOL programs remain usable with original values','C-ONE' in call('CALL','PGM(QGPL/CAPP)')['message'] and 'CB-ONE' in call('CALL','PGM(QGPL/CBAPP)')['message'])
        prior=sha(rt.root/'ALT/CAPP');write('ALT/PROJECT','CMAIN','int main(\n');call('CRTPGM','PGM(ALT/CAPP)','SRCFILE(ALT/PROJECT)','SRCMBR(CMAIN)','INCSRCFILE(ALT/PROJECT)','INCSRCMBR(VALUE.H)','REPLACE(*YES)',success=False)
        check('failed edit/compile preserves previous cloned program and original project',sha(rt.root/'ALT/CAPP')==prior and 'C-TWO' in call('CALL','PGM(ALT/CAPP)')['message'] and tree(source)==before)
        write('ALT/PROJECT','CMAIN',CMAIN);call('CRTPGM','PGM(ALT/CAPP)','SRCFILE(ALT/PROJECT)','SRCMBR(CMAIN)','INCSRCFILE(ALT/PROJECT)','INCSRCMBR(VALUE.H)','REPLACE(*YES)')
        probe=run([b/'examples/source_compilation_probe',rt.endpoint,'--project-clone'],rt.env)
        check('actual copied project PDM list compile and SEU read80/132',probe.returncode==0 and 'PASS cloned SRC project PDM' in probe.stdout and tree(lib/'TUIPROJ')==before)
        rt.compile_member('COPYCL','PGM\nCPYOBJ OBJ(QGPL/PROJECT) OBJTYPE(*FILE) TOOBJ(QGPL/CLPROJECT)\nCHKOBJINT OBJ(QGPL/CLPROJECT) OBJTYPE(*FILE)\nENDPGM\n');call('CALL','PGM(QGPL/COPYCL)');check('compiled CL can clone and verify whole project',tree(lib/'CLPROJECT')==before)
        c='#include <stdio.h>\n#include <string.h>\nextern unsigned int l400_command_buffer(const unsigned char*,unsigned int);\nstatic unsigned int cmd(const char*s){return l400_command_buffer((const unsigned char*)s,strlen(s));}\nint main(void){if(cmd("CPYOBJ OBJ(QGPL/PROJECT) OBJTYPE(*FILE) TOOBJ(QGPL/CPROJECT)")||cmd("CHKOBJINT OBJ(QGPL/CPROJECT) OBJTYPE(*FILE)"))return 1;puts("PROJECT-COPY-C-OK");return 0;}\n'
        rt.compile_member('COPYCAPI',c,'C');result=call('CALL','PGM(QGPL/COPYCAPI)');check('C command ABI clones and verifies complete SRC generation','PROJECT-COPY-C-OK' in result['message'] and tree(lib/'CPROJECT')==before)
        copy('QTEMP/PROJECT');integrity('QTEMP/PROJECT');check('session QTEMP target supports complete project copy',len(call('WRKMBRPDM','FILE(QTEMP/PROJECT)')['tables'][0]['rows'])==6)
        audits=[json.loads(p.read_text()) for p in (rt.root/'.catalog-audit').glob('*.json')];check('whole project copies publish as one CPYOBJ Move each',all(len(x['actions'])==1 and x['actions'][0]['action']=='Move' for x in audits if x['command']=='CPYOBJ'))
        savedclone=tree(rt.root/'ALT/PROJECT');savedid=os.getxattr(rt.root/'ALT/PROJECT','user.l400.id');rt.stop();rt.start();call('ADDLIBLE','LIB(ALT)','POSITION(*FIRST)');call('CHGCURLIB','CURLIB(ALT)');integrity('ALT/PROJECT');result=call('CALL','PGM(ALT/DRIVER)')
        check('restart retains independent source ID all members and executable application',tree(rt.root/'ALT/PROJECT')==savedclone and os.getxattr(rt.root/'ALT/PROJECT','user.l400.id')==savedid and all(s in result['message'] for s in ['C-TWO','CB-TWO','PROJECT-COMPLETE']) and tree(source)==before)
        check('current metadata and source record format remain unchanged',os.getxattr(rt.root/'QSYS/CPYOBJ','user.l400.cmd.schema') == command_schema() and os.getxattr(source/'CMAIN','user.l400.source.records').startswith(b'L4SRC1\0\0'))
        report['result']='PASS'
    except BaseException as error:report['error']=repr(error);raise
    finally:
        if rt is not None:report['runtime_log']=rt.runtime_log;report['operations']=rt.calls
        a.evidence.parent.mkdir(parents=True,exist_ok=True);a.evidence.write_text(json.dumps(report,indent=2)+'\n')
if __name__=='__main__':main()
