#!/usr/bin/env python3
"""Private own-UID MSGQ/MSGF restore and refusal to replay pending catalog intents."""
import argparse
import copy
import hashlib
import json
import os
from pathlib import Path
import subprocess
import time
from local_runtime_fixture import PrivateRuntime


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def private_write(path, data):
    fd = os.open(path, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600)
    with os.fdopen(fd, 'wb') as f:
        f.write(data); f.flush(); os.fsync(f.fileno())


def attrs(path):
    return {k: os.getxattr(path, k) for k in os.listxattr(path)}


def retained_snapshot(root):
    snapshot = {}
    for name in ['.catalog-pending', '.catalog-stage', '.catalog-audit', '.messages', 'QGPL']:
        base = root / name
        if not base.exists() and not base.is_symlink():
            continue
        for path in [base, *base.rglob('*')]:
            if path.is_symlink() or not (path.is_file() or path.is_dir()):
                raise AssertionError(f"Unexpected retained object {path}")
            metadata = path.stat()
            snapshot[path.relative_to(root)] = (
                metadata.st_dev, metadata.st_ino, metadata.st_mode, attrs(path),
                path.read_bytes() if path.is_file() else None,
            )
    return snapshot


def records(response):
    t = response['tables'][0]
    return [dict(zip(t['columns'], r)) for r in t['rows']]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--bin-dir', type=Path, required=True)
    parser.add_argument('--evidence', type=Path, required=True)
    args = parser.parse_args()
    if args.evidence.exists(): parser.error('Preserve existing evidence')
    b = args.bin_dir.resolve()
    report = {'result': 'FAIL', 'scope': 'Same-UID offline MSGQ/MSGF and message restore with C, CL and finite batch wait. Interrupted catalog operations are retained for offline inspection at every synthetic Move boundary. No automatic recovery, physical power loss, foreign UID, full, ARM64, installed ISO, PostgreSQL or Oracle qualification.', 'checks': [], 'operations': [], 'retention_cases': [], 'binaries_sha256': {n: digest(b/n) for n in ['l400-runtime', 'l400-message-backup', 'l400cmd', 'clc', 'c400c', 'libl400.a']}}
    rt = None

    def check(label, ok):
        report['checks'].append({'label': label, 'status': 'PASS' if ok else 'FAIL'})
        print(('PASS ' if ok else 'FAIL ') + label, flush=True)
        if not ok: raise AssertionError(label)

    def cli(rt, op, *fields, success=True):
        argv = [str(b/'l400-message-backup'), op, *map(str, fields)]
        p = subprocess.run(argv, env=dict(rt.env, L400_ROOT='/not-selected', L400_USER_PROFILE='FORGED'), capture_output=True, text=True, timeout=20)
        report['operations'].append({'argv': argv, 'exit': p.returncode, 'stdout': p.stdout, 'stderr': p.stderr})
        if (p.returncode == 0) != success: raise AssertionError(report['operations'][-1])
        return json.loads(p.stdout) if success else p

    def restore(rt, path, sha, explicit=True, success=True):
        return cli(rt, 'restore', '--root', rt.root, '--input', path, '--sha256', sha, *(['--restore-msgf', '--restore-msgq'] if explicit else []), success=success)

    def send(rt, file, key, argument=None):
        return records(rt.call('SNDPGMMSG', 'TOMSGQ(QGPL/RESTQ)', f'MSGF(QGPL/{file})', 'MSGID(APP0001)', f'KEY({key})', *([f"ARG1('{argument}')"] if argument is not None else [])))[0]['NUMBER']

    try:
        with PrivateRuntime(b) as rt:
            rt.call('CRTMSGQ', 'MSGQ(QGPL/RESTQ)')
            rt.call('CRTMSGQ', 'MSGQ(QGPL/KEEPQ)')
            rt.call('SNDPGMMSG', 'TOMSGQ(QGPL/KEEPQ)', 'MSGTYPE(*INFO)', "MSG('Keep exact existing queue')", 'KEY(kept)')
            for name in ['LEGACY', 'VARIABLE', 'CURRENT']:
                rt.call('CRTMSGF', f'MSGF(QGPL/{name})')
            rt.call('ADDMSGD', 'MSGF(QGPL/CURRENT)', 'MSGID(APP0001)', 'MSGTYPE(*DIAG)', "MSG('Current {1}')", 'PARMS(1)', 'SEV(40)')
            rt.stop()
            os.setxattr(rt.root/'QGPL/LEGACY', 'user.l400.message_file', b'{ "version":1,"definitions":[{"id":"APP0001","kind":"*INFO","text":"Legacy"}]}')
            os.setxattr(rt.root/'QGPL/VARIABLE', 'user.l400.message_file', b'{"version":2,"definitions":[{"id":"APP0001","kind":"*INQ","text":"Variable {1}","parameters":1}]}')
            rt.start()
            numbers = [send(rt, 'LEGACY', 'legacy'), send(rt, 'VARIABLE', 'variable', 'José'), send(rt, 'CURRENT', 'current', '東京')]
            rt.call('SNDRPY', 'MSGQ(QGPL/RESTQ)', f'MSGKEY({numbers[1]})', 'RPY(answer)', 'KEY(reply)')
            cl = 'PGM\nSNDPGMMSG TOMSGQ(QGPL/RESTQ) MSGF(QGPL/VARIABLE) MSGID(APP0001) ARG1(CL) KEY(cl-defined)\nENDPGM\n'
            rt.compile_member('RESTCL', cl); rt.call('CALL', 'PGM(QGPL/RESTCL)')
            c = '#include <string.h>\nextern unsigned int l400_command_buffer(const unsigned char*,unsigned int);\nint main(void){const char*s="SNDPGMMSG TOMSGQ(QGPL/RESTQ) MSGF(QGPL/CURRENT) MSGID(APP0001) ARG1(C) KEY(c-defined)";return l400_command_buffer((const unsigned char*)s,(unsigned int)strlen(s))?10:0;}\n'
            rt.compile_member('RESTC', c, 'C'); rt.call('CALL', 'PGM(QGPL/RESTC)')
            wait = "PGM\nDCL VAR(&NUMBER) TYPE(*CHAR) LEN(32)\nDCL VAR(&REPLY) TYPE(*CHAR) LEN(256)\nDCL VAR(&STATE) TYPE(*CHAR) LEN(32)\nSNDPGMMSG TOMSGQ(QGPL/RESTQ) MSGF(QGPL/VARIABLE) MSGID(APP0001) ARG1(WAIT) KEY(wait-defined) KEYVAR(&NUMBER)\nL400WAITMSG MSGQ(QGPL/RESTQ) MSGKEY(&NUMBER) WAIT(1) RPY(&REPLY) STATE(&STATE)\nENDPGM\n"
            rt.compile_member('RESTWAIT', wait)
            job = rt.call('SBMJOB', 'CMD(CALL PGM(QGPL/RESTWAIT))')['message'].split()[1]
            deadline = time.monotonic()+12
            while rt.state()['jobs'][job]['state'] not in ['Completed', 'Failed', 'Interrupted', 'Cancelled']:
                if time.monotonic()>deadline: raise TimeoutError('owned finite wait job')
                time.sleep(.05)
            check('actual compiled finite batch wait is recorded before cold recovery', rt.state()['jobs'][job]['state']=='Completed' and any(a['state']=='Timeout' for a in json.loads((rt.root/'.messages/waits.json').read_text())['attempts']))
            out = rt.directory/'messages.json'
            check('invalid input is refused before recovery writes', restore(rt, out, '0'*64, success=False).returncode != 0)
            rt.stop()
            saved = cli(rt, 'capture', '--root', rt.root, '--output', out); sha = digest(out); package = json.loads(out.read_text())
            rt.start(); before_live=(rt.root/'.messages/state.json').read_bytes()
            check('actual live root lease blocks reviewed valid recovery without writes', restore(rt,out,sha,success=False).returncode!=0 and (rt.root/'.messages/state.json').read_bytes()==before_live)
            rt.stop()
            state = (rt.root/'.messages/state.json').read_bytes(); waits = json.loads((rt.root/'.messages/waits.json').read_text())
            original = {n: (attrs(rt.root/f'QGPL/{n}'), (rt.root/f'QGPL/{n}').stat().st_ino) for n in ['LEGACY', 'VARIABLE', 'CURRENT', 'RESTQ']}
            queue = attrs(rt.root/'QGPL/RESTQ'); kept_queue=(attrs(rt.root/'QGPL/KEEPQ'), (rt.root/'QGPL/KEEPQ').stat().st_ino); libs = {n: attrs(rt.root/n) for n in ['QSYS', 'QGPL']}
            (rt.root/'.messages').rename(rt.directory/'old-messages')
            for name in ['LEGACY', 'CURRENT', 'RESTQ']: (rt.root/f'QGPL/{name}').rename(rt.directory/f'old-{name}')
            def absent(): return not (rt.root/'.messages').exists() and not (rt.root/'QGPL/LEGACY').exists() and not (rt.root/'QGPL/CURRENT').exists() and not (rt.root/'QGPL/RESTQ').exists()
            check('default restore remains strict with missing MSGF', restore(rt, out, sha, explicit=False, success=False).returncode!=0 and absent())
            alias = rt.root/'QGPL/ALIAS'; private_write(alias, b'')
            for k,v in original['LEGACY'][0].items(): os.setxattr(alias,k,v)
            check('same source identity at another name cannot be adopted', restore(rt,out,sha,success=False).returncode!=0 and absent()); alias.unlink()
            private_write(alias, b'')
            for k,v in original['RESTQ'][0].items(): os.setxattr(alias,k,v)
            check('relocated missing queue identity cannot be adopted', restore(rt,out,sha,success=False).returncode!=0 and absent()); alias.unlink()
            private_write(alias, b'')
            os.setxattr(alias, 'user.l400.objtype', b'*PGM'); os.setxattr(alias, 'user.l400.id', original['RESTQ'][0]['user.l400.id'])
            check('missing queue identity occupied by a different object type is rejected', restore(rt,out,sha,success=False).returncode!=0 and absent()); alias.unlink()
            check('MSGF option alone cannot restore a missing queue', cli(rt,'restore','--root',rt.root,'--input',out,'--sha256',sha,'--restore-msgf',success=False).returncode!=0 and absent())
            check('MSGQ option alone cannot restore missing definitions', cli(rt,'restore','--root',rt.root,'--input',out,'--sha256',sha,'--restore-msgq',success=False).returncode!=0 and absent())
            conflict = rt.root/'QGPL/LEGACY'; private_write(conflict,b'unique competing object')
            check('occupied canonical path never gets overwritten', restore(rt,out,sha,success=False).returncode!=0 and conflict.read_bytes()==b'unique competing object' and not (rt.root/'.messages').exists()); conflict.rename(rt.directory/'competing-fixture')
            for case in ['suid', 'security-xattr', 'authority-projection', 'legacy-format']:
                changed=copy.deepcopy(package); i=next(i for i,c in enumerate(changed['catalog']) if c['path']=='QGPL/CURRENT')
                if case=='suid': changed['catalog'][i]['mode']=0o4600
                elif case=='security-xattr': changed['catalog'][i]['attributes']['security.capability']=[1]
                elif case=='authority-projection': changed['catalog'][i]['attributes']['user.l400.auth.manifest']=list(b'broken private fixture')
                else:
                    changed['format']=1; changed['catalog']=[c for c in changed['catalog'] if c['attributes'].get('user.l400.objtype')!=list(b'*MSGF')]
                bad=rt.directory/f'bad-{case}.json';private_write(bad,json.dumps(changed).encode())
                check('explicit restore refuses unsupported reviewed metadata without final publication: '+case, restore(rt,bad,digest(bad),success=False).returncode!=0 and absent() and not list((rt.root/'.catalog-stage').iterdir()) and not list((rt.root/'.catalog-pending').iterdir()))
            for case in ['nonempty', 'size', 'type-attribute', 'auth-manifest', 'data-version']:
                changed=copy.deepcopy(package); entry=next(c for c in changed['catalog'] if c['path']=='QGPL/RESTQ')
                if case=='nonempty': entry['content']=hashlib.sha256(b'unrecorded nonempty queue carrier').hexdigest()
                elif case=='size': entry['attributes']['user.l400.size']=list(b'1')
                elif case=='type-attribute': entry['attributes']['user.l400.objattr']=list(b'OTHER')
                elif case=='auth-manifest': entry['attributes']['user.l400.auth.manifest']=list(b'broken')
                else: entry['attributes']['user.l400.data.version']=list(b'999')
                bad=rt.directory/f'bad-queue-{case}.json';private_write(bad,json.dumps(changed).encode())
                check('queue recovery refuses incomplete or inconsistent reviewed metadata: '+case, restore(rt,bad,digest(bad),success=False).returncode!=0 and absent() and not list((rt.root/'.catalog-stage').iterdir()) and not list((rt.root/'.catalog-pending').iterdir()))
            os.setxattr(rt.root/'QGPL','user.l400.text',b'synthetic library drift')
            check('independently restored library mismatch is not repaired', restore(rt,out,sha,success=False).returncode!=0 and absent() and os.getxattr(rt.root/'QGPL','user.l400.text')==b'synthetic library drift')
            os.setxattr(rt.root/'QGPL','user.l400.text',libs['QGPL']['user.l400.text'])
            pending=rt.root/'.catalog-pending/fixture.json';private_write(pending,b'pending fixture')
            check('preexisting pending work blocks recovery without repair', restore(rt,out,sha,success=False).returncode!=0 and absent() and pending.read_bytes()==b'pending fixture');pending.unlink()
            check('explicit recovery returns the exact capture summary', restore(rt,out,sha)==saved)
            for name,(before,inode) in original.items():
                path=rt.root/f'QGPL/{name}'
                check('raw format/ID/authority metadata preserved: '+name, attrs(path)==before and path.read_bytes()==b'')
                check('physical identity changes only for absent restored objects: '+name, (path.stat().st_ino==inode)==(name=='VARIABLE') and path.stat().st_mode&0o7777==0o600)
            check('message state and quarantined original stay byte-identical', (rt.root/'.messages/state.json').read_bytes()==state and (rt.directory/'old-messages/state.json').read_bytes()==state)
            rebound=json.loads((rt.root/'.messages/waits.json').read_text()); binding=(rt.root/'.messages').stat()
            check('wait registry anchor names actual restored directory', rebound['device']==binding.st_dev and rebound['inode']==binding.st_ino)
            for d in [waits,rebound]: d.pop('device');d.pop('inode')
            check('all wait histories/counters are preserved through joint publication', waits==rebound)
            check('queues and independently restored libraries unchanged', attrs(rt.root/'QGPL/RESTQ')==queue and (attrs(rt.root/'QGPL/KEEPQ'), (rt.root/'QGPL/KEEPQ').stat().st_ino)==kept_queue and all(attrs(rt.root/n)==v for n,v in libs.items()))
            audits=[]
            for p in (rt.root/'.catalog-audit').glob('*.json'):
                d=json.loads(p.read_text())
                if d['command']=='RSTMSGQ': audits.append(d)
            check('one completed intent moves absent MSGQ and two MSGFs then messages last', len(audits)==1 and len(audits[0]['actions'])==4 and audits[0]['actions'][-1]['to']=='.messages' and audits[0]['next']==4 and audits[0]['job']=='0'*32)
            before=(rt.root/'.messages/state.json').read_bytes()
            check('repeat restore cannot overwrite recovered component', restore(rt,out,sha,success=False).returncode!=0 and (rt.root/'.messages/state.json').read_bytes()==before and digest(out)==sha)
            rt.start()
            for name,key,arg,number in [('LEGACY','legacy',None,numbers[0]),('VARIABLE','variable','José',numbers[1]),('CURRENT','current','東京',numbers[2])]:
                check('actual definition-backed retry resumes original number: '+name, send(rt,name,key,arg)==number)
            rt.call('CALL','PGM(QGPL/RESTCL)');rt.call('CALL','PGM(QGPL/RESTC)')
            check('actual C/CL retries do not replay message effects', (rt.root/'.messages/state.json').read_bytes()==before)
            audit=records(rt.call('DSPAUD','CMD(RSTMSGQ)','LIMIT(1)'))
            check('normal audit view admits actual-UID offline restore without source payload', len(audit)==1 and audit[0]['UID']==str(os.getuid()) and audit[0]['COMMAND']=='RSTMSGQ' and 'CURRENT' in audit[0]['TARGET_OBJECTS'])
            number=send(rt,'CURRENT','after-recovery','new')
            check('restored allocator admits next submission', int(number)==json.loads(state)['next_number'])
            rt.stop();rt.start()
            check('actual restart queries recovered severity and text', records(rt.call('DSPMSG','MSGQ(QGPL/RESTQ)',f'MSGKEY({number})'))[0]['TEXT']=='Current new' and records(rt.call('DSPMSG','MSGQ(QGPL/RESTQ)',f'MSGKEY({number})'))[0]['SEV']=='40')
            report['primary_commands']=rt.calls;report['primary_runtime_log']=rt.runtime_log
        with PrivateRuntime(b) as rt:
            rt.call('CRTMSGQ','MSGQ(QGPL/HISTORY)')
            old=records(rt.call('SNDPGMMSG','TOMSGQ(QGPL/HISTORY)','MSGTYPE(*INFO)',"MSG('Retired history only')",'KEY(retired)'))[0]['NUMBER']
            rt.call('L400ACKMSG','MSGQ(QGPL/HISTORY)',f'MSGKEY({old})','KEY(ack)')
            rt.call('L400DLTMSG','MSGQ(QGPL/HISTORY)',f'MSGKEY({old})','KEY(remove)')
            rt.stop();out=rt.directory/'retired.json';saved=cli(rt,'capture','--root',rt.root,'--output',out);sha=digest(out)
            state=(rt.root/'.messages/state.json').read_bytes();before=attrs(rt.root/'QGPL/HISTORY')
            check('capture includes MSGQ needed only by retired receipts', saved['messages']==0 and saved['retired']==1 and saved['definition_files']==0 and any(c['path']=='QGPL/HISTORY' for c in json.loads(out.read_text())['catalog']))
            (rt.root/'.messages').rename(rt.directory/'old-messages');(rt.root/'QGPL/HISTORY').rename(rt.directory/'old-queue')
            check('queue-only option restores retired-only queue without MSGF inference', cli(rt,'restore','--root',rt.root,'--input',out,'--sha256',sha,'--restore-msgq')==saved and attrs(rt.root/'QGPL/HISTORY')==before and (rt.root/'.messages/state.json').read_bytes()==state)
            rt.start();check('retired receipt is not resurrected on actual restart', not records(rt.call('DSPMSG','MSGQ(QGPL/HISTORY)')))
            new=records(rt.call('SNDPGMMSG','TOMSGQ(QGPL/HISTORY)','MSGTYPE(*INFO)',"MSG('Next message')",'KEY(next)'))[0]['NUMBER']
            check('restored retired-only queue accepts next allocated message', int(new)==json.loads(state)['next_number'])
        for cut in range(5):
            with PrivateRuntime(b) as rt:
                rt.call('CRTMSGQ','MSGQ(QGPL/RESTQ)')
                for name in ['FIRST','SECOND']:
                    rt.call('CRTMSGF',f'MSGF(QGPL/{name})');rt.call('ADDMSGD',f'MSGF(QGPL/{name})','MSGID(APP0001)','MSGTYPE(*INFO)',f"MSG('Replay {name}')");send(rt,name,'key-'+name)
                rt.stop();out=rt.directory/'cut.json';saved=cli(rt,'capture','--root',rt.root,'--output',out);sha=digest(out)
                (rt.root/'.messages').rename(rt.directory/'old-messages')
                for name in ['FIRST','SECOND','RESTQ']: (rt.root/f'QGPL/{name}').rename(rt.directory/f'old-{name}')
                restore(rt,out,sha)
                audit_path=next(p for p in (rt.root/'.catalog-audit').glob('*.json') if json.loads(p.read_text())['command']=='RSTMSGQ');operation=json.loads(audit_path.read_text());assert len(operation['actions'])==4
                for action in operation['actions'][cut:]:
                    src=rt.root/action['from'];dst=rt.root/action['to'];src.parent.mkdir(parents=True,exist_ok=True,mode=0o700);dst.rename(src)
                audit_path.unlink();operation['next']=cut;pending=rt.root/'.catalog-pending'/f"{operation['id']}.json";private_write(pending,json.dumps(operation).encode())
                before = retained_snapshot(rt.root)
                refusals = []
                for attempt in (1, 2):
                    endpoint = rt.directory / f'pending-{attempt}.sock'
                    result = subprocess.run(
                        [str(b / 'l400-runtime'), '--root', str(rt.root), '--socket', str(endpoint),
                         '--toolchain-config', str(rt.config)],
                        env=rt.env, capture_output=True, text=True, timeout=15,
                    )
                    check(f'cut {cut}/4, startup {attempt} refuses pending intent before serving',
                          result.returncode > 0 and 'automatic replay and deletion disabled' in result.stderr
                          and 'runtime ready' not in result.stdout and not endpoint.exists())
                    check(f'cut {cut}/4, startup {attempt} preserves pending bytes, objects and audit',
                          pending.is_file() and not audit_path.exists() and retained_snapshot(rt.root) == before)
                    refusals.append(result.stderr.strip())
                report['retention_cases'].append({
                    'synthetic_cut': cut, 'status': 'PENDING_OFFLINE_INSPECTION',
                    'pending_sha256': digest(pending), 'refusals': refusals,
                })
        report['result']='PASS'
    finally:
        if rt: report['last_runtime_log']=rt.runtime_log
        args.evidence.parent.mkdir(parents=True,exist_ok=True);args.evidence.write_text(json.dumps(report,indent=2)+'\n')


if __name__=='__main__': main()
