#!/usr/bin/env python3
"""Order-close reference workload: actual authenticated C/CL/COBOL and operations."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import time
from command_schema import command_schema
from local_runtime_fixture import PrivateRuntime


def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def expected(batch):
    return (f"ORDER CLOSE DEMO BATCH {batch}\n"
            "ORDER 1001 ITEM WIDGET QTY 3 NET 59.97\n"
            "ORDER 1002 ITEM TAPE QTY 7 NET 0.70\n"
            "ORDER 1003 ITEM NUT QTY 2 NET 2.50\n"
            "NET 63.17 TAX 6.32 GROSS 69.49\n")


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('--bin-dir', type=Path, required=True)
    p.add_argument('--cobol-toolchain-root', type=Path, required=True)
    p.add_argument('--source-dir', type=Path, required=True)
    p.add_argument('--evidence', type=Path, required=True)
    a = p.parse_args()
    if a.evidence.exists():
        p.error('Preserve prior evidence')
    b = a.bin_dir.resolve()
    cob = a.cobol_toolchain_root.resolve()
    clib = cob/'usr/lib/x86_64-linux-gnu'
    report = {'result':'FAIL','checks':[],'processes':[],
              'scope':'Original F11 reference order-close subset, fixed synthetic copybook dataset only. Actual current-UID authenticated source import/native C-module/COBOL main/CL driver, jobs, spool and explicit partial-failure retry. Not application PF/SQL database, stock transaction, RPG/DSPF/PRTF, real financial operations/printing, exactly-once/global transaction, installed rootfs/full/ARM64/multiUID/PG/Oracle/ISO acceptance.',
              'source_assets':{n:sha(a.source_dir/n) for n in ['service.c','orders.cpy','close.cob','run.clp']}}
    rt = None

    def check(label, ok):
        report['checks'].append({'label':label,'status':'PASS' if ok else 'FAIL'})
        print(('PASS ' if ok else 'FAIL ')+label, flush=True)
        if not ok:
            raise AssertionError(label)

    def process(argv, env, success=True):
        q = subprocess.run(list(map(str,argv)),env=env,capture_output=True,text=True,timeout=90)
        record = {'argv':list(map(str,argv)),'exit':q.returncode,'stdout':q.stdout,'stderr':q.stderr}
        report['processes'].append(record)
        if (q.returncode==0) != success:
            raise AssertionError(record)
        return q

    try:
        instance = PrivateRuntime(b)
        instance.env.update(COBC=str(cob/'usr/bin/cobc'),COB_CONFIG_DIR=str(cob/'usr/share/gnucobol/config'),COB_COPY_DIR=str(cob/'usr/share/gnucobol/copy'),COB_CFLAGS=f'-std=gnu17 -I{cob/"usr/include"}',COB_LIBS=f'-L{clib} -Wl,-rpath,{clib} -lcob',LD_LIBRARY_PATH=str(clib))
        with instance as rt:
            rt.stop()
            cobenv = {k:rt.env[k] for k in ['COBC','COB_CONFIG_DIR','COB_COPY_DIR','COB_CFLAGS','COB_LIBS','LD_LIBRARY_PATH']}
            wrapper = rt.directory/'cached-cobol-compiler'
            fd = os.open(wrapper,os.O_WRONLY|os.O_CREAT|os.O_EXCL,0o700)
            with os.fdopen(fd,'w') as f:
                f.write(f'#!{sys.executable}\nimport os,sys\nos.environ.update({cobenv!r})\nos.execv({str(b/"cob400c")!r},["cob400c",*sys.argv[1:]])\n')
            config = json.loads(rt.config.read_text());config['cobol']=str(wrapper);rt.config.write_text(json.dumps(config))
            # Explicit existing test-only destination contract, never created by installer.
            fd = os.open(rt.root/'.synthetic-spool-fixture',os.O_WRONLY|os.O_CREAT|os.O_EXCL,0o600)
            with os.fdopen(fd,'wb') as f:
                f.write(b'linux400-test-only')
            rt.start();call=rt.call
            env = dict(rt.env,L400_RUNTIME_SOCKET=str(rt.endpoint));env.pop('L400_RUNTIME_FD',None)
            installer = b/'l400-order-close-demo'
            checked = process([installer,'--source-dir',a.source_dir],dict(env,L400_RUNTIME_SOCKET=str(rt.directory/'absent.sock')))
            check('source check is offline and creates no application namespace',json.loads(checked.stdout)['status']=='CHECKED' and not (rt.root/'ORDDEMO').exists())
            missing = rt.directory/'missing-kit';missing.mkdir()
            for name in ['service.c','orders.cpy','close.cob']:
                shutil.copy2(a.source_dir/name,missing/name)
            failed = process([installer,'--source-dir',missing,'--install'],env,False)
            check('all sources validated before any remote mutation','run.clp' in failed.stderr and not (rt.root/'ORDDEMO').exists())
            for label,data in [('NUL',b'PGM\0ENDPGM'),('oversized',b'x'*30001)]:
                (missing/'run.clp').write_bytes(data)
                process([installer,'--source-dir',missing,'--install'],env,False)
                check(label+' source rejected before namespace creation',not (rt.root/'ORDDEMO').exists())
            (missing/'run.clp').unlink()
            (missing/'run.clp').symlink_to(a.source_dir/'run.clp')
            process([installer,'--source-dir',missing,'--install'],env,False)
            check('source symlink refused before namespace creation',not (rt.root/'ORDDEMO').exists())
            installed = process([installer,'--source-dir',a.source_dir,'--install'],env)
            record = json.loads(installed.stdout)
            check('real importer installs four cataloged sources and activates CL driver last',record['status']=='INSTALLED' and len(record['sources'])==4 and all((rt.root/'ORDDEMO'/name).is_file() for name in ['ORDSVC','CLOSE','ORDRUN']))
            main = rt.root/'ORDDEMO/CLOSE';driver=rt.root/'ORDDEMO/ORDRUN'
            manifest = dict(line.split('=',1) for line in os.getxattr(main,'user.l400.toolchain.manifest').decode().splitlines())
            check('COBOL main captures actual C module and exact copybook generation',manifest['module_count']=='1' and manifest['module_0_object']=='ORDDEMO/ORDSVC' and manifest['module_0_id']==os.getxattr(rt.root/'ORDDEMO/ORDSVC','user.l400.id').decode() and manifest['input_1_sha256']==report['source_assets']['orders.cpy'])
            before = [(path,sha(path),{k:os.getxattr(path,k) for k in os.listxattr(path)}) for path in [main,driver,rt.root/'ORDDEMO/ORDSVC']]
            process([installer,'--source-dir',a.source_dir,'--install'],env,False)
            check('installer never adopts or overwrites an existing namespace',all(sha(path)==h and {k:os.getxattr(path,k) for k in os.listxattr(path)}==attrs for path,h,attrs in before))

            def files(job=None):
                args=['OUTQ(ORDDEMO/ORDOUT)']+([f'JOB({job})'] if job else [])
                table=call('WRKSPLF',*args)['tables'][0]
                return [dict(zip(table['columns'],row)) for row in table['rows']]

            def content(number):
                return call('DSPSPLF',f'SPLF({number})')['tables'][0]['rows'][0][1]

            def terminal(number):
                deadline=time.monotonic()+40
                while rt.state()['jobs'][number]['state'] not in ['Completed','Failed','Interrupted','Ended','Cancelled']:
                    if time.monotonic()>deadline:
                        raise AssertionError('order-close batch terminal timeout')
                    time.sleep(.01)
                return rt.state()['jobs'][number]

            def submit(batch,mode='OK',name='ORDCLOSE'):
                return call('SBMJOB',f'CMD(CALL PGM(ORDDEMO/ORDRUN) PARM({batch} {mode}))',f'JOB({name})')['message'].split()[1]

            call('HLDJOBQ','JOBQ(QBATCH)')
            number=submit('B01','WAIT','ORDWAIT')
            check('held queue keeps actual application pending without output',rt.state()['jobs'][number]['state']=='Queued' and files()==[])
            ids=[os.getxattr(path,'user.l400.id') for path in [main,driver]]
            rt.stop();rt.start()
            check('daemon restart retains pending application and immutable program IDs',rt.state()['jobs'][number]['state']=='Queued' and ids==[os.getxattr(path,'user.l400.id') for path in [main,driver]] and files()==[])
            call('RLSJOBQ','JOBQ(QBATCH)')
            deadline=time.monotonic()+10
            while rt.state()['jobs'][number]['state']!='Running':
                if time.monotonic()>deadline or rt.state()['jobs'][number]['state'] in ['Completed','Failed','Interrupted']:
                    raise AssertionError('application did not wait on its DTAQ gate')
                time.sleep(.01)
            active=call('WRKACTJOB')['tables'][0]
            check('WRKACTJOB observes the actual pending application job',any(row[0]==number for row in active['rows']))
            call('SNDDTAQ','DTAQ(ORDDEMO/GO)',"MSG('GO')")
            check('CL wait COBOL calculation and C publication complete real batch',terminal(number)['state']=='Completed')
            rows=files(number);check('report belongs to original durable job and current UID',len(rows)==1 and rows[0]['JOB']==number and rows[0]['UID']==str(os.getuid()))
            first=rows[0]['NUMBER'];first_sha=rows[0]['SHA256']
            check('full business report matches independently fixed exact-decimal oracle',content(first)==expected('B01'))
            check('control pointer records batch and report receipt',call('RTVDTAARA','DTAARA(ORDDEMO/LASTRUN)')['message']==('B01:'+first).ljust(64))
            log=call('DSPJOBLOG',f'JOB({number})')
            check('job log links complete business workflow and report receipt','ORDER_REPORT_RECEIPT' in log['message'] and 'ORDER_DRIVER_COMPLETE' in log['message'] and any(row[2]=='L400SPOOL' for row in log['tables'][0]['rows']))

            retry=submit('B01')
            check('explicit successful retry completes without duplicate report',terminal(retry)['state']=='Completed' and len(files())==1 and files()[0]['NUMBER']==first and files()[0]['SHA256']==first_sha)
            check('retry does not adopt historical producer identity',files(retry)==[] and files(number)[0]['NUMBER']==first)
            saved=call('RTVDTAARA','DTAARA(ORDDEMO/LASTRUN)')['message']
            bad=submit('BAD01','BAD','ORDBAD')
            check('invalid order fails before report or control mutation',terminal(bad)['state']=='Failed' and len(files())==1 and call('RTVDTAARA','DTAARA(ORDDEMO/LASTRUN)')['message']==saved)
            direct=call('CALL','PGM(ORDDEMO/ORDRUN)','PARM(BADARG INVALID)',success=False)
            check('invalid mode preserves exact CPF0006 through COBOL and CL',direct['code']=='CPF0006' and len(files())==1)
            rt.compile_member('ORDCHECK',"PGM\nDCL VAR(&C) TYPE(*LGL) VALUE(0)\nCALL PGM(ORDDEMO/ORDRUN) PARM(BAD02 BAD)\nMONMSG MSGID(CPF0006) EXEC(CHGVAR VAR(&C) VALUE(1))\nIF COND(&C *EQ 0) THEN(SNDPGMMSG MSG('EXPECTED_CPF_MISSING') MSGTYPE(*ESCAPE) MSGID(CPF0006))\nSNDPGMMSG MSG('ORDER_ERROR_HANDLED')\nENDPGM\n")
            check('caller MONMSG handles exact validation error without output','ORDER_ERROR_HANDLED' in call('CALL','PGM(QGPL/ORDCHECK)')['message'] and len(files())==1)
            call('DLTOBJ','OBJ(QGPL/ORDCHECK)','CONFIRM(*YES)')

            call('DLTOBJ','OBJ(ORDDEMO/LASTRUN)','CONFIRM(*YES)')
            partial=submit('RECOVER','OK','ORDPART')
            check('failure after report is reported as Failed with explicit partial receipt',terminal(partial)['state']=='Failed' and len(files(partial))==1 and 'ORDER_REPORT_RECEIPT' in call('DSPJOBLOG',f'JOB({partial})')['message'])
            partial_row=files(partial)[0];partial_number=partial_row['NUMBER']
            check('partial effect retains exact report without claiming global transaction',content(partial_number)==expected('RECOVER'))
            call('CRTDTAARA','DTAARA(ORDDEMO/LASTRUN)','TYPE(*CHAR)','LEN(64)','VALUE(NONE)')
            recovered=submit('RECOVER','OK','ORDRETRY')
            check('explicit repair and retry reuses prior report then updates control',terminal(recovered)['state']=='Completed' and len(files())==2 and files(recovered)==[] and call('RTVDTAARA','DTAARA(ORDDEMO/LASTRUN)')['message']==('RECOVER:'+partial_number).ljust(64) and files(partial)[0]['SHA256']==partial_row['SHA256'])
            call('L400CRTWTR','OUTQ(ORDDEMO/ORDOUT)','WTR(ORDWRITER)','DEST(ORDSINK)')
            for _ in range(2):
                call('L400RUNWTR','WTR(ORDWRITER)')
            check('explicit synthetic writer delivers both reports with receipt identities',all(row['STATE']=='Delivered' for row in files()) and len(list((rt.root/'.spool/synthetic-output').glob('*.json')))==2)
            delivered_retry=submit('RECOVER','OK','ORDDONE')
            check('delivered retry preserves historical receipt without another effect',terminal(delivered_retry)['state']=='Completed' and len(files())==2 and len(list((rt.root/'.spool/synthetic-output').glob('*.json')))==2)
            saved_control=call('RTVDTAARA','DTAARA(ORDDEMO/LASTRUN)')['message']
            deleted=call('DLTSPLF',f'SPLF({first})','CONFIRM(*YES)')
            cancelled_snapshot=sha(rt.root/'.spool/state.json')
            cancelled_retry=submit('B01','OK','ORDCANCEL')
            check('cancelled historical output cannot become a successful close',terminal(cancelled_retry)['state']=='Failed' and call('RTVDTAARA','DTAARA(ORDDEMO/LASTRUN)')['message']==saved_control and len(files())==1 and all(row['NUMBER']!=first for row in files()) and deleted['tables'][0]['rows'][0][8]=='Cancelled' and sha(rt.root/'.spool/state.json')==cancelled_snapshot)
            def rebuild_copybook(text):
                revision=call('L400SRC','OP(READ)','FILE(ORDDEMO/ORDSRC)','MBR(ORDERS)')['tables'][0]['rows'][0][1]
                quoted="'"+text.replace("'","''")+"'"
                call('L400SRC','OP(WRITE)','FILE(ORDDEMO/ORDSRC)','MBR(ORDERS)',f'REVISION({revision})',f'CONTENT({quoted})')
                call('CRTCBLPGM','PGM(ORDDEMO/CLOSE)','SRCFILE(ORDDEMO/ORDSRC)','SRCMBR(CLOSE)','INCSRCFILE(ORDDEMO/ORDSRC)','INCSRCMBR(ORDERS)','MODULE(ORDDEMO/ORDSVC)','REPLACE(*YES)')
            original_book=(a.source_dir/'orders.cpy').read_text()
            assert original_book.count('value 19.99.')==1
            rebuild_copybook(original_book.replace('value 19.99.','value 20.00.'))
            conflict=submit('RECOVER','OK','ORDCONFLT')
            check('changed business inputs cannot overwrite a prior batch receipt',terminal(conflict)['state']=='Failed' and sha(rt.root/'.spool/state.json')==cancelled_snapshot and call('RTVDTAARA','DTAARA(ORDDEMO/LASTRUN)')['message']==saved_control and content(partial_number)==expected('RECOVER'))
            rebuild_copybook(original_book)
            restored=submit('RECOVER','OK','ORDRESTOR')
            check('explicit source repair rebuild and retry restore usable application',terminal(restored)['state']=='Completed' and sha(rt.root/'.spool/state.json')==cancelled_snapshot and len(list((rt.root/'.spool/synthetic-output').glob('*.json')))==2)
            before_restart=[(row['NUMBER'],row['SHA256'],row['JOB'],row['STATE']) for row in files()]
            rt.stop();rt.start()
            check('restart preserves reports jobs delivery receipts and control without replay',[(row['NUMBER'],row['SHA256'],row['JOB'],row['STATE']) for row in files()]==before_restart and terminal(number)['state']=='Completed' and terminal(partial)['state']=='Failed' and terminal(recovered)['state']=='Completed' and len(list((rt.root/'.spool/synthetic-output').glob('*.json')))==2 and call('RTVDTAARA','DTAARA(ORDDEMO/LASTRUN)')['message']==('RECOVER:'+partial_number).ljust(64))
            cli=process([b/'l400cmd','WRKSPLF','OUTQ(ORDDEMO/ORDOUT)'],env)
            check('ordinary configured CLI can inspect application output','CPF0000' in cli.stdout)
            check('current command schema and all source data remain explicit synthetic fixtures',os.getxattr(rt.root/'QSYS/CRTCBLPGM','user.l400.cmd.schema') == command_schema() and '63.17' in content(partial_number) and report['source_assets']['orders.cpy']==sha(a.source_dir/'orders.cpy'))
            report['result']='PASS'
    except Exception as error:
        report['error']=repr(error)
    finally:
        if rt is not None:
            report['commands']=rt.calls;report['runtime_log']=rt.runtime_log[-32768:]
        a.evidence.parent.mkdir(parents=True,exist_ok=True)
        a.evidence.write_text(json.dumps(report,indent=2)+'\n')
    if report['result']!='PASS':
        raise SystemExit(report.get('error','FAIL'))


if __name__=='__main__':
    main()
