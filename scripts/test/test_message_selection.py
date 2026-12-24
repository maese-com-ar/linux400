#!/usr/bin/env python3
"""Actual own-UID authenticated message filters, waits, C/CL/CLI/TUI and restart."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
import threading
import time
from command_schema import command_schema
from local_runtime_fixture import PrivateRuntime
from test_runtime_database import Session

C_SOURCE = '''#include <stdio.h>
#include <string.h>
extern unsigned int l400_command_buffer(const unsigned char *,unsigned int);
extern unsigned int l400_result_cstring(unsigned int,unsigned int,unsigned int,unsigned char *,unsigned int,unsigned int *);
int main(void){const char *s="RCVMSG MSGQ(QGPL/SELECTQ) MSGTYPE(*INFO) ATTENDED(*NO) SEV(99)";
if(l400_command_buffer((const unsigned char*)s,(unsigned int)strlen(s)))return 10;
unsigned char buffer[128];unsigned int length=0;
if(l400_result_cstring(0,0,6,buffer,sizeof buffer,&length)||strcmp((char*)buffer,"select-high"))return 11;
puts("PASS C selected text and unchanged column6 ABI");return 0;}\n'''
CL_SOURCE = '''PGM
DCL VAR(&MINIMUM) TYPE(*CHAR) LEN(2) VALUE('99')
DCL VAR(&TEXT) TYPE(*CHAR) LEN(128)
RCVMSG MSGQ(QGPL/SELECTQ) MSGTYPE(*INFO) ATTENDED(*NO) SEV(&MINIMUM) MSG(&TEXT)
SNDPGMMSG MSG(&TEXT)
ENDPGM
'''


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--bin-dir', type=Path, required=True)
    parser.add_argument('--evidence', type=Path, required=True)
    args = parser.parse_args()
    if args.evidence.exists():
        parser.error('Preserve existing evidence')
    binaries = args.bin_dir.resolve()
    names = ['l400-runtime', 'l400cmd', 'clc', 'c400c', 'libl400.a', 'examples/message_selection_probe']
    report = {'result': 'FAIL', 'scope': 'Actual own-UID private runtime and synthetic catalog/messages; type/attendance/inclusive severity selection, arrival wait, unchanged receipt/history semantics, C/CL/CLI/TUI and restart. No foreign UID/full/ARM64/PG/ISO or installed acceptance', 'checks': [], 'operations': [], 'commands': [], 'binaries_sha256': {n: hashlib.sha256((binaries / n).read_bytes()).hexdigest() for n in names}}
    runtime = None

    def check(label, valid):
        report['checks'].append({'label': label, 'status': 'PASS' if valid else 'FAIL'})
        print(('PASS ' if valid else 'FAIL ') + label, flush=True)
        if not valid:
            raise AssertionError(label)

    def rows(response):
        table = response['tables'][0]
        return [dict(zip(table['columns'], row)) for row in table['rows']]

    def run(argv, env):
        done = subprocess.run([str(a) for a in argv], env=env, text=True, capture_output=True, timeout=20)
        report['commands'].append({'argv': [str(a) for a in argv], 'exit': done.returncode, 'stdout': done.stdout, 'stderr': done.stderr})
        return done

    try:
        with PrivateRuntime(binaries) as runtime:
            call = runtime.call
            call('CRTMSGQ', 'MSGQ(QGPL/SELECTQ)')
            selection_names = {'MSGTYPE', 'ATTENDED', 'SEV'}
            check('command metadata exposes both shared selectors with neutral defaults', os.getxattr(runtime.root / 'QSYS/DSPMSG', 'user.l400.cmd.schema') == command_schema() and all(selection_names <= {p['PARAMETER'] for p in runtime.metadata(command)} for command in ['DSPMSG', 'RCVMSG']) and all(p['DEFAULT'] == ('0' if p['PARAMETER'] == 'SEV' else '*ALL') for p in runtime.metadata('DSPMSG') if p['PARAMETER'] in selection_names))
            ids = []
            for key, kind, severity, text in [('low', '*INFO', 0, 'select-low'), ('edge', '*INFO', 40, 'select-edge'), ('diag', '*DIAG', 40, 'select-diag'), ('high', '*INFO', 99, 'select-high'), ('ask', '*INQ', 70, 'select-inquiry')]:
                ids.append(rows(call('SNDPGMMSG', 'TOMSGQ(QGPL/SELECTQ)', f'MSGTYPE({kind})', f'SEV({severity})', f'KEY({key})', f'MSG({text})'))[0]['NUMBER'])
            call('L400ACKMSG', 'MSGQ(QGPL/SELECTQ)', f'MSGKEY({ids[2]})', 'KEY(diag-attendance)')
            state = runtime.root / '.messages/state.json'
            before = state.read_bytes()
            query = ['MSGQ(QGPL/SELECTQ)']
            display = lambda *filters: rows(call('DSPMSG', *query, *filters))
            receive = lambda *filters: rows(call('RCVMSG', *query, *filters))[0]
            check('neutral prompted display preserves all messages in durable order', [m['NUMBER'] for m in rows(call('DSPMSG', *runtime.prompted('DSPMSG', MSGQ='QGPL/SELECTQ')))] == ids)
            check('inclusive minimum40 excludes only zero severity', [m['NUMBER'] for m in display('SEV(40)')] == ids[1:])
            check('type and inclusive severity intersect', [m['NUMBER'] for m in display('MSGTYPE(*INFO)', 'SEV(40)')] == [ids[1], ids[3]])
            check('attendance selection intersects type and severity', [m['NUMBER'] for m in display('ATTENDED(*YES)', 'MSGTYPE(*DIAG)', 'SEV(40)')] == [ids[2]])
            check('reception returns oldest retained match without implicit cursor', receive('SEV(40)', 'ATTENDED(*NO)')['NUMBER'] == ids[1] and receive('SEV(40)', 'ATTENDED(*NO)')['NUMBER'] == ids[1])
            selected = receive('SEV(99)', 'MSGTYPE(*INFO)')
            check('maximum99 selected with exact existing ten-column ABI', len(selected) == 10 and selected['NUMBER'] == ids[3] and selected['TEXT'] == 'select-high' and selected['DELIVERY'] == 'RECEIVED')
            check('explicit key excluded by filter returns EMPTY reception', receive(f'MSGKEY({ids[0]})', 'SEV(1)')['STATE'] == 'EMPTY')
            call('DSPMSG', *query, f'MSGKEY({ids[0]})', 'SEV(1)', success=False)
            check('explicit display excluded key fails closed and all reads preserve raw history', state.read_bytes() == before)
            for bad in ['SEV(100)', 'SEV(+1)', 'SEV(-1)', 'SEV(1.0)', 'SEV(*ALL)', 'SEV(000)', 'MSGTYPE(*ESCAPE)', 'ATTENDED(*UNKNOWN)', 'SEV(1) SEV(2)']:
                for command in ['DSPMSG', 'RCVMSG']:
                    call(command, *query, bad, success=False)
            check('eighteen malformed filter operations reject without changing bytes', state.read_bytes() == before)
            consuming = [*query, f'MSGKEY({ids[3]})', 'RMV(*YES)', 'KEY(explicit-consume)']
            call('RCVMSG', *consuming, 'SEV(99)', success=False)
            call('RCVMSG', *query, 'KEY(unapproved)', success=False)
            check('non-neutral consuming selection and unapproved key reject before any receipt', state.read_bytes() == before)

            arrivals = []
            def producer():
                peer = None
                try:
                    peer = Session(runtime.endpoint)
                    for key, severity in [('below-wait', 98), ('match-wait', 99)]:
                        time.sleep(.15)
                        arrivals.append(rows(peer.call('SNDPGMMSG', 'TOMSGQ(QGPL/SELECTQ)', 'MSGTYPE(*DIAG)', f'SEV({severity})', f'KEY({key})', 'MSG(arrival)', structured=True))[0])
                except BaseException as error:
                    arrivals.append({'error': repr(error)})
                finally:
                    if peer:
                        peer.close()
            worker = threading.Thread(target=producer)
            worker.start()
            selected = receive('MSGTYPE(*DIAG)', 'SEV(99)', 'WAIT(2)')
            worker.join(timeout=5)
            report['arrival_responses'] = arrivals
            check('actual wait skips98 arrival and selects99 without holding catalog locks', not worker.is_alive() and len(arrivals) == 2 and selected['NUMBER'] == arrivals[1].get('NUMBER') and selected['TYPE'] == '*DIAG')
            before_timeout = state.read_bytes()
            started = time.monotonic(); timeout = receive('MSGTYPE(*INQ)', 'SEV(99)', 'WAIT(1)')
            report['timeout_seconds'] = time.monotonic() - started
            check('unmatched existing inquiry times out without changing history', timeout['STATE'] == 'TIMEOUT' and report['timeout_seconds'] >= .8 and state.read_bytes() == before_timeout)

            runtime.compile_member('SELECTCL', CL_SOURCE)
            result = call('CALL', 'PGM(QGPL/SELECTCL)')
            check('actual catalog CL variable severity selects exact CHAR output', 'select-high' in json.dumps(result))
            runtime.compile_member('SELECTC', C_SOURCE, 'C')
            result = call('CALL', 'PGM(QGPL/SELECTC)')
            check('actual C structured result reader preserves message column6 ABI', 'PASS C selected text' in json.dumps(result))
            env = dict(runtime.env, L400_RUNTIME_SOCKET=str(runtime.endpoint), L400_USER_PROFILE='FORGED', L400_ROOT='/not-selected')
            done = run([binaries / 'l400cmd', 'DSPMSG', *query, 'MSGTYPE(*INFO)', 'SEV(99)'], env)
            check('CLI authenticated filter ignores forged ambient identity', done.returncode == 0 and 'select-high' in done.stdout and 'select-low' not in done.stdout and 'select-edge' not in done.stdout)
            done = run([binaries / 'examples/message_selection_probe', runtime.endpoint, ids[3]], runtime.env)
            check('actual TUI80/132 preserves filters and stops after concurrent attendance', done.returncode == 0 and done.stdout.startswith('PASS actual DSPMSG'))
            current = next(m for m in json.loads(state.read_text())['inquiries'] if str(m['number']) == ids[3])
            check('TUI probe explicit peer ACK remains sole confirmation key', current['acknowledgement']['key'] == 'explicit-probe-peer-attendance')
            check('attended high message leaves unattended filter and remains in history', not display('MSGTYPE(*INFO)', 'SEV(99)', 'ATTENDED(*NO)') and display('MSGTYPE(*INFO)', 'SEV(99)', 'ATTENDED(*YES)')[0]['NUMBER'] == ids[3])
            retired_number = arrivals[1]['NUMBER']
            consume = [*query, f'MSGKEY({retired_number})', 'RMV(*YES)', 'KEY(retired-confirmation)']
            check('neutral SEV00 explicit confirmation preserves attended receipt behavior', receive(f'MSGKEY({retired_number})', 'RMV(*YES)', 'KEY(retired-confirmation)', 'SEV(00)')['DELIVERY'] == 'ATTENDED')
            call('L400DLTMSG', *query, f'MSGKEY({retired_number})', 'KEY(retire-history)')
            before_restart = state.read_bytes(); runtime.stop(); runtime.start()
            call('RCVMSG', *consume, 'SEV(99)', success=False)
            check('retired receipt filtered retry rejects after restart without mutation', state.read_bytes() == before_restart)
            check('neutral retired retry remains REMOVED and cannot replay payload', receive(f'MSGKEY({retired_number})', 'RMV(*YES)', 'KEY(retired-confirmation)')['DELIVERY'] == 'REMOVED' and state.read_bytes() == before_restart)
            check('restart retains matching history and same format9', display('MSGTYPE(*INFO)', 'SEV(99)', 'ATTENDED(*YES)')[0]['NUMBER'] == ids[3] and json.loads(state.read_text())['version'] == 9)
            report['result'] = 'PASS'
    finally:
        if runtime:
            report['operations'] = runtime.calls
            report['runtime_log'] = runtime.runtime_log
        args.evidence.parent.mkdir(parents=True, exist_ok=True)
        args.evidence.write_text(json.dumps(report, indent=2) + '\n')


if __name__ == '__main__':
    main()
