#!/usr/bin/env python3
"""Explicit message severity and historical receipts, actual private same-UID runtime."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
from command_schema import command_schema
from local_runtime_fixture import PrivateRuntime

C_SOURCE = '#include <string.h>\nextern unsigned int l400_command_buffer(const unsigned char *,unsigned int);\nint main(void){const char *s="SNDPGMMSG TOMSGQ(QGPL/SEVQ) MSGTYPE(*INFO) KEY(native-c) MSG(NativeCSeverity) SEV(55)";return l400_command_buffer((const unsigned char*)s,(unsigned int)strlen(s))?10:0;}\n'


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--bin-dir', type=Path, required=True)
    parser.add_argument('--evidence', type=Path, required=True)
    args = parser.parse_args()
    if args.evidence.exists():
        parser.error('Preserve existing evidence')
    binaries = args.bin_dir.resolve()
    fixtures = Path(__file__).resolve().parents[2] / 'libl400/tests/fixtures'
    legacy_bytes = (fixtures / 'message-severity-legacy8.json').read_bytes()
    legacy = json.loads(legacy_bytes)
    catalog_bytes = (fixtures / 'message-severity-msgf2.json').read_bytes()
    report = {'result': 'FAIL', 'scope': 'Current same-UID private service, synthetic messages and actual old-native-produced schema8/MSGF2 fragments reconstructed in a private namespace with original IDs; C/CL/CLI/MSGF/TUI and actual restart/ACK/admin retirement. No foreign-UID execution, full system restore, security event severity, automatic handling, PG, cgroup, ARM64, installed ISO or full acceptance', 'checks': [], 'operations': [], 'binaries_sha256': {name: hashlib.sha256((binaries / name).read_bytes()).hexdigest() for name in ['l400-runtime', 'l400cmd', 'clc', 'c400c', 'libl400.a', 'examples/message_severity_probe']}}
    runtime = None

    def check(label, value):
        report['checks'].append({'label': label, 'status': 'PASS' if value else 'FAIL'})
        if not value:
            raise AssertionError(label)
        print('PASS', label, flush=True)

    def rows(response):
        table = response['tables'][0]
        return [dict(zip(table['columns'], row)) for row in table['rows']]

    try:
        with PrivateRuntime(binaries) as runtime:
            call = runtime.call
            message_path = runtime.root / '.messages/state.json'
            check('shared prompt metadata includes SEV on send and definition', os.getxattr(runtime.root / 'QSYS/SNDPGMMSG', 'user.l400.cmd.schema') == command_schema() and 'SEV' in [p['PARAMETER'] for p in runtime.metadata('SNDPGMMSG')] and 'SEV' in [p['PARAMETER'] for p in runtime.metadata('ADDMSGD')])
            # Native old fragments have genuine previous-format IDs/receipts.
            # Reconstruct those synthetic objects only while this private daemon is stopped.
            call('CRTMSGQ', 'MSGQ(QGPL/LEGACYQ)')
            call('CRTMSGF', 'MSGF(QGPL/LEGACYF)')
            check('historical baseline matches actual peer NSS domain for receipt retry', legacy['retired'][0]['sender']['uid'] == os.getuid() and legacy['retired'][0]['sender']['profile'] == runtime.session.info['profile'])
            runtime.stop()
            os.setxattr(runtime.root / 'QGPL/LEGACYQ', 'user.l400.id', legacy['retired'][0]['queue_id'].encode())
            os.setxattr(runtime.root / 'QGPL/LEGACYF', 'user.l400.id', legacy['inquiries'][0]['source']['Definition']['file_id'].encode())
            os.setxattr(runtime.root / 'QGPL/LEGACYF', 'user.l400.message_file', catalog_bytes)
            message_path.write_bytes(legacy_bytes); message_path.chmod(0o600)
            runtime.start()
            migrated = json.loads(message_path.read_text())
            check('actual startup migrates old8 to9 without changing live or retired records', migrated['version'] == 9 and migrated['inquiries'] == legacy['inquiries'] and migrated['retired'] == legacy['retired'] and migrated['next_number'] == legacy['next_number'])
            check('historical zero retired digest remains byte-identical', migrated['retired'][0]['submission_digest'] == '77cd8d9929cd916729dcda0b522c2afe1734436d6eec696a895eda5ca427e1a0')
            receipt = rows(call('SNDPGMMSG', 'TOMSGQ(QGPL/LEGACYQ)', 'MSGTYPE(*INFO)', 'KEY(legacy-retired)', "MSG('legacy-retired-body')"))[0]
            check('old zero retired submission still returns same REMOVED number without replay', receipt == {'NUMBER': str(legacy['retired'][0]['number']), 'STATE': 'REMOVED'} and json.loads(message_path.read_text())['next_number'] == legacy['next_number'])
            defined = rows(call('DSPMSGD', 'MSGF(QGPL/LEGACYF)'))[0]
            check('legacy MSGF2 reports zero severity without rewriting its original catalog', defined['SEV'] == '0' and os.getxattr(runtime.root / 'QGPL/LEGACYF', 'user.l400.message_file') == catalog_bytes)
            received = rows(call('SNDPGMMSG', 'TOMSGQ(QGPL/LEGACYQ)', 'MSGF(QGPL/LEGACYF)', 'MSGID(APP0001)', 'KEY(legacy-live)'))[0]
            check('historical live definition retry preserves number and explicit query zero', received['NUMBER'] == str(legacy['inquiries'][0]['number']) and rows(call('DSPMSG', 'MSGQ(QGPL/LEGACYQ)'))[0]['SEV'] == '0')
            call('CRTMSGQ', 'MSGQ(QGPL/SEVQ)')
            call('CRTMSGF', 'MSGF(QGPL/SEVF)')
            call('ADDMSGD', 'MSGF(QGPL/SEVF)', 'MSGID(APP0001)', 'MSGTYPE(*DIAG)', "MSG('defined {1}')", 'PARMS(1)', 'SEV(40)')
            check('new MSGF3 stores and displays explicit severity with variables', json.loads(os.getxattr(runtime.root / 'QGPL/SEVF', 'user.l400.message_file'))['version'] == 3 and rows(call('DSPMSGD', 'MSGF(QGPL/SEVF)'))[0]['SEV'] == '40')
            baseline = message_path.read_bytes()
            for value in ['100', '-1', '1.5', 'bad']:
                check('invalid inline SEV rejects before storage: ' + value, call('SNDPGMMSG', 'TOMSGQ(QGPL/SEVQ)', 'MSGTYPE(*INFO)', 'KEY(invalid)', 'MSG(body)', f'SEV({value})', success=False)['code'] != 'CPF0000' and message_path.read_bytes() == baseline)
            catalog = os.getxattr(runtime.root / 'QGPL/SEVF', 'user.l400.message_file')
            check('invalid definition severity leaves catalog unchanged', call('ADDMSGD', 'MSGF(QGPL/SEVF)', 'MSGID(APP0002)', 'MSGTYPE(*INFO)', 'MSG(body)', 'SEV(100)', success=False)['code'] != 'CPF0000' and os.getxattr(runtime.root / 'QGPL/SEVF', 'user.l400.message_file') == catalog)
            for value in ['0', '40']:
                check('MSGF severity cannot be overridden even by same value: ' + value, call('SNDPGMMSG', 'TOMSGQ(QGPL/SEVQ)', 'MSGF(QGPL/SEVF)', 'MSGID(APP0001)', 'ARG1(world)', 'KEY(override)', f'SEV({value})', success=False)['code'] != 'CPF0000' and message_path.read_bytes() == baseline)
            def send(key, severity=99, text='severe-detail', kind='*INFO'):
                return rows(call('SNDPGMMSG', 'TOMSGQ(QGPL/SEVQ)', f'MSGTYPE({kind})', f'KEY({key})', f'MSG({text})', f'SEV({severity})'))[0]
            severe = send('severe'); number = severe['NUMBER']
            check('actual new message retains explicit99 and next durable allocation', int(number) == legacy['next_number'] and rows(call('DSPMSG', 'MSGQ(QGPL/SEVQ)', f'MSGKEY({number})'))[0]['SEV'] == '99')
            before_retry = message_path.read_bytes()
            check('same key and severity retries same number without new record', send('severe')['NUMBER'] == number and message_path.read_bytes() == before_retry)
            check('changed severity conflicts without altering original payload or counter', call('SNDPGMMSG', 'TOMSGQ(QGPL/SEVQ)', 'MSGTYPE(*INFO)', 'KEY(severe)', 'MSG(severe-detail)', 'SEV(98)', success=False)['code'] != 'CPF0000' and message_path.read_bytes() == before_retry)
            defined_number = rows(call('SNDPGMMSG', 'TOMSGQ(QGPL/SEVQ)', 'MSGF(QGPL/SEVF)', 'MSGID(APP0001)', 'ARG1(world)', 'KEY(defined)'))[0]['NUMBER']
            check('send captures authorized definition severity and expanded text', rows(call('DSPMSG', 'MSGQ(QGPL/SEVQ)', f'MSGKEY({defined_number})'))[0]['SEV'] == '40' and rows(call('DSPMSG', 'MSGQ(QGPL/SEVQ)', f'MSGKEY({defined_number})'))[0]['TEXT'] == 'defined world')
            before_definition_retry = message_path.read_bytes()
            changed = json.loads(catalog); changed['definitions'][0]['severity'] = 41
            os.setxattr(runtime.root / 'QGPL/SEVF', 'user.l400.message_file', json.dumps(changed).encode())
            check('changed definition severity conflicts on retry even when body and source ID stay equal', call('SNDPGMMSG', 'TOMSGQ(QGPL/SEVQ)', 'MSGF(QGPL/SEVF)', 'MSGID(APP0001)', 'ARG1(world)', 'KEY(defined)', success=False)['code'] != 'CPF0000' and message_path.read_bytes() == before_definition_retry)
            os.setxattr(runtime.root / 'QGPL/SEVF', 'user.l400.message_file', catalog)
            probe_before = message_path.read_bytes()
            done = subprocess.run([str(binaries / 'examples/message_severity_probe'), str(runtime.endpoint), number], env=runtime.env, capture_output=True, text=True, timeout=10)
            report['operations'].append({'kind': 'TUI', 'exit': done.returncode, 'stdout': done.stdout, 'stderr': done.stderr})
            check('actual operator TUI132/80 shows severity and preserves message without receipt effects', done.returncode == 0 and 'PASS message SEV99 list/detail132/80' in done.stdout and message_path.read_bytes() == probe_before)
            call('L400ACKMSG', 'MSGQ(QGPL/SEVQ)', f'MSGKEY({number})', 'KEY(attended)')
            check('ACK keeps explicit severity and original identity', rows(call('DSPMSG', 'MSGQ(QGPL/SEVQ)', f'MSGKEY({number})'))[0]['SEV'] == '99')
            call('L400DLTMSG', 'MSGQ(QGPL/SEVQ)', f'MSGKEY({number})', 'KEY(remove)')
            retired = next(r for r in json.loads(message_path.read_text())['retired'] if str(r['number']) == number)
            check('administrative retirement retains severity and separate digest domain', retired['severity'] == 99 and retired['submission_digest'] == hashlib.sha256(json.dumps(['severity-v1', 99, 'Informational', 'Inline', 'severe-detail'], separators=(',', ':')).encode()).hexdigest())
            check('retired same submission returns REMOVED without resurrection', send('severe') == {'NUMBER': number, 'STATE': 'REMOVED'})
            before_retry = message_path.read_bytes()
            check('retired changed severity conflicts without replay', call('SNDPGMMSG', 'TOMSGQ(QGPL/SEVQ)', 'MSGTYPE(*INFO)', 'KEY(severe)', 'MSG(severe-detail)', 'SEV(0)', success=False)['code'] != 'CPF0000' and message_path.read_bytes() == before_retry)
            inquiry = send('inquiry', 25, 'question', '*INQ')['NUMBER']
            call('SNDRPY', 'MSGQ(QGPL/SEVQ)', f'MSGKEY({inquiry})', 'RPY(answer)', 'KEY(answer)')
            check('inquiry reply preserves explicit severity and answer', rows(call('DSPMSG', 'MSGQ(QGPL/SEVQ)', f'MSGKEY({inquiry})'))[0]['SEV'] == '25' and rows(call('DSPMSG', 'MSGQ(QGPL/SEVQ)', f'MSGKEY({inquiry})'))[0]['REPLY'] == 'answer')
            runtime.compile_member('SEVCL', 'PGM\nSNDPGMMSG TOMSGQ(QGPL/SEVQ) MSGTYPE(*INFO) KEY(native-cl) MSG(NativeCLSeverity) SEV(70)\nENDPGM\n')
            call('CALL', 'PGM(QGPL/SEVCL)')
            check('actual catalog-compiled CL sends explicit70', any(m['SEV'] == '70' and m['TEXT'] == 'NATIVECLSEVERITY' for m in rows(call('DSPMSG', 'MSGQ(QGPL/SEVQ)'))))
            runtime.compile_member('SEVC', C_SOURCE, 'C'); call('CALL', 'PGM(QGPL/SEVC)')
            check('actual C generic runtime ABI sends explicit55', any(m['SEV'] == '55' and m['TEXT'] == 'NativeCSeverity' for m in rows(call('DSPMSG', 'MSGQ(QGPL/SEVQ)'))))
            env = dict(runtime.env, L400_RUNTIME_SOCKET=str(runtime.endpoint), L400_USER_PROFILE='FORGED', L400_ROOT='/not-selected')
            done = subprocess.run([str(binaries / 'l400cmd'), 'DSPMSG', 'MSGQ(QGPL/SEVQ)'], env=env, capture_output=True, text=True, timeout=5)
            check('CLI renders SEV from same authenticated catalog despite forged ambient identity', done.returncode == 0 and 'SEV' in done.stdout and 'NativeCSeverity' in done.stdout)
            before_restart = message_path.read_bytes(); runtime.stop(); runtime.start()
            check('restart preserves full message bytes and retired severity retry without replay', message_path.read_bytes() == before_restart and send('severe') == {'NUMBER': number, 'STATE': 'REMOVED'})
            state = json.loads(message_path.read_text()); runtime.stop(); malformed = json.loads(before_restart); malformed['inquiries'][0]['severity'] = 100
            bad_bytes = json.dumps(malformed).encode(); message_path.write_bytes(bad_bytes)
            rejected = False
            try:
                runtime.start()
            except RuntimeError:
                rejected = True
            finally:
                runtime.stop()
            check('real cold startup rejects out-of-range severity without rewriting source', rejected and message_path.read_bytes() == bad_bytes)
            message_path.write_bytes(before_restart); runtime.start()
            check('after restoring owned fixture bytes, valid messages reopen with no lost records', json.loads(message_path.read_text()) == state)
            report['result'] = 'PASS'
    finally:
        if runtime:
            report['commands'] = runtime.calls; report['runtime_log'] = runtime.runtime_log
        args.evidence.parent.mkdir(parents=True, exist_ok=True)
        args.evidence.write_text(json.dumps(report, indent=2) + '\n')


if __name__ == '__main__':
    main()
