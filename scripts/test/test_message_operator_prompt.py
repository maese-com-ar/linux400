#!/usr/bin/env python3
"""Own-UID real F4 operator prompting without message effects or local fallback."""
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
    report = {'result': 'FAIL', 'scope': 'Actual own-UID private synthetic namespace, shared session, F4 prompt80/132, cancel/return, edited severity and explicit key clearing, failed bound endpoint with local canary; no message effects, host changes, foreign UID or installed ISO/full acceptance', 'checks': [], 'commands': [], 'operations': [], 'binaries_sha256': {name: hashlib.sha256((binaries / name).read_bytes()).hexdigest() for name in ['l400-runtime', 'os400-tui', 'examples/message_prompt_probe']}}
    runtime = None

    def check(label, valid):
        report['checks'].append({'label': label, 'status': 'PASS' if valid else 'FAIL'})
        if not valid:
            raise AssertionError(label)
        print('PASS', label, flush=True)

    def probe(runtime, number, dead=False):
        argv = [str(binaries / 'examples/message_prompt_probe'), str(runtime.endpoint), number]
        env = runtime.env.copy()
        if dead:
            argv.append('--dead')
            fake = runtime.directory / 'fake-root'
            (fake / 'QGPL').mkdir(parents=True)
            (fake / 'QGPL/PROMPTQ').write_text('FAKE_LOCAL_PROMPT_BODY')
            env['L400_ROOT'] = str(fake)
        done = subprocess.run(argv, env=env, text=True, capture_output=True, timeout=15)
        report['commands'].append({'argv': argv, 'exit': done.returncode, 'stdout': done.stdout, 'stderr': done.stderr})
        if done.returncode:
            raise AssertionError('Actual prompt main failed: ' + done.stderr)
        witness = json.loads(done.stdout)
        if witness['result'] != 'PASS' or len(witness['checks']) != (1 if dead else 7) or witness['actual_uid'] != os.getuid():
            raise AssertionError('Missing actual prompt main checks')
        for label in witness['checks']:
            check(label, True)
        report['dead_witness' if dead else 'live_witness'] = witness

    try:
        with PrivateRuntime(binaries) as runtime:
            call = runtime.call
            call('CRTMSGQ', 'MSGQ(QGPL/PROMPTQ)')
            number = None
            for key, level in [('high', 99), ('edge', 40)]:
                response = call('SNDPGMMSG', 'TOMSGQ(QGPL/PROMPTQ)', 'MSGTYPE(*INFO)', f'SEV({level})', f'KEY({key})', f'MSG(prompt-{key})')
                if number is None:
                    number = response['tables'][0]['rows'][0][0]
            check('current metadata exposes shared DSPMSG selector', os.getxattr(runtime.root / 'QSYS/DSPMSG', 'user.l400.cmd.schema') == command_schema() and {p['PARAMETER'] for p in runtime.metadata('DSPMSG')} == {'MSGQ', 'MSGKEY', 'MSGTYPE', 'ATTENDED', 'SEV', 'STATUS'})
            state = runtime.root / '.messages/state.json'
            original = state.read_bytes()
            probe(runtime, number)
            check('live F4 cancel and edited read keep raw message bytes unchanged', state.read_bytes() == original)
            runtime.stop()
            probe(runtime, number, dead=True)
            check('failed endpoint prompt leaves original private message history untouched', state.read_bytes() == original)
            report['result'] = 'PASS'
    finally:
        if runtime:
            report['operations'] = runtime.calls
            report['runtime_log'] = runtime.runtime_log
        args.evidence.parent.mkdir(parents=True, exist_ok=True)
        args.evidence.write_text(json.dumps(report, indent=2) + '\n')


if __name__ == '__main__':
    main()
