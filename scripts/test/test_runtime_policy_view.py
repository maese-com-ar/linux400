#!/usr/bin/env python3
"""Actual private runtime policy configuration/C child limits, no host changes."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import time
from local_runtime_fixture import PrivateRuntime

C_SOURCE = r'''#include <stdio.h>
#include <sys/resource.h>
#include <unistd.h>
extern void l400_dsppolicy(void);
extern unsigned int l400_last_cpf_code(void);
int main(void) {
 l400_dsppolicy();if(l400_last_cpf_code())return 10;
 struct rlimit cpu,as,file,nofile;
 if(getrlimit(RLIMIT_CPU,&cpu)||getrlimit(RLIMIT_AS,&as)||getrlimit(RLIMIT_FSIZE,&file)||getrlimit(RLIMIT_NOFILE,&nofile))return 11;
 printf("POLICY_CHILD|cpu=%llu,%llu|as=%llu,%llu|file=%llu,%llu|nofile=%llu,%llu|nice=%d|uid=%lu\n",(unsigned long long)cpu.rlim_cur,(unsigned long long)cpu.rlim_max,(unsigned long long)as.rlim_cur,(unsigned long long)as.rlim_max,(unsigned long long)file.rlim_cur,(unsigned long long)file.rlim_max,(unsigned long long)nofile.rlim_cur,(unsigned long long)nofile.rlim_max,getpriority(PRIO_PROCESS,0),(unsigned long)getuid());
 return 0;
}
'''


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--bin-dir', type=Path, required=True)
    parser.add_argument('--evidence', type=Path, required=True)
    args = parser.parse_args()
    if args.evidence.exists():
        parser.error('Preserve existing evidence')
    binaries = args.bin_dir.resolve()
    report = {'result': 'FAIL', 'scope': 'Same-UID private service with actual host45, C/CL/SRC/CLI/TUI, actual per-native-process rlimits/nice, kernel guard absent and forged own-UID metadata ignored. No root0/trusted guarded kernel/full/ARM64/cgroup/aggregate resource/foreign UID/PG/ISO acceptance', 'checks': [], 'operations': [], 'source': C_SOURCE, 'source_sha256': hashlib.sha256(C_SOURCE.encode()).hexdigest(), 'binaries_sha256': {name: hashlib.sha256((binaries / name).read_bytes()).hexdigest() for name in ['l400-runtime', 'l400cmd', 'clc', 'c400c', 'libl400.a', 'examples/runtime_policy_probe']}}
    runtime = None

    def check(label, value):
        report['checks'].append({'label': label, 'status': 'PASS' if value else 'FAIL'})
        if not value:
            raise AssertionError(label)
        print('PASS', label, flush=True)

    def settings(response):
        table = response['tables'][0]
        return {row[0]: row[1] for row in table['rows']}

    try:
        with PrivateRuntime(binaries, batch_execution_seconds=45) as runtime:
            call = runtime.call
            cmd = runtime.root / 'QSYS/DSPPOLICY'
            check('bootstrap catalogs runtime-only prompt and schema80', os.getxattr(cmd, 'user.l400.cmd.schema') == b'80' and runtime.prompted('DSPPOLICY') == ['SCOPE(*RUNTIME)'])
            initial_state = runtime.state()
            result = call('DSPPOLICY')
            values = settings(result)
            check('current configured host45 is reported instead of default30', values['BATCH_ADMISSION_HOST_SECONDS'] == '45' and values['BATCH_CAPTURED_HOST_SECONDS'] == 'NOT_A_BATCH_JOB')
            check('interactive next CALL reports exact existing default budgets', {k: values[k] for k in ['CALL_ELAPSED_SECONDS', 'CALL_CPU_SECONDS', 'CALL_ADDRESS_BYTES', 'CALL_FILE_BYTES', 'CALL_OPEN_FILES']} == {'CALL_ELAPSED_SECONDS': '30', 'CALL_CPU_SECONDS': '20', 'CALL_ADDRESS_BYTES': '2147483648', 'CALL_FILE_BYTES': '8388608', 'CALL_OPEN_FILES': '128'})
            check('absent kernel guard stays unconfigured and reported loader facts unknown', values['KERNEL_GUARD'] == 'NOT_CONFIGURED' and values['LOADER_REPORTED_POLICY'] == values['LOADER_REPORTED_PROFILE'] == values['LOADER_REPORTED_GAPS'] == 'UNKNOWN')
            check('expected policy comes from current sharedv2.6 constants and is labelled expected', values['EXPECTED_KERNEL_POLICY'] == 'v2.6' and len(values['EXPECTED_KERNEL_HOOKS'].split(',')) == 13 and values['AGGREGATE_BUDGET_KIND'] == 'DECLARED_CLASS_AS_ONLY')
            for fields in [('SCOPE(*ALL)',), ('SCOPE(*RUNTIME)', 'SCOPE(*RUNTIME)'), ('USER(*ALL)',), ('STATUS(/tmp/fake)',)]:
                bad = call('DSPPOLICY', *fields, success=False)
                check('unsupported policy query has no result or side effect: ' + ' '.join(fields), bad['code'] != 'CPF0000' and not bad.get('tables') and runtime.state() == initial_state)
            status = runtime.directory / 'forged-run'; status.mkdir(mode=0o700)
            (status / 'loader-status').write_text('mode=full\nprotection_active=1\nphase=active\npolicy_version=POLICY-FORGED-FULL\neffective_mode=full\nknown_gaps=none\n')
            (status / 'loader-status').chmod(0o600)
            cli_env = dict(runtime.env, L400_RUNTIME_SOCKET=str(runtime.endpoint), L400_ROOT='/unselected-root', L400_RUN_DIR=str(status), L400_USER_PROFILE='FORGED')
            done = subprocess.run([str(binaries / 'l400cmd'), 'DSPPOLICY', 'SCOPE(*RUNTIME)'], env=cli_env, capture_output=True, text=True, timeout=10)
            report['operations'].append({'kind': 'CLI', 'exit': done.returncode, 'stdout': done.stdout, 'stderr': done.stderr})
            check('CLI ignores forged ambient catalog identity and loaderfull claims', done.returncode == 0 and 'BATCH_ADMISSION_HOST_SECONDS: 45' in done.stdout and 'KERNEL_GUARD: NOT_CONFIGURED' in done.stdout and 'POLICY-FORGED-FULL' not in done.stdout)
            done = subprocess.run([str(binaries / 'l400cmd'), 'DSPPOLICY'], env=dict(runtime.env, L400_RUN_DIR=str(status)), capture_output=True, text=True, timeout=5)
            check('unconfigured CLI explicitly fails instead of trusting ambient loader', done.returncode == 1 and 'authenticated runtime' in done.stdout + done.stderr and 'POLICY-FORGED-FULL' not in done.stdout + done.stderr)
            runtime.compile_member('POLICYCL', 'PGM\nDSPPOLICY SCOPE(*RUNTIME)\nENDPGM\n')
            check('catalog-compiled CL uses bound current runtime policy', 'BATCH_ADMISSION_HOST_SECONDS: 45' in call('CALL', 'PGM(QGPL/POLICYCL)')['message'])
            runtime.compile_member('POLICYC', C_SOURCE, 'C')
            message = call('CALL', 'PGM(QGPL/POLICYC)')['message']
            witness = re.search(r'POLICY_CHILD\|cpu=(\d+,\d+)\|as=(\d+,\d+)\|file=(\d+,\d+)\|nofile=(\d+,\d+)\|nice=(-?\d+)\|uid=(\d+)', message)
            report['interactive_child_output'] = message
            check('native C default wrapper reports configuration and actually applied CPU/AS/FSIZE/NOFILE', witness is not None and witness.groups()[:4] == ('20,20', '2147483648,2147483648', '8388608,8388608', '128,128') and witness.group(6) == str(os.getuid()))
            check('unclassified child inherits actual daemon nice', int(witness.group(5)) == os.getpriority(os.PRIO_PROCESS, runtime.child.pid) and 'RUNPTY_NICE_TARGET: INHERIT' in message)
            call('L400CRTCLS', 'CLS(QGPL/POLCLS)', 'CPUSEC(3)', 'MEMMB(256)', 'TIMEOUT(5)', 'RUNPTY(99)')
            call('L400CRTJOBD', 'JOBD(QGPL/POLJOBD)', 'CLS(QGPL/POLCLS)', 'JOBQ(QBATCH)', 'CURLIB(QGPL)', 'INLLIBL(QSYS QGPL)')
            number = call('SBMJOB', 'CMD(CALL PGM(QGPL/POLICYC))', 'JOBD(QGPL/POLJOBD)')['message'].split()[1]
            deadline = time.monotonic() + 10
            while runtime.state()['jobs'][number]['state'] not in ['Completed', 'Failed', 'Interrupted', 'Cancelled']:
                if time.monotonic() > deadline:
                    raise TimeoutError('native policy child')
                time.sleep(.05)
            message = call('DSPJOBLOG', f'JOB({number})')['message']
            report['classified_child_output'] = message
            check('actual classified native C job completes with normal exit', runtime.state()['jobs'][number]['state'] == 'Completed' and runtime.state()['jobs'][number]['result'] == {'Exit': 0})
            check('classified policy shows captured45 and minclass5 while current host stays45', all(text in message for text in ['BATCH_ADMISSION_HOST_SECONDS: 45', 'BATCH_CAPTURED_HOST_SECONDS: 45', 'CALL_ELAPSED_SECONDS: 5', 'CALL_CPU_SECONDS: 3', 'CALL_ADDRESS_BYTES: 268435456', 'RUNPTY_NICE_TARGET: 19']))
            check('classified child actually reads matching RLIMIT soft/hard and nice19', f'POLICY_CHILD|cpu=3,3|as=268435456,268435456|file=8388608,8388608|nofile=128,128|nice=19|uid={os.getuid()}' in message)
            canary = runtime.directory / 'canary'; canary.mkdir(mode=0o700)
            marker = canary / 'executed'; executable = canary / 'l400cmd'
            executable.write_text('#!/bin/sh\nprintf called > "' + str(marker) + '"\nexit 88\n'); executable.chmod(0o700)
            probe_env = dict(runtime.env, PATH=str(canary) + os.pathsep + runtime.env['PATH'], L400_RUN_DIR=str(status), L400_USER_PROFILE='FORGED', L400_ROOT='/unselected-root')
            done = subprocess.run([str(binaries / 'examples/runtime_policy_probe'), str(runtime.endpoint), str(runtime.directory / 'absent.sock')], env=probe_env, capture_output=True, text=True, timeout=10)
            report['operations'].append({'kind': 'TUI', 'exit': done.returncode, 'stdout': done.stdout, 'stderr': done.stderr})
            check('real policy TUI132/80 same session F4/F5 and dead socket no CLI fallback', done.returncode == 0 and 'PASS policy bound-session132/80' in done.stdout and not marker.exists())
            original = os.getxattr(cmd, 'user.l400.cmd.schema'); os.setxattr(cmd, 'user.l400.cmd.schema', b'72')
            check('stale command catalog refuses policy without repairing metadata', call('DSPPOLICY', success=False)['code'] != 'CPF0000' and os.getxattr(cmd, 'user.l400.cmd.schema') == b'72')
            os.setxattr(cmd, 'user.l400.cmd.schema', original)
            before = runtime.state(); runtime.stop(); runtime.start()
            check('restart preserves configured host45 and scheduler without replay', settings(call('DSPPOLICY'))['BATCH_ADMISSION_HOST_SECONDS'] == '45' and runtime.state() == before)
            check('own forged loader fixture was neither trusted nor modified', 'POLICY-FORGED-FULL' in (status / 'loader-status').read_text())
            report['result'] = 'PASS'
    finally:
        if runtime:
            report['commands'] = runtime.calls; report['runtime_log'] = runtime.runtime_log
        args.evidence.parent.mkdir(parents=True, exist_ok=True)
        args.evidence.write_text(json.dumps(report, indent=2) + '\n')


if __name__ == '__main__':
    main()
