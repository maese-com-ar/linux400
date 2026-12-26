#!/usr/bin/env python3
"""Find a historical session ID in CLI output, then inspect its classified events."""
import argparse
import json
import os
from pathlib import Path
import re
import subprocess
from command_schema import command_schema
from local_runtime_fixture import PrivateRuntime
from test_runtime_database import Session


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--bin-dir', type=Path, required=True)
    parser.add_argument('--evidence', type=Path, required=True)
    args = parser.parse_args()
    if args.evidence.exists():
        parser.error('Preserve existing evidence')
    report = {'result': 'FAIL', 'scope': 'Actual existing UID, private runtime, CLI own-history discovery to selected classified events. No service/schema/ABI change, process/host metric collection, foreign account, root/security change, remote service, PG/Oracle, ISO/full/ARM64 or physical reboot.', 'checks': [], 'cli': []}
    runtime = None

    def check(label, passed):
        report['checks'].append({'label': label, 'status': 'PASS' if passed else 'FAIL'})
        if not passed:
            raise AssertionError(label)
        print('PASS', label, flush=True)

    def ids(text):
        return re.findall(r'(?m)^([a-f0-9]{32})\t', text)

    try:
        with PrivateRuntime(args.bin_dir) as runtime:
            uid, profile = runtime.session.info['uid'], runtime.session.info['profile']
            check('authenticated actual existing UID and NSS profile', uid == os.getuid() and profile == __import__('pwd').getpwuid(uid).pw_name.upper())
            peer = Session(runtime.endpoint)
            peer_id = peer.info['job_id']
            failed = peer.call('DSPCMD', 'CMD(NOSUCHCMD)', succeeds=False, structured=True)
            peer.close()
            check('real peer failed command has a recorded nonzero CPF', failed['code'] != 'CPF0000')
            env = dict(runtime.env, L400_RUNTIME_SOCKET=str(runtime.endpoint), L400_USER='QSECOFR')
            env.pop('L400_RUNTIME_FD', None)

            def cli(*fields, success=True, selected_env=None):
                command = [str(runtime.binaries / 'l400cmd'), *fields]
                done = subprocess.run(command, env=selected_env or env, capture_output=True, text=True, timeout=10)
                report['cli'].append({'command': fields, 'exit': done.returncode, 'stdout': done.stdout, 'stderr': done.stderr})
                check('CLI exit status matches result: ' + ' '.join(fields), (done.returncode == 0) == success)
                return done

            listed = cli('L400DSPSESSIONLOG', 'SESSION(*ALL)', 'CLASS(*ERROR)')
            found = ids(listed.stdout)
            check('CLI exposes discoverable error session ID instead of only response summary', found == [peer_id])
            check('CLI inventory prints existing CLASS and MATCHES columns', 'SESSION\tUID\tPROFILE\tCLOSURE\tEVENTS\tPENDING\tCLASS\tMATCHES' in listed.stdout)
            rows = [line.split('\t') for line in listed.stdout.splitlines() if re.match(r'^[a-f0-9]{32}\t', line)]
            check('ambient USER cannot change rendered historical owner', all(row[1] == str(uid) and row[2] == profile for row in rows))
            selected = found[0]
            exact = cli('L400DSPSESSIONLOG', f'SESSION({selected})', 'CLASS(*ERROR)')
            check('CLI-selected ID exposes original classified CPF and command row', failed['code'] in exact.stdout and 'DSPCMD' in exact.stdout and 'SEQUENCE\tREQUEST\tCOMMAND\tDEPTH\tCODE\tCLASS\tREFERENCE' in exact.stdout)
            info = cli('L400DSPSESSIONLOG', 'SESSION(*ALL)', 'CLASS(*INFO)')
            check('information inventory remains separately discoverable in CLI', peer_id in ids(info.stdout))
            pending = cli('L400DSPSESSIONLOG', 'SESSION(*CURRENT)', 'CLASS(*PENDING)')
            check('pending event rows retain explicit NULL outcome', '<NULL>' in pending.stdout and 'CALL' not in pending.stdout and '*PENDING' in pending.stdout)
            empty = cli('L400DSPSESSIONLOG', 'SESSION(*ALL)', 'CLASS(*ERROR)', 'FROM(999999)')
            check('empty CLI page retains columns without fabricating session rows', not ids(empty.stdout) and 'SESSION\tUID\tPROFILE' in empty.stdout)
            invalid = cli('L400DSPSESSIONLOG', 'SESSION(*ALL)', 'FROM(0)', success=False)
            check('failed CLI query prints CPF without stale history rows', 'CPF9898' in invalid.stdout and not ids(invalid.stdout) and 'SESSION\tUID' not in invalid.stdout)
            unavailable = cli('L400DSPSESSIONLOG', 'SESSION(*ALL)', success=False, selected_env=dict(env, L400_RUNTIME_SOCKET=str(runtime.directory / 'missing.sock')))
            check('configured transport failure stays closed without local history fallback', 'CPF9898' in unavailable.stderr and not ids(unavailable.stdout) and peer_id not in unavailable.stdout)
            status = cli('WRKSYSSTS')
            check('other configured command keeps runtime status and unavailable host metrics', 'HOST_CPU_LOAD: UNAVAILABLE' in status.stdout and 'SETTING\tVALUE' not in status.stdout)
            command = runtime.root / 'QSYS/L400DSPSESSIONLOG'
            identity = os.getxattr(command, 'user.l400.id')
            check('compiled schema matches the source contract', os.getxattr(command, 'user.l400.cmd.schema') == command_schema())
            runtime.stop()
            runtime.start()
            env['L400_RUNTIME_SOCKET'] = str(runtime.endpoint)
            again = cli('L400DSPSESSIONLOG', 'SESSION(*ALL)', 'CLASS(*ERROR)')
            check('restart preserves CLI discovery of historical error without replay', selected in ids(again.stdout) and os.getxattr(command, 'user.l400.id') == identity)
            report['result'] = 'PASS'
    except Exception as error:
        report['error'] = repr(error)
    finally:
        if runtime is not None:
            report['commands'] = runtime.calls
            report['runtime_log'] = runtime.runtime_log[-32768:]
        args.evidence.parent.mkdir(parents=True, exist_ok=True)
        args.evidence.write_text(json.dumps(report, indent=2) + '\n')
    if report['result'] != 'PASS':
        raise SystemExit(report.get('error', 'FAIL'))


if __name__ == '__main__':
    main()
