#!/usr/bin/env python3
"""Cold message component capture/verify/fresh restore in an actual own-UID runtime."""
import argparse
import fcntl
import hashlib
import json
import os
from pathlib import Path
import subprocess
import time
from local_runtime_fixture import PrivateRuntime

WAIT_SOURCE = '''PGM
DCL VAR(&NUMBER) TYPE(*CHAR) LEN(32)
DCL VAR(&REPLY) TYPE(*CHAR) LEN(256)
DCL VAR(&STATE) TYPE(*CHAR) LEN(32)
SNDPGMMSG TOMSGQ(QGPL/BACKQ) MSGTYPE(*INQ) KEY(BACKWAIT) MSG('WAIT-BACKUP') SEV(22) KEYVAR(&NUMBER)
L400WAITMSG MSGQ(QGPL/BACKQ) MSGKEY(&NUMBER) WAIT(1) RPY(&REPLY) STATE(&STATE)
ENDPGM
'''


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--bin-dir', type=Path, required=True)
    parser.add_argument('--evidence', type=Path, required=True)
    args = parser.parse_args()
    if args.evidence.exists():
        parser.error('Preserve existing evidence')
    b = args.bin_dir.resolve()
    report = {'result': 'FAIL', 'scope': 'Actual own-UID private runtime, synthetic INFO/inquiry/ACK/retired/severity and real batch wait history, offline same-domain message component capture/verify/absent restore/new physical inode/startup/retry. No foreignUID execution, cross-domain/system/PG-coordinated backup, immutable signature, power-loss, installed ISO, ARM64/full/cgroups/Oracle acceptance', 'checks': [], 'operations': [], 'binaries_sha256': {name: hashlib.sha256((b / name).read_bytes()).hexdigest() for name in ['l400-message-backup', 'l400-runtime', 'l400cmd', 'clc', 'libl400.a']}}
    runtime = None

    def check(label, value):
        report['checks'].append({'label': label, 'status': 'PASS' if value else 'FAIL'})
        if not value:
            raise AssertionError(label)
        print('PASS', label, flush=True)

    def row(response):
        table = response['tables'][0]
        return dict(zip(table['columns'], table['rows'][0]))

    try:
        with PrivateRuntime(b) as runtime:
            call = runtime.call
            component = runtime.root / '.messages'
            state_path = component / 'state.json'
            waits_path = component / 'waits.json'
            output = runtime.directory / 'messages.json'
            bad_output = runtime.directory / 'blocked.json'

            def cli(operation, *fields, success=True):
                env = dict(runtime.env, L400_USER_PROFILE='FORGED', L400_ROOT='/not-selected')
                command = [str(b / 'l400-message-backup'), operation, *map(str, fields)]
                done = subprocess.run(command, env=env, capture_output=True, text=True, timeout=20)
                report['operations'].append({'command': command, 'exit': done.returncode, 'stdout': done.stdout, 'stderr': done.stderr})
                if (done.returncode == 0) != success:
                    raise AssertionError(report['operations'][-1])
                return json.loads(done.stdout) if success else done

            def capture(path=output, success=True):
                return cli('capture', '--root', runtime.root, '--output', path, success=success)

            call('CRTMSGQ', 'MSGQ(QGPL/BACKQ)')
            retired_number = row(call('SNDPGMMSG', 'TOMSGQ(QGPL/BACKQ)', 'MSGTYPE(*INFO)', 'KEY(RETIRED)', 'MSG(RETIRED-BACKUP-SECRET)', 'SEV(99)'))['NUMBER']
            call('L400ACKMSG', 'MSGQ(QGPL/BACKQ)', f'MSGKEY({retired_number})', 'KEY(ACK)')
            call('L400DLTMSG', 'MSGQ(QGPL/BACKQ)', f'MSGKEY({retired_number})', 'KEY(REMOVE)')
            live_number = row(call('SNDPGMMSG', 'TOMSGQ(QGPL/BACKQ)', 'MSGTYPE(*INFO)', 'KEY(LIVE)', 'MSG(LIVE-BACKUP-SECRET)', 'SEV(40)'))['NUMBER']
            runtime.compile_member('BACKWAIT', WAIT_SOURCE)
            job = call('SBMJOB', 'CMD(CALL PGM(QGPL/BACKWAIT))')['message'].split()[1]
            deadline = time.monotonic() + 12
            while runtime.state()['jobs'][job]['state'] not in ['Completed', 'Failed', 'Interrupted', 'Cancelled']:
                if time.monotonic() > deadline:
                    raise TimeoutError('actual wait fixture job')
                time.sleep(.05)
            check('real own-UID compiled batch records finite message wait history', waits_path.exists() and any(a['job'] == int(job) and a['state'] == 'Timeout' and a['uid'] == os.getuid() for a in json.loads(waits_path.read_text())['attempts']))
            denied = capture(success=False)
            check('live root lease prevents capture before output publication', denied.returncode != 0 and not output.exists())
            before_messages = state_path.read_bytes()
            before_waits = waits_path.read_bytes()
            original_state = json.loads(before_messages)
            runtime.stop()
            before_messages = state_path.read_bytes(); before_waits = waits_path.read_bytes()
            with (component / '.runtime.lock').open('r+b') as owner:
                fcntl.flock(owner, fcntl.LOCK_EX | fcntl.LOCK_NB)
                denied = capture(success=False)
                check('actual independent message store lease blocks cold capture', denied.returncode != 0 and not output.exists())
            result = capture()
            sha = hashlib.sha256(output.read_bytes()).hexdigest()
            check('cold capture reports actual schemas counts and caller-reviewable SHA256', result['sha256'] == sha and result['schema'] == 9 and result['messages'] == len(original_state['inquiries']) and result['retired'] == 1 and result['wait_attempts'] >= 1 and result['stored_waiting'] == 0)
            check('capture never rewrites source message or wait files', state_path.read_bytes() == before_messages and waits_path.read_bytes() == before_waits)
            check('summary exposes no private message text or dedup keys', 'BACKUP-SECRET' not in json.dumps(result) and 'RETIRED' not in json.dumps(result))
            verified = cli('verify', '--input', output, '--sha256', sha)
            check('standalone verify agrees exactly with captured metadata', verified == result)
            denied = cli('verify', '--input', output, '--sha256', '0' * 64, success=False)
            check('wrong reviewed digest fails without rewriting input', denied.returncode != 0 and hashlib.sha256(output.read_bytes()).hexdigest() == sha)
            denied = capture(success=False)
            check('existing backup file cannot be clobbered', denied.returncode != 0 and hashlib.sha256(output.read_bytes()).hexdigest() == sha)
            denied = cli('restore', '--root', runtime.root, '--input', output, '--sha256', sha, success=False)
            check('existing component cannot be overwritten or adopted', denied.returncode != 0 and state_path.read_bytes() == before_messages)
            original = output.read_bytes()
            for case in ['format', 'boot', 'severity', 'wait-anchor', 'path']:
                package = json.loads(original)
                if case == 'format':
                    package['format'] = 2
                elif case == 'boot':
                    package['identity']['boot'] = 'wrong-boot'
                elif case == 'severity':
                    state = json.loads(package['state']); state['inquiries'][0]['severity'] = 100; package['state'] = json.dumps(state)
                elif case == 'wait-anchor':
                    package['source_inode'] += 1
                else:
                    package['catalog'][0]['path'] = '../ESCAPE'
                changed = json.dumps(package).encode(); bad = runtime.directory / 'tampered.json'; bad.write_bytes(changed); bad.chmod(0o600)
                denied = cli('verify', '--input', bad, '--sha256', hashlib.sha256(changed).hexdigest(), success=False)
                check('self-consistent hash cannot hide invalid package semantics: ' + case, denied.returncode != 0 and bad.read_bytes() == changed)
            alias = runtime.directory / 'alias.json'; os.link(output, alias)
            check('hardlinked package is refused', cli('verify', '--input', output, '--sha256', sha, success=False).returncode != 0)
            alias.unlink()
            output.chmod(0o644)
            check('public package is refused without chmod repair', cli('verify', '--input', output, '--sha256', sha, success=False).returncode != 0 and output.stat().st_mode & 0o777 == 0o644)
            output.chmod(0o600)
            state_path.chmod(0o644)
            check('nonprivate source snapshot fails without output or repair', capture(bad_output, success=False).returncode != 0 and not bad_output.exists() and state_path.stat().st_mode & 0o777 == 0o644)
            state_path.chmod(0o600)
            unknown = component / 'unhandled'; unknown.write_bytes(b'preserve'); unknown.chmod(0o600)
            check('unknown component entry is preserved and blocks capture', capture(bad_output, success=False).returncode != 0 and unknown.read_bytes() == b'preserve' and not bad_output.exists())
            unknown.unlink()
            pending = runtime.root / '.catalog-pending/intent.json'; pending.write_bytes(b'pending'); pending.chmod(0o600)
            check('pending catalog intent blocks capture without recovery or repair', capture(bad_output, success=False).returncode != 0 and pending.read_bytes() == b'pending' and not bad_output.exists())
            pending.unlink()
            changed_waits = json.loads(before_waits); changed_waits['attempts'][0]['message'] = 999999
            bad_waits = json.dumps(changed_waits).encode(); waits_path.write_bytes(bad_waits)
            check('dangling wait reference blocks capture and remains untouched', capture(bad_output, success=False).returncode != 0 and waits_path.read_bytes() == bad_waits and not bad_output.exists())
            waits_path.write_bytes(before_waits)
            old_binding = (component.stat().st_dev, component.stat().st_ino)
            saved = runtime.directory / 'saved-message-component'; component.rename(saved)
            restored = cli('restore', '--root', runtime.root, '--input', output, '--sha256', sha)
            check('fresh explicit restore returns same logical summary and raw message bytes', restored == result and state_path.read_bytes() == before_messages)
            rebound = json.loads(waits_path.read_text()); historical = json.loads(before_waits)
            check('fresh physical inode differs and wait anchor targets actual restored directory', component.stat().st_ino != old_binding[1] and rebound['device'] == component.stat().st_dev and rebound['inode'] == component.stat().st_ino)
            for document in [rebound, historical]:
                document.pop('device'); document.pop('inode')
            check('explicit rebind preserves every wait attempt state identity and counter', rebound == historical)
            check('original quarantined fixture component remains byte-identical', (saved / 'state.json').read_bytes() == before_messages and (saved / 'waits.json').read_bytes() == before_waits)
            runtime.start()
            check('actual runtime reopens restored waits and message history successfully', state_path.read_bytes() == before_messages and json.loads(waits_path.read_text())['attempts'] == historical['attempts'])
            after = row(call('DSPMSG', 'MSGQ(QGPL/BACKQ)', f'MSGKEY({live_number})'))
            check('authenticated query preserves live severity text and original sender', after['SEV'] == '40' and after['TEXT'] == 'LIVE-BACKUP-SECRET' and after['FROM_UID'] == str(os.getuid()))
            retried = row(call('SNDPGMMSG', 'TOMSGQ(QGPL/BACKQ)', 'MSGTYPE(*INFO)', 'KEY(RETIRED)', 'MSG(RETIRED-BACKUP-SECRET)', 'SEV(99)'))
            check('restored retired receipt returns original REMOVED number without replay', retried == {'NUMBER': retired_number, 'STATE': 'REMOVED'})
            new = row(call('SNDPGMMSG', 'TOMSGQ(QGPL/BACKQ)', 'MSGTYPE(*INFO)', 'KEY(AFTER)', 'MSG(AFTER-RESTORE)'))
            check('restored allocator resumes exactly at saved next number', int(new['NUMBER']) == original_state['next_number'])
            report['result'] = 'PASS'
    finally:
        if runtime:
            report['commands'] = runtime.calls; report['runtime_log'] = runtime.runtime_log
        args.evidence.parent.mkdir(parents=True, exist_ok=True)
        args.evidence.write_text(json.dumps(report, indent=2) + '\n')


if __name__ == '__main__':
    main()
