#!/usr/bin/env python3
"""CL RETURN completes current PGM/module through actual authenticated C toolchains."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
import time
from command_schema import command_schema
from local_runtime_fixture import PrivateRuntime

CASES = {
    'RETPLAIN': "PGM\nSNDPGMMSG MSG('RET_BEFORE')\nRETURN\nCRTLIB LIB(RETBAD)\nSNDPGMMSG MSG('RET_AFTER')\nENDPGM\n",
    'RETBRANCH': "PGM\nIF COND(1 *EQ 1) THEN(RETURN)\nCRTLIB LIB(RETBAD)\nENDPGM\n",
    'RETLOOP': "PGM\nDOWHILE COND(1 *EQ 1)\nRETURN\nENDDO\nCRTLIB LIB(RETBAD)\nENDPGM\n",
    'RETUNTIL': "PGM\nDOUNTIL COND(1 *EQ 0)\nRETURN\nENDDO\nCRTLIB LIB(RETBAD)\nENDPGM\n",
    'RETCMD': "PGM\nDCL VAR(&A) TYPE(*CHAR) LEN(1)\nCHGVAR VAR(&A) VALUE('too long')\nMONMSG MSGID(CPF0006) EXEC(RETURN)\nCRTLIB LIB(RETBAD)\nENDPGM\n",
    'RETPROG': "PGM\nDCL VAR(&A) TYPE(*CHAR) LEN(1)\nMONMSG MSGID(CPF0006) EXEC(RETURN)\nCHGVAR VAR(&A) VALUE('too long')\nCRTLIB LIB(RETBAD)\nENDPGM\n",
    'RETCMPO': "PGM\nIF COND(1 *EQ 1) THEN(DO)\nRETURN\nENDDO\nMONMSG MSGID(CPF0006) EXEC(CRTLIB LIB(RETHAND))\nCRTLIB LIB(RETBAD)\nENDPGM\n",
    'RETERR': "PGM\nDCL VAR(&A) TYPE(*CHAR) LEN(1)\nCHGVAR VAR(&A) VALUE('too long')\nRETURN\nCRTLIB LIB(RETBAD)\nENDPGM\n",
    'RETFALSE': "PGM\nIF COND(1 *EQ 0) THEN(RETURN)\nSNDPGMMSG MSG('RET_CONTINUED')\nENDPGM\n",
}
CALLER = r'''#include <stdio.h>
#include "@HEADER@"
extern unsigned int L400CL_RET(unsigned int,const char*const*);
extern unsigned int L400CL_RETMON(unsigned int,const char*const*);
extern unsigned int L400CL_RETLOOP(unsigned int,const char*const*);
extern unsigned int L400CL_RETERR(unsigned int,const char*const*);
int main(void) {
 if(L400CL_RET(0,NULL)||L400CL_RETMON(0,NULL)||L400CL_RETLOOP(0,NULL))return 31;
 puts("C_CALLER_AFTER_RETURN");
 if(l400_command_buffer((const unsigned char*)"DSPLIBL",7))return 32;
 if(L400CL_RETERR(0,NULL)!=6||l400_last_cpf_code()!=6)return 33;
 puts("C_CALLER_EXACT_CPF0006");l400_clear_status();
 puts("C_CALLER_CONTINUED");return (int)l400_finish_program();
}
'''


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def attrs(path):
    return {k: os.getxattr(path, k) for k in os.listxattr(path)}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--bin-dir', type=Path, required=True)
    parser.add_argument('--evidence', type=Path, required=True)
    args = parser.parse_args()
    if args.evidence.exists():
        parser.error('Preserve existing evidence')
    report = {'result': 'FAIL', 'checks': [], 'scope': 'Actual current UID/private authenticated runtime, CL PGM/CL text-v1 modules/C static caller, source diagnostics and failed replacement, batch/CLI/restart. No LLVM optional lowering/build, RPG/COBOL ABI expansion, value-return ABI, foreignUID/proc/host permissions/PG/Oracle/ARM64/full/ISO/powerloss acceptance.'}
    runtime = None

    def check(label, value):
        report['checks'].append({'label': label, 'status': 'PASS' if value else 'FAIL'})
        if not value:
            raise AssertionError(label)
        print('PASS', label, flush=True)

    try:
        with PrivateRuntime(args.bin_dir) as runtime:
            call = runtime.call
            check('authenticated existing UID', runtime.session.info['uid'] == os.getuid())
            for name, text in CASES.items():
                runtime.compile_member(name, text)
                if name == 'RETERR':
                    result = call('CALL', f'PGM(QGPL/{name})', success=False)
                    check('unhandled CPF before RETURN is not cleared or masked', result['code'] == 'CPF0006' and not (runtime.root / 'RETBAD').exists())
                else:
                    result = call('CALL', f'PGM(QGPL/{name})')
                    check(name + ' local normal completion skips following effects', result['code'] == 'CPF0000' and 'RET_AFTER' not in result['message'] and not (runtime.root / 'RETBAD').exists() and not (runtime.root / 'RETHAND').exists())
                    if name == 'RETFALSE':
                        check('unselected RETURN leaves following code reachable', 'RET_CONTINUED' in result['message'])
                if name != 'RETPLAIN':
                    # CALL completed synchronously; preserve the source for CRTCLMOD,
                    # while releasing this single-use synthetic executable through
                    # the catalog instead of accumulating all statically linked PGMs.
                    call('DLTOBJ', f'OBJ(QGPL/{name})', 'CONFIRM(*YES)')
                    check(name + ' single-use PGM retired with source retained', not (runtime.root / 'QGPL' / name).exists() and (runtime.root / 'QGPL/CTXSRC' / name).is_file())
            for module, member, entry in [('RETMOD','RETPLAIN','L400CL_RET'),('MONMOD','RETCMD','L400CL_RETMON'),('LOOPMOD','RETLOOP','L400CL_RETLOOP'),('ERRMOD','RETERR','L400CL_RETERR')]:
                call('CRTCLMOD', f'MODULE(QGPL/{module})', 'SRCFILE(QGPL/CTXSRC)', f'SRCMBR({member})', f'ENTRY({entry})')
            source = CALLER.replace('@HEADER@', str(Path(__file__).resolve().parents[2] / 'libl400/include/l400_runtime.h'))
            call('ADDPFM', 'FILE(QGPL/CTXSRC)', 'MBR(RETCALL)', 'SRCTYPE(C)')
            revision = call('L400SRC', 'OP(READ)', 'FILE(QGPL/CTXSRC)', 'MBR(RETCALL)')['tables'][0]['rows'][0][1]
            quoted = "'" + source.replace("'", "''") + "'"
            call('L400SRC', 'OP(WRITE)', 'FILE(QGPL/CTXSRC)', 'MBR(RETCALL)', f'CONTENT({quoted})', f'REVISION({revision})')
            call('CRTPGM', 'PGM(QGPL/RETBOUND)', 'SRCFILE(QGPL/CTXSRC)', 'SRCMBR(RETCALL)', 'MODULE(QGPL/RETMOD QGPL/MONMOD QGPL/LOOPMOD QGPL/ERRMOD)')
            bound = call('CALL', 'PGM(QGPL/RETBOUND)')
            check('C caller continues after plain handler and loop module RETURN', 'C_CALLER_AFTER_RETURN' in bound['message'] and 'C_CALLER_CONTINUED' in bound['message'])
            check('module boundary preserves exact CPF without completing outer CALL', 'C_CALLER_EXACT_CPF0006' in bound['message'] and bound['code'] == 'CPF0000')
            manifest = dict(line.split('=', 1) for line in os.getxattr(runtime.root / 'QGPL/RETBOUND','user.l400.toolchain.manifest').decode().splitlines())
            check('existing captured CL text-v1 static binding unchanged', manifest['module_count'] == '4' and all(manifest[f'module_{i}_abi'] == 'l400-cl-text-v1' for i in range(4)))
            good = runtime.root / 'QGPL/RETPLAIN'
            module = runtime.root / 'QGPL/RETMOD'
            old_program, old_module = good.read_bytes(), module.read_bytes()
            old_program_attrs, old_module_attrs = attrs(good), attrs(module)
            bad = ['RETURN 0','RETURN RTNVAL(0)','RETURN VALUE(&A)','IF COND(1 *EQ 1) THEN(RETURN 0)','MONMSG MSGID(CPF0006) EXEC(RETURN RTNVAL(0))']
            for index, command in enumerate(bad):
                name = 'BADRET' + str(index)
                call('ADDPFM', 'FILE(QGPL/CTXSRC)', f'MBR({name})', 'SRCTYPE(CLP)')
                revision = call('L400SRC', 'OP(READ)', 'FILE(QGPL/CTXSRC)', f'MBR({name})')['tables'][0]['rows'][0][1]
                text = 'PGM\n' + command + '\nENDPGM\n'
                quoted = "'" + text.replace("'", "''") + "'"
                call('L400SRC', 'OP(WRITE)', 'FILE(QGPL/CTXSRC)', f'MBR({name})', f'CONTENT({quoted})', f'REVISION({revision})')
                rejected = call('CRTCLPGM', 'PGM(QGPL/RETPLAIN)', 'SRCFILE(QGPL/CTXSRC)', f'SRCMBR({name})', 'REPLACE(*YES)', success=False)
                check('invalid RETURN PGM operand rejected before replacement: ' + str(index), 'RETURN' in rejected['message'] and good.read_bytes() == old_program and attrs(good) == old_program_attrs)
                rejected = call('CRTCLMOD', 'MODULE(QGPL/RETMOD)', 'SRCFILE(QGPL/CTXSRC)', f'SRCMBR({name})', 'ENTRY(L400CL_RET)', 'REPLACE(*YES)', success=False)
                check('invalid RETURN module operand rejected before replacement: ' + str(index), 'RETURN' in rejected['message'] and module.read_bytes() == old_module and attrs(module) == old_module_attrs)
            check('failed replacements preserve executable PGM and static mixed caller', 'RET_BEFORE' in call('CALL', 'PGM(QGPL/RETPLAIN)')['message'] and 'C_CALLER_CONTINUED' in call('CALL', 'PGM(QGPL/RETBOUND)')['message'])
            number = call('SBMJOB', 'CMD(CALL PGM(QGPL/RETPLAIN))', 'JOB(RETJOB)')['message'].split()[1]
            deadline = time.monotonic() + 40
            while runtime.state()['jobs'][number]['state'] not in ['Completed','Failed','Interrupted','Ended','Cancelled']:
                if time.monotonic() > deadline:
                    raise AssertionError('native CL RETURN batch terminal')
                time.sleep(.01)
            log = call('DSPJOBLOG', f'JOB({number})')
            check('batch CL RETURN completes and reserves ordinary CALL result', runtime.state()['jobs'][number]['state'] == 'Completed' and 'RET_BEFORE' in log['message'] and 'RET_AFTER' not in log['message'])
            check('RETURN stays compiler intrinsic without runtime command dispatch', all(row[2] not in ['RETURN','CRTLIB'] for row in log['tables'][0]['rows']))
            env = dict(runtime.env, L400_RUNTIME_SOCKET=str(runtime.endpoint))
            env.pop('L400_RUNTIME_FD', None)
            cli = subprocess.run([str(runtime.binaries / 'l400cmd'),'CALL','PGM(QGPL/RETPLAIN)'], env=env, capture_output=True, text=True, timeout=10)
            check('configured CLI CALL reports normal local RETURN', cli.returncode == 0 and 'RET_BEFORE' in cli.stdout and 'RET_AFTER' not in cli.stdout)
            ids = [os.getxattr(p, 'user.l400.id') for p in [good,module,runtime.root/'QGPL/RETBOUND']]
            runtime.stop()
            runtime.start()
            check('daemon restart retains PGM/module identities and static CALL behavior', [os.getxattr(p,'user.l400.id') for p in [good,module,runtime.root/'QGPL/RETBOUND']] == ids and 'C_CALLER_CONTINUED' in call('CALL','PGM(QGPL/RETBOUND)')['message'] and runtime.state()['jobs'][number]['state'] == 'Completed')
            check('command schema matches the source and no following catalog effects', os.getxattr(runtime.root/'QSYS/CRTCLPGM','user.l400.cmd.schema') == command_schema() and not (runtime.root/'RETBAD').exists() and not (runtime.root/'RETHAND').exists())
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
        raise SystemExit(report.get('error','FAIL'))


if __name__ == '__main__':
    main()
