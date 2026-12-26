#!/usr/bin/env python3
"""Actual private own-UID F6 plan review with64 attended messages and no retirement."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
from command_schema import command_schema
from local_runtime_fixture import PrivateRuntime


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--bin-dir', type=Path, required=True)
    parser.add_argument('--evidence', type=Path, required=True)
    args = parser.parse_args()
    if args.evidence.exists():
        parser.error('Preserve existing evidence')
    binaries = args.bin_dir.resolve()
    report = {'result': 'FAIL', 'scope': 'Own-UID private synthetic queue,64 actual send/ACKs before baseline, F6 current catalog identity, explicit KEEP/cutoff PLAN only, paged metadata/numbers80/132, unchanged history and failed bound endpoint/local canary. No apply, new policy/timer, foreign UID, host change or installed ISO/full acceptance', 'checks': [], 'commands': [], 'operations': [], 'binaries_sha256': {name: hashlib.sha256((binaries / name).read_bytes()).hexdigest() for name in ['l400-runtime', 'os400-tui', 'examples/message_retention_prompt_probe']}}
    runtime = None

    def check(label, valid):
        report['checks'].append({'label': label, 'status': 'PASS' if valid else 'FAIL'})
        if not valid:
            raise AssertionError(label)
        print('PASS', label, flush=True)

    def probe(runtime, numbers, identity, dead=False):
        argv = [str(binaries / 'examples/message_retention_prompt_probe'), str(runtime.endpoint), ','.join(numbers), identity]
        env = runtime.env.copy()
        if dead:
            argv.append('--dead')
            fake = runtime.directory / 'fake-retention-root'
            (fake / 'QGPL').mkdir(parents=True)
            (fake / 'QGPL/RETQ').write_text('FAKE_LOCAL_RETENTION_BODY')
            env['L400_ROOT'] = str(fake)
        done = subprocess.run(argv, env=env, text=True, capture_output=True, timeout=15)
        report['commands'].append({'argv': argv, 'exit': done.returncode, 'stdout': done.stdout, 'stderr': done.stderr})
        if done.returncode:
            raise AssertionError('Actual retention prompt main failed: ' + done.stderr)
        witness = json.loads(done.stdout)
        if witness['result'] != 'PASS' or len(witness['checks']) != (1 if dead else 8) or witness['actual_uid'] != os.getuid():
            raise AssertionError('Missing actual retention prompt main checks')
        for label in witness['checks']:
            check(label, True)
        report['dead_witness' if dead else 'live_witness'] = witness

    try:
        with PrivateRuntime(binaries) as runtime:
            call = runtime.call
            call('CRTMSGQ', 'MSGQ(QGPL/RETQ)')
            numbers = []
            for index in range(64):
                result = call('SNDPGMMSG', 'TOMSGQ(QGPL/RETQ)', 'MSGTYPE(*INFO)', f'SEV({99 if index == 0 else 0})', f'KEY(send-{index})', f'MSG(retention-private-{index})')
                number = result['tables'][0]['rows'][0][0]
                numbers.append(number)
                call('L400ACKMSG', 'MSGQ(QGPL/RETQ)', f'MSGKEY({number})', f'KEY(attend-{index})')
            identity = os.getxattr(runtime.root / 'QGPL/RETQ', 'user.l400.id').decode()
            check('command metadata keeps policy inputs explicit without defaults or new format', os.getxattr(runtime.root / 'QSYS/L400RTNMSG', 'user.l400.cmd.schema') == command_schema() and all(p['DEFAULT'] == '' for p in runtime.metadata('L400RTNMSG') if p['PARAMETER'] in {'KEEP', 'BEFORE', 'PLAN', 'KEY', 'CONFIRM'}))
            state = runtime.root / '.messages/state.json'
            baseline = state.read_bytes()
            probe(runtime, numbers, identity)
            check('all F6 plan reads leave64 messages ACK timestamps and allocator bytes identical', state.read_bytes() == baseline)
            runtime.stop()
            probe(runtime, numbers, identity, dead=True)
            check('failed F6 lookup leaves history unchanged without local fallback or retirement', state.read_bytes() == baseline)
            report['result'] = 'PASS'
    finally:
        if runtime:
            report['operations'] = runtime.calls
            report['runtime_log'] = runtime.runtime_log
        args.evidence.parent.mkdir(parents=True, exist_ok=True)
        args.evidence.write_text(json.dumps(report, indent=2) + '\n')


if __name__ == '__main__':
    main()
