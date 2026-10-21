#!/usr/bin/env python3
"""Same-UID authenticated catalog history, synthetic foreign actor metadata only."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
from local_runtime_fixture import PrivateRuntime


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--bin-dir', type=Path, required=True)
    parser.add_argument('--evidence', type=Path, required=True)
    args = parser.parse_args()
    if args.evidence.exists():
        parser.error('Preserve existing evidence')
    binaries = args.bin_dir.resolve()
    report = {'result': 'FAIL', 'scope': 'Actual same-UID namespace changes in a private local runtime, authenticated DSPAUD projection, CLI/CL/C wrapper/TUI/restart; one synthetic foreign actor record, no foreign-UID execution, security-denial journal, immutable audit, retention, PG, ISO, cgroup or full acceptance', 'checks': [], 'operations': [], 'binaries_sha256': {name: hashlib.sha256((binaries / name).read_bytes()).hexdigest() for name in ['l400-runtime', 'l400cmd', 'clc', 'c400c', 'libl400.a', 'examples/catalog_audit_probe']}}
    runtime = None

    def check(label, value):
        report['checks'].append({'label': label, 'status': 'PASS' if value else 'FAIL'})
        if not value:
            raise AssertionError(label)
        print('PASS', label, flush=True)

    def records(response):
        table = response['tables'][0]
        return [dict(zip(table['columns'], row)) for row in table['rows']]

    def page(response):
        table = response['tables'][1]
        return dict(zip(table['columns'], table['rows'][0]))

    try:
        with PrivateRuntime(binaries) as runtime:
            call = runtime.call
            audit = runtime.root / '.catalog-audit'
            cmd = runtime.root / 'QSYS/DSPAUD'
            check('bootstrap catalogs explicit DSPAUD schema83 with five contextual parameters', os.getxattr(cmd, 'user.l400.cmd.schema') == b'83' and [p['PARAMETER'] for p in runtime.metadata('DSPAUD')] == ['SCOPE', 'USER', 'CMD', 'LIMIT', 'BEFORE'])
            check('empty catalog history has no fabricated security or QHST entries', records(call('DSPAUD')) == [] and page(call('DSPAUD'))['MORE'] == 'false')
            call('CRTDTAARA', 'DTAARA(QGPL/AUDITOBJ)', 'TYPE(*CHAR)', 'LEN(32)', "VALUE('DATA-NOT-AUDIT')")
            for number in range(3):
                call('CHGOBJD', 'OBJ(QGPL/AUDITOBJ)', f"TEXT('SECRET-AUDIT-TEXT-{number}')")
            result = call('DSPAUD', 'CMD(CHGOBJD)', 'LIMIT(1)')
            rows, info = records(result), page(result)
            check('real completed namespace change projects authenticated UID command and public target', len(rows) == 1 and rows[0]['UID'] == str(os.getuid()) and rows[0]['COMMAND'] == 'CHGOBJD' and rows[0]['TARGET_OBJECTS'] == 'QGPL/AUDITOBJ')
            check('projection never exposes attribute values physical identities or staging names', all(text not in json.dumps(result) for text in ['SECRET-AUDIT-TEXT', 'DATA-NOT-AUDIT', 'user.l400.', '.catalog-stage', '"device"', '"inode"']))
            check('bounded first page exposes exclusive continuation', info['MORE'] == 'true' and info['RETURNED'] == '1' and bool(info['NEXT_BEFORE']))
            ids = [rows[0]['ID']]
            while info['MORE'] == 'true':
                result = call('DSPAUD', 'CMD(CHGOBJD)', 'LIMIT(1)', f"BEFORE({info['NEXT_BEFORE'].upper()})")
                rows, info = records(result), page(result)
                ids.extend(row['ID'] for row in rows)
            check('uppercase exclusive cursor visits all three changes once without omission', len(ids) == len(set(ids)) == 3 and info['NEXT_BEFORE'] is None)
            check('exact command filter does not return unrelated rows', records(call('DSPAUD', 'CMD(NOSUCHCMD)')) == [])
            own_count = len(records(call('DSPAUD', 'USER(*CURRENT)', 'LIMIT(64)')))
            template = json.loads(next(p for p in audit.iterdir() if json.loads(p.read_text())['command'] == 'CHGOBJD').read_text())
            synthetic = dict(template, id='fffffffffffffffffffffffffffffffe', actor_uid=(os.getuid() + 1) % (2**32), recorded_at=template['recorded_at'] + 100)
            fake = audit / (synthetic['id'] + '.json')
            fake.write_text(json.dumps(synthetic)); fake.chmod(0o600)
            check('current filter uses numeric actor UID despite unchanged historical profile', len(records(call('DSPAUD', 'LIMIT(64)'))) == own_count)
            all_rows = records(call('DSPAUD', 'USER(*ALL)', 'LIMIT(64)'))
            check('current owner QSYS authority admits explicit ALL including synthetic foreign metadata only', len(all_rows) == own_count + 1 and all_rows[0]['ID'] == synthetic['id'])
            before = {p.name: p.read_bytes() for p in audit.iterdir()}
            for fields in [('SCOPE(*ALL)',), ('USER(ROOT)',), ('CMD(*CHG)',), ('LIMIT(0)',), ('LIMIT(65)',), ('LIMIT(1)', 'LIMIT(2)'), ('BEFORE(01:00000000000000000000000000000000)',), ('BEFORE(1:bad)',), ('UNKNOWN(1)',)]:
                response = call('DSPAUD', *fields, success=False)
                check('invalid query rejects before returning history: ' + ' '.join(fields), response['code'] != 'CPF0000' and not response.get('tables'))
            check('queries do not mutate durable history', before == {p.name: p.read_bytes() for p in audit.iterdir()})
            config_env = dict(runtime.env, L400_RUNTIME_SOCKET=str(runtime.endpoint), L400_ROOT='/does/not/select/catalog', L400_USER_PROFILE='FORGED')
            done = subprocess.run([str(binaries / 'l400cmd'), 'DSPAUD', 'CMD(CHGOBJD)', 'LIMIT(1)'], env=config_env, capture_output=True, text=True, timeout=10)
            report['operations'].append({'kind': 'configured-cli', 'exit': done.returncode, 'stdout': done.stdout, 'stderr': done.stderr})
            check('CLI parameters reach bound authenticated runtime despite forged ambient root/profile', done.returncode == 0 and 'Command: CHGOBJD' in done.stdout and 'FORGED' not in done.stdout)
            done = subprocess.run([str(binaries / 'l400cmd'), 'DSPAUD'], env=runtime.env, capture_output=True, text=True, timeout=5)
            check('unconfigured CLI has explicit runtime-required error and failure exit', done.returncode == 1 and 'authenticated runtime' in done.stdout + done.stderr)
            runtime.compile_member('AUDITCL', 'PGM\nDSPAUD SCOPE(*CATALOG) CMD(CHGOBJD) LIMIT(1)\nENDPGM\n')
            check('compiled CL dispatches exact query and returns logical metadata', 'Command: CHGOBJD' in call('CALL', 'PGM(QGPL/AUDITCL)')['message'])
            runtime.compile_member('AUDITC', 'extern void l400_dspaudit(void);\nextern unsigned int l400_last_cpf_code(void);\nint main(void){l400_dspaudit();return l400_last_cpf_code()!=0;}\n', 'C')
            check('existing C void wrapper uses authenticated default query and preserves CPF status', 'Completed catalog changes' in call('CALL', 'PGM(QGPL/AUDITC)')['message'])
            canary = runtime.directory / 'canary'; canary.mkdir(mode=0o700)
            marker = canary / 'executed'
            executable = canary / 'l400cmd'
            executable.write_text('#!/bin/sh\nprintf called > "' + str(marker) + '"\nexit 88\n'); executable.chmod(0o700)
            probe_env = dict(runtime.env, PATH=str(canary) + os.pathsep + runtime.env['PATH'])
            done = subprocess.run([str(binaries / 'examples/catalog_audit_probe'), str(runtime.endpoint), str(runtime.directory / 'absent.sock')], env=probe_env, capture_output=True, text=True, timeout=10)
            report['operations'].append({'kind': 'TUI', 'exit': done.returncode, 'stdout': done.stdout, 'stderr': done.stderr})
            check('real TUI132/80 F4 F5 uses bound session and dead transport cannot spawn fallback CLI', done.returncode == 0 and 'PASS bound runtime query/render132/80' in done.stdout and not marker.exists())
            schema = os.getxattr(cmd, 'user.l400.cmd.schema'); os.setxattr(cmd, 'user.l400.cmd.schema', b'71')
            check('stale compiled command metadata refuses query without silent repair', call('DSPAUD', success=False)['code'] != 'CPF0000' and os.getxattr(cmd, 'user.l400.cmd.schema') == b'71')
            os.setxattr(cmd, 'user.l400.cmd.schema', schema)
            bad = audit / 'eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee.json'; bad.write_text('{corrupt'); bad.chmod(0o600)
            bad_bytes = bad.read_bytes()
            check('one corrupt record suppresses all rows and remains unrepaired', call('DSPAUD', success=False)['code'] != 'CPF0000' and bad.read_bytes() == bad_bytes)
            bad.unlink(); os.link(fake, bad)
            check('hardlinked record refuses whole query', call('DSPAUD', success=False)['code'] != 'CPF0000'); bad.unlink()
            bad.symlink_to(fake.name)
            check('symlink record refuses query without following target', call('DSPAUD', success=False)['code'] != 'CPF0000'); bad.unlink()
            fake.chmod(0o644)
            check('nonprivate record refuses query without chmod repair', call('DSPAUD', success=False)['code'] != 'CPF0000' and fake.stat().st_mode & 0o777 == 0o644); fake.chmod(0o600)
            before_restart = {p.name: p.read_bytes() for p in audit.iterdir()}
            count = len(records(call('DSPAUD', 'USER(*ALL)', 'LIMIT(64)')))
            runtime.stop(); runtime.start()
            check('restart preserves metadata and never replays or duplicates completed operations', count == len(records(call('DSPAUD', 'USER(*ALL)', 'LIMIT(64)'))) and before_restart == {p.name: p.read_bytes() for p in audit.iterdir()})
            call('DLTOBJ', 'OBJ(QGPL/AUDITOBJ)', 'CONFIRM(*YES)')
            check('history remains readable after target deletion without resolving current object', any(row['TARGET_OBJECTS'] == 'QGPL/AUDITOBJ' for row in records(call('DSPAUD', 'CMD(CHGOBJD)'))))
            report['synthetic_foreign_actor'] = {'uid': synthetic['actor_uid'], 'profile': synthetic['profile'], 'no_foreign_uid_process': True}
            report['result'] = 'PASS'
    finally:
        if runtime:
            report['commands'] = runtime.calls
            report['runtime_log'] = runtime.runtime_log
        args.evidence.parent.mkdir(parents=True, exist_ok=True)
        args.evidence.write_text(json.dumps(report, indent=2) + '\n')


if __name__ == '__main__':
    main()
