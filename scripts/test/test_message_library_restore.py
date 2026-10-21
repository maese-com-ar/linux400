#!/usr/bin/env python3
"""Cold referenced-library recovery through the actual CLI and runtime journal."""
import argparse
import copy
import hashlib
import json
import os
from pathlib import Path
import subprocess
import time

from local_runtime_fixture import PrivateRuntime
from test_message_queue_restore import attrs, digest, private_write, records


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--bin-dir', type=Path, required=True)
    parser.add_argument('--evidence', type=Path, required=True)
    args = parser.parse_args()
    if args.evidence.exists(): parser.error('Preserve existing evidence')
    b = args.bin_dir.resolve()
    report = {'result': 'FAIL', 'scope': 'Actual own-UID cold referenced private library shells plus explicitly selected MSGQ/MSGF/messages, C/CL/finite batch wait, selective preservation, actual daemon restart and synthetic journal cuts. Not SAVLIB, QSYS bootstrap, other objects, DB/jobs/spool coordination, foreign UID, physical powerloss or installed/full/ARM64/PG/Oracle acceptance.', 'checks': [], 'operations': [], 'recovery_cases': [], 'binaries_sha256': {n: digest(b/n) for n in ['l400-runtime', 'l400-message-backup', 'l400cmd', 'clc', 'c400c', 'libl400.a']}}
    rt = None

    def check(label, valid):
        report['checks'].append({'label': label, 'status': 'PASS' if valid else 'FAIL'})
        print(('PASS ' if valid else 'FAIL ') + label, flush=True)
        if not valid: raise AssertionError(label)

    def cli(rt, op, *fields, success=True):
        argv = [str(b/'l400-message-backup'), op, *map(str, fields)]
        p = subprocess.run(argv, env=dict(rt.env, L400_ROOT='/not-selected', L400_USER_PROFILE='FORGED'), capture_output=True, text=True, timeout=20)
        report['operations'].append({'argv': argv, 'exit': p.returncode, 'stdout': p.stdout, 'stderr': p.stderr})
        if (p.returncode == 0) != success: raise AssertionError(report['operations'][-1])
        return json.loads(p.stdout) if success else p

    def restore(rt, path, sha, flags=('--restore-libraries', '--restore-msgq', '--restore-msgf'), success=True):
        return cli(rt, 'restore', '--root', rt.root, '--input', path, '--sha256', sha, *flags, success=success)

    def send(rt, file, key, argument=None):
        return records(rt.call('SNDPGMMSG', 'TOMSGQ(APPMSG/MAIL)', f'MSGF({file})', 'MSGID(APP0001)', f'KEY({key})', *([f"ARG1('{argument}')"] if argument is not None else [])))[0]['NUMBER']

    try:
        with PrivateRuntime(b) as rt:
            rt.call('CRTLIB', 'LIB(APPMSG)')
            rt.call('CRTMSGQ', 'MSGQ(APPMSG/MAIL)')
            rt.call('CRTMSGQ', 'MSGQ(QGPL/KEEPQ)')
            rt.call('SNDPGMMSG', 'TOMSGQ(QGPL/KEEPQ)', 'MSGTYPE(*INFO)', "MSG('Existing queue')", 'KEY(kept)')
            for spec in ['APPMSG/LEGACY', 'APPMSG/ARGS', 'QGPL/KEPT', 'QGPL/MISSING']:
                rt.call('CRTMSGF', f'MSGF({spec})')
            for spec in ['QGPL/KEPT', 'QGPL/MISSING']:
                rt.call('ADDMSGD', f'MSGF({spec})', 'MSGID(APP0001)', 'MSGTYPE(*DIAG)', "MSG('Current {1}')", 'PARMS(1)', 'SEV(40)')
            rt.call('CRTSRCPF', 'FILE(APPMSG/UNSAVED)')
            rt.call('ADDPFM', 'FILE(APPMSG/UNSAVED)', 'MBR(UNIQUE)', 'SRCTYPE(TXT)')
            revision = rt.call('L400SRC', 'OP(READ)', 'FILE(APPMSG/UNSAVED)', 'MBR(UNIQUE)')['tables'][0]['rows'][0][1]
            rt.call('L400SRC', 'OP(WRITE)', 'FILE(APPMSG/UNSAVED)', 'MBR(UNIQUE)', "CONTENT('Unique uncaptured source')", f'REVISION({revision})')
            rt.stop()
            os.setxattr(rt.root/'APPMSG/LEGACY', 'user.l400.message_file', b'{ "version":1,"definitions":[{"id":"APP0001","kind":"*INFO","text":"Legacy"}]}')
            os.setxattr(rt.root/'APPMSG/ARGS', 'user.l400.message_file', b'{"version":2,"definitions":[{"id":"APP0001","kind":"*INQ","text":"Variable {1}","parameters":1}]}')
            rt.start()
            original_numbers = [send(rt, 'APPMSG/LEGACY', 'legacy'), send(rt, 'APPMSG/ARGS', 'args', 'José'), send(rt, 'QGPL/KEPT', 'kept', '東京'), send(rt, 'QGPL/MISSING', 'missing', 'extra')]
            rt.call('SNDRPY', 'MSGQ(APPMSG/MAIL)', f'MSGKEY({original_numbers[1]})', 'RPY(answer)', 'KEY(reply)')
            cl = 'PGM\nSNDPGMMSG TOMSGQ(APPMSG/MAIL) MSGF(APPMSG/ARGS) MSGID(APP0001) ARG1(CL) KEY(cl-defined)\nENDPGM\n'
            rt.compile_member('LIBCL', cl); rt.call('CALL', 'PGM(QGPL/LIBCL)')
            c = '#include <string.h>\nextern unsigned int l400_command_buffer(const unsigned char*,unsigned int);\nint main(void){const char*s="SNDPGMMSG TOMSGQ(APPMSG/MAIL) MSGF(QGPL/KEPT) MSGID(APP0001) ARG1(C) KEY(c-defined)";return l400_command_buffer((const unsigned char*)s,(unsigned int)strlen(s))?10:0;}\n'
            rt.compile_member('LIBC', c, 'C'); rt.call('CALL', 'PGM(QGPL/LIBC)')
            wait = 'PGM\nDCL VAR(&NUMBER) TYPE(*CHAR) LEN(32)\nDCL VAR(&REPLY) TYPE(*CHAR) LEN(256)\nDCL VAR(&STATE) TYPE(*CHAR) LEN(32)\nSNDPGMMSG TOMSGQ(APPMSG/MAIL) MSGF(APPMSG/ARGS) MSGID(APP0001) ARG1(WAIT) KEY(wait-defined) KEYVAR(&NUMBER)\nL400WAITMSG MSGQ(APPMSG/MAIL) MSGKEY(&NUMBER) WAIT(1) RPY(&REPLY) STATE(&STATE)\nENDPGM\n'
            rt.compile_member('LIBWAIT', wait)
            job = rt.call('SBMJOB', 'CMD(CALL PGM(QGPL/LIBWAIT))')['message'].split()[1]
            deadline = time.monotonic()+12
            while rt.state()['jobs'][job]['state'] not in ['Completed', 'Failed', 'Interrupted', 'Cancelled']:
                if time.monotonic()>deadline: raise TimeoutError('owned finite wait')
                time.sleep(.05)
            check('compiled finite batch wait completes before the cold checkpoint', rt.state()['jobs'][job]['state']=='Completed')
            rt.stop(); out=rt.directory/'libraries.json'
            saved=cli(rt, 'capture', '--root', rt.root, '--output', out); sha=digest(out); package=json.loads(out.read_text())
            check('package contains only referenced catalog closure, not an entire library', any(c['path']=='APPMSG' for c in package['catalog']) and not any(c['path'].startswith('APPMSG/UNSAVED') for c in package['catalog']))
            state=(rt.root/'.messages/state.json').read_bytes(); waits=json.loads((rt.root/'.messages/waits.json').read_text())
            app=rt.root/'APPMSG'; library=attrs(app); library_inode=app.stat().st_ino
            specs=['APPMSG/MAIL', 'APPMSG/LEGACY', 'APPMSG/ARGS', 'QGPL/KEPT', 'QGPL/MISSING']
            objects={spec:(attrs(rt.root/spec), (rt.root/spec).stat().st_ino) for spec in specs}
            independent={spec:(attrs(rt.root/spec), (rt.root/spec).stat().st_ino) for spec in ['QSYS', 'QGPL', 'QGPL/KEEPQ']}
            rt.start();check('live daemon blocks reviewed valid library recovery', restore(rt,out,sha,success=False).returncode!=0);rt.stop()
            app.rename(rt.directory/'old-library');(rt.root/'QGPL/MISSING').rename(rt.directory/'old-missing');(rt.root/'.messages').rename(rt.directory/'old-messages')
            absent=lambda:not app.exists() and not (rt.root/'.messages').exists() and not (rt.root/'QGPL/MISSING').exists()
            for flags in [(), ('--restore-msgq','--restore-msgf'), ('--restore-libraries',), ('--restore-libraries','--restore-msgq'), ('--restore-libraries','--restore-msgf')]:
                check('flags never infer missing library or object recovery: '+repr(flags), restore(rt,out,sha,flags,success=False).returncode!=0 and absent())
            alias=rt.root/'ALIAS';alias.mkdir(mode=0o700)
            for k,v in library.items(): os.setxattr(alias,k,v)
            check('library identity at another name is not adopted', restore(rt,out,sha,success=False).returncode!=0 and absent());alias.rmdir()
            private_write(app, b'unique occupied target')
            check('occupied library destination is not overwritten', restore(rt,out,sha,success=False).returncode!=0 and app.read_bytes()==b'unique occupied target' and not (rt.root/'.messages').exists());app.rename(rt.directory/'conflicting-target')
            for case in ['mode', 'security-xattr', 'authority', 'attribute', 'version', 'identity']:
                changed=copy.deepcopy(package);entry=next(c for c in changed['catalog'] if c['path']=='APPMSG')
                if case=='mode':entry['mode']=0o2755
                elif case=='security-xattr':entry['attributes']['security.capability']=[1]
                elif case=='authority':entry['attributes']['user.l400.auth.manifest']=list(b'broken')
                elif case=='attribute':entry['attributes']['user.l400.objattr']=list(b'OTHER')
                elif case=='version':entry['attributes']['user.l400.data.version']=list(b'999')
                else:entry['attributes']['user.l400.id']=list(b'')
                bad=rt.directory/f'bad-{case}.json';private_write(bad,json.dumps(changed).encode())
                check('unsupported library metadata rejected before publication: '+case, restore(rt,bad,digest(bad),success=False).returncode!=0 and absent() and not list((rt.root/'.catalog-stage').iterdir()) and not list((rt.root/'.catalog-pending').iterdir()))
            os.setxattr(rt.root/'QGPL','user.l400.text',b'library drift')
            check('existing independent library mismatch blocks recovery without repair', restore(rt,out,sha,success=False).returncode!=0 and absent() and os.getxattr(rt.root/'QGPL','user.l400.text')==b'library drift')
            os.setxattr(rt.root/'QGPL','user.l400.text',independent['QGPL'][0]['user.l400.text'])
            pending=rt.root/'.catalog-pending/fixture.json';private_write(pending,b'pending fixture')
            check('preexisting pending work blocks recovery', restore(rt,out,sha,success=False).returncode!=0 and absent() and pending.read_bytes()==b'pending fixture');pending.unlink()
            check('explicit recovery returns the original capture summary', restore(rt,out,sha)==saved)
            check('private library shell preserves logical metadata with new physical identity', attrs(app)==library and app.stat().st_mode&0o7777==0o700 and app.stat().st_ino!=library_inode)
            for spec,(before,inode) in objects.items():
                path=rt.root/spec
                check('carrier bytes, attributes and selective physical identity: '+spec, attrs(path)==before and path.read_bytes()==b'' and path.stat().st_mode&0o7777==0o600 and (path.stat().st_ino==inode)==(spec=='QGPL/KEPT'))
            check('independently restored libraries and existing queue stay intact', all((attrs(rt.root/spec),(rt.root/spec).stat().st_ino)==before for spec,before in independent.items()))
            check('uncaptured source stays in original copy and is not invented in recovered shell', not (app/'UNSAVED').exists() and (rt.directory/'old-library/UNSAVED/UNIQUE').read_text()=='Unique uncaptured source')
            check('messages and quarantined original remain byte-identical', (rt.root/'.messages/state.json').read_bytes()==state and (rt.directory/'old-messages/state.json').read_bytes()==state)
            rebound=json.loads((rt.root/'.messages/waits.json').read_text());anchor=(rt.root/'.messages').stat()
            check('wait anchor follows the actual recovered directory', (rebound['device'],rebound['inode'])==(anchor.st_dev,anchor.st_ino))
            for d in [waits,rebound]:d.pop('device');d.pop('inode')
            check('wait history and counters remain exact', waits==rebound)
            audits=[json.loads(p.read_text()) for p in (rt.root/'.catalog-audit').glob('*.json') if json.loads(p.read_text())['command']=='RSTMSGLIB']
            check('one intent publishes the library subtree, independent carrier, then messages', len(audits)==1 and len(audits[0]['actions'])==3 and audits[0]['actions'][0]['to']=='APPMSG' and audits[0]['actions'][-1]['to']=='.messages' and audits[0]['next']==3)
            check('repeat restore cannot overwrite recovered state', restore(rt,out,sha,success=False).returncode!=0 and (rt.root/'.messages/state.json').read_bytes()==state)
            rt.start()
            for (spec,key,arg),number in zip([('APPMSG/LEGACY','legacy',None),('APPMSG/ARGS','args','José'),('QGPL/KEPT','kept','東京'),('QGPL/MISSING','missing','extra')],original_numbers):
                check('definition retry keeps original number: '+spec, send(rt,spec,key,arg)==number)
            rt.call('CALL','PGM(QGPL/LIBCL)');rt.call('CALL','PGM(QGPL/LIBC)')
            check('actual C and CL retries do not replay effects', (rt.root/'.messages/state.json').read_bytes()==state)
            audit=records(rt.call('DSPAUD','CMD(RSTMSGLIB)','LIMIT(1)'))
            check('normal audit projects real-UID offline library recovery', len(audit)==1 and audit[0]['UID']==str(os.getuid()) and audit[0]['COMMAND']=='RSTMSGLIB' and 'APPMSG' in audit[0]['TARGET_OBJECTS'])
            number=send(rt,'QGPL/KEPT','after-recovery','new')
            check('restored allocator admits the next submission', int(number)==json.loads(state)['next_number'])
            rt.stop();rt.start()
            check('actual restart queries recovered definition and severity', records(rt.call('DSPMSG','MSGQ(APPMSG/MAIL)',f'MSGKEY({number})'))[0]['TEXT']=='Current new' and records(rt.call('DSPMSG','MSGQ(APPMSG/MAIL)',f'MSGKEY({number})'))[0]['SEV']=='40')
            report['primary_commands']=rt.calls;report['primary_runtime_log']=rt.runtime_log
        for cut in range(4):
            with PrivateRuntime(b) as rt:
                rt.call('CRTLIB','LIB(APPMSG)');rt.call('CRTMSGQ','MSGQ(APPMSG/MAIL)')
                for spec in ['APPMSG/DEFS','QGPL/MISSING']:
                    rt.call('CRTMSGF',f'MSGF({spec})');rt.call('ADDMSGD',f'MSGF({spec})','MSGID(APP0001)','MSGTYPE(*INFO)',"MSG('Replay')");send(rt,spec,'key-'+spec)
                rt.stop();out=rt.directory/'cut.json';cli(rt,'capture','--root',rt.root,'--output',out);sha=digest(out)
                (rt.root/'APPMSG').rename(rt.directory/'old-library');(rt.root/'QGPL/MISSING').rename(rt.directory/'old-missing');(rt.root/'.messages').rename(rt.directory/'old-messages')
                restore(rt,out,sha)
                audit_path=next(p for p in (rt.root/'.catalog-audit').glob('*.json') if json.loads(p.read_text())['command']=='RSTMSGLIB');operation=json.loads(audit_path.read_text());assert len(operation['actions'])==3
                state=(rt.root/'.messages/state.json').read_bytes();snap={p:attrs(rt.root/p) for p in ['APPMSG','APPMSG/MAIL','APPMSG/DEFS','QGPL/MISSING']}
                for action in operation['actions'][cut:]:
                    src=rt.root/action['from'];dst=rt.root/action['to'];src.parent.mkdir(parents=True,exist_ok=True,mode=0o700);dst.rename(src)
                audit_path.unlink();operation['next']=cut;pending=rt.root/'.catalog-pending'/f"{operation['id']}.json";private_write(pending,json.dumps(operation).encode())
                rt.start()
                check(f'daemon completes synthetic library/file/messages cut{cut}/3', not pending.exists() and (rt.root/'.messages/state.json').read_bytes()==state and all(attrs(rt.root/p)==value for p,value in snap.items()) and not list((rt.root/'.catalog-stage').iterdir()))
                check(f'messages remain queryable after directory recovery cut{cut}',len(records(rt.call('DSPMSG','MSGQ(APPMSG/MAIL)')))==2)
                rt.stop();rt.start()
                check(f'second startup is idempotent after directory cut{cut}',(rt.root/'.messages/state.json').read_bytes()==state)
                report['recovery_cases'].append({'synthetic_cut':cut,'commands':rt.calls,'runtime_log':rt.runtime_log,'qualification':'actual daemon replay of reconstructed intent,notphysicalpowerloss'})
        report['result']='PASS'
    finally:
        if rt:report['last_runtime_log']=rt.runtime_log
        args.evidence.parent.mkdir(parents=True,exist_ok=True);args.evidence.write_text(json.dumps(report,indent=2)+'\n')


if __name__=='__main__':main()
