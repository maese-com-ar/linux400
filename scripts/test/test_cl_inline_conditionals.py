#!/usr/bin/env python3
"""Recursive inline CL conditionals, static validation, CPF and C/static-module continuation."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
import time
from command_schema import command_schema
from local_runtime_fixture import PrivateRuntime

DECL = "PGM\nDCL VAR(&I) TYPE(*INT) LEN(2) VALUE(0)\nDCL VAR(&J) TYPE(*INT) LEN(2) VALUE(0)\nDCL VAR(&N) TYPE(*INT) LEN(2) VALUE(0)\nDCL VAR(&C) TYPE(*CHAR) LEN(1)\n"
NESTED = DECL + "DOWHILE COND(&I *LT 3)\nCHGVAR VAR(&I) VALUE(&I + 1)\nIF COND('x' *EQ 'x') THEN(IF COND(&I *EQ 2) THEN(ITERATE))\nCHGVAR VAR(&N) VALUE(&N + 1)\nCHGVAR VAR(&J) VALUE(0)\nDOUNTIL COND(&J *GE 3)\nCHGVAR VAR(&J) VALUE(&J + 1)\nIF COND('x' *EQ 'x') THEN(IF COND(&J *EQ 2) THEN(LEAVE))\nCHGVAR VAR(&N) VALUE(&N + 10)\nENDDO\nENDDO\nIF COND(&N *NE 22) THEN(SNDPGMMSG MSG('BAD_TOTAL') MSGTYPE(*ESCAPE) MSGID(CPF0006))\nSNDPGMMSG MSG('INLINE_TOTAL22')\nRETURN\nCRTLIB LIB(IFBAD)\nENDPGM\n"
NUMERIC = "PGM\nDCL VAR(&V) TYPE(*DEC) LEN(20 2) VALUE(9007199254740992.03)\nIF COND('x' *EQ 'x') THEN(IF COND(&V *GT 9007199254740992.02) THEN(CHGVAR VAR(&V) VALUE(&V + 0.01)))\nIF COND('x' *EQ 'y') THEN(IF COND(1 *EQ 1) THEN(CRTLIB LIB(IFBAD)))\nSNDPGMMSG MSG(&V)\nENDPGM\n"
PREDICATE = "PGM\nIF COND('x' *EQ 'x') THEN(IF COND('x' *EQ 'x') THEN(DCL VAR(&V) TYPE(*DEC) LEN(20 2) VALUE(9007199254740992.03)))\nIF COND('x' *EQ 'x') THEN(IF COND(&V *GT 9007199254740992.02) THEN(SNDPGMMSG MSG('PURE_NUMERIC_PREDICATE')))\nENDPGM\n"
ERROR = DECL + "IF COND('x' *EQ 'y') THEN(DO)\nDCL VAR(&U) TYPE(*LGL)\nENDDO\nCHGVAR VAR(&C) VALUE('too long')\nMONMSG MSGID(CPF0006) EXEC(IF COND(*NOT &U) THEN(CRTLIB LIB(IFBAD)))\nCRTLIB LIB(IFBAD)\nENDPGM\n"
CALLER = r'''#include <stdio.h>
#include "@HEADER@"
extern unsigned int L400CL_INLINE(unsigned int,const char*const*);
extern unsigned int L400CL_IFERR(unsigned int,const char*const*);
int main(void){
 if(L400CL_INLINE(0,NULL))return 31;
 puts("C_AFTER_INLINE_RETURN");
 if(l400_command_buffer((const unsigned char*)"DSPLIBL",7))return 32;
 if(L400CL_IFERR(0,NULL)!=6||l400_last_cpf_code()!=6)return 33;
 puts("C_EXACT_CPF0006");l400_clear_status();
 puts("C_CONTINUED");return (int)l400_finish_program();
}
'''


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--bin-dir', type=Path, required=True)
    parser.add_argument('--evidence', type=Path, required=True)
    args = parser.parse_args()
    if args.evidence.exists():
        parser.error('Preserve existing evidence')
    report = {'result':'FAIL','checks':[],'scope':'Current UID/private authenticated runtime and native CL/C tools. No labels, DOFOR, general ILE/valueABI, LLVM, foreignUID/cgroups/host probes/PG/Oracle/ARM64/full/installedISO/powerloss acceptance.'}
    runtime = None

    def check(label, value):
        report['checks'].append({'label':label,'status':'PASS' if value else 'FAIL'})
        if not value:
            raise AssertionError(label)
        print('PASS', label, flush=True)

    def digest(path):
        return hashlib.sha256(path.read_bytes()).hexdigest()

    def attrs(path):
        return {k:os.getxattr(path,k) for k in os.listxattr(path)}

    try:
        with PrivateRuntime(args.bin_dir) as runtime:
            call = runtime.call
            check('authenticated current UID', runtime.session.info['uid'] == os.getuid())
            cases = [('IFGOOD',NESTED,'INLINE_TOTAL22',True),('IFERR',ERROR,'',False),('NUMONLY',NUMERIC,'9007199254740992.04',True),('NUMPRED',PREDICATE,'PURE_NUMERIC_PREDICATE',True)]
            for flow in ['LEAVE','ITERATE']:
                for compound in [False,True]:
                    body = "CHGVAR VAR(&C) VALUE('too long')\n"
                    if compound:
                        body = 'IF COND(1 *EQ 1) THEN(DO)\n' + body + 'ENDDO\n'
                    expected = '1' if flow == 'LEAVE' else '3'
                    text = DECL + "DOUNTIL COND(&I *GE 3)\nCHGVAR VAR(&I) VALUE(&I + 1)\n" + body + f"MONMSG MSGID(CPF0006) EXEC(IF COND('x' *EQ 'x') THEN(IF COND(&I *GT 0) THEN({flow})))\nCRTLIB LIB(IFBAD)\nENDDO\nIF COND(&I *NE {expected}) THEN(SNDPGMMSG MSG('BAD_COUNT') MSGTYPE(*ESCAPE) MSGID(CPF0006))\nSNDPGMMSG MSG('MONITOR_COUNT{expected}')\nENDPGM\n"
                    cases.append((('BRK' if flow == 'LEAVE' else 'CONT')+str(int(compound)),text,'MONITOR_COUNT'+expected,True))
            for name,text,marker,success in cases:
                runtime.compile_member(name,text)
                result = call('CALL',f'PGM(QGPL/{name})',success=success)
                check(name+' preserves exact result and following-effect boundary', (result['code']=='CPF0000' and marker in result['message'] if success else result['code']=='CPF0006') and not (runtime.root/'IFBAD').exists())
                if name != 'IFGOOD':
                    call('DLTOBJ',f'OBJ(QGPL/{name})','CONFIRM(*YES)')
                    check(name+' single-use PGM retired with source retained', not (runtime.root/'QGPL'/name).exists() and (runtime.root/'QGPL/CTXSRC'/name).is_file())
            for name,member,entry in [('IFMOD','IFGOOD','L400CL_INLINE'),('ERRMOD','IFERR','L400CL_IFERR')]:
                call('CRTCLMOD',f'MODULE(QGPL/{name})','SRCFILE(QGPL/CTXSRC)',f'SRCMBR({member})',f'ENTRY({entry})')
            text = CALLER.replace('@HEADER@',str(Path(__file__).resolve().parents[2]/'libl400/include/l400_runtime.h'))

            def write(name,text,kind='CLP'):
                call('ADDPFM','FILE(QGPL/CTXSRC)',f'MBR({name})',f'SRCTYPE({kind})')
                revision = call('L400SRC','OP(READ)','FILE(QGPL/CTXSRC)',f'MBR({name})')['tables'][0]['rows'][0][1]
                quoted = "'"+text.replace("'","''")+"'"
                call('L400SRC','OP(WRITE)','FILE(QGPL/CTXSRC)',f'MBR({name})',f'CONTENT({quoted})',f'REVISION({revision})')

            write('IFCALL',text,'C')
            call('CRTPGM','PGM(QGPL/IFBOUND)','SRCFILE(QGPL/CTXSRC)','SRCMBR(IFCALL)','MODULE(QGPL/IFMOD QGPL/ERRMOD)')
            result = call('CALL','PGM(QGPL/IFBOUND)')
            check('static C caller continues RPC after nested IF and RETURN', all(x in result['message'] for x in ['INLINE_TOTAL22','C_AFTER_INLINE_RETURN','C_CONTINUED']))
            check('failed inline predicate preserves exact CPF at module/C boundary', 'C_EXACT_CPF0006' in result['message'] and result['code']=='CPF0000')
            program = runtime.root/'QGPL/IFGOOD'
            module = runtime.root/'QGPL/IFMOD'
            originals = [(p,digest(p),attrs(p)) for p in [program,module]]
            invalid = ["IF COND('x' *EQ 'x') THEN(IF COND(1 *BOGUS 2) THEN(RETURN))", "IF COND('x' *EQ 'x') THEN(IF COND(1 *EQ 1) THEN(RETURN 0))", "IF COND('x' *EQ 'x') THEN(IF COND(1 *EQ 1) THEN(LEAVE))", "MONMSG MSGID(CPF0006) EXEC(IF COND(1 *EQ 1) THEN(ITERATE))", "IF COND('x' *EQ 'x') THEN(IF COND(1 *EQ 1) THEN(CHGVAR VAR('bad') VALUE(0)))", "IF COND('x' *EQ 'x') THEN(IF COND(1 *EQ 1) THEN(DO))", "MONMSG MSGID(CPF0006) EXEC(DOWHILE COND(1 *EQ 1))"]
            deep = "RETURN"
            for _ in range(33):
                deep = "IF COND('x' *EQ 'x') THEN("+deep+")"
            bad = ['PGM\n'+command+'\nENDPGM\n' for command in invalid+[deep]]
            for index,text in enumerate(bad):
                name = 'BADIF'+str(index)
                write(name,text)
                for command,target,extra in [('CRTCLPGM','PGM(QGPL/IFGOOD)',[]),('CRTCLMOD','MODULE(QGPL/IFMOD)',['ENTRY(L400CL_INLINE)'])]:
                    result = call(command,target,'SRCFILE(QGPL/CTXSRC)',f'SRCMBR({name})','REPLACE(*YES)',*extra,success=False)
                    check(command+' rejects invalid scope/operands before replacement '+str(index), 'CPF0006' in result['message'] and 'line=' in result['message'] and all(digest(p)==h and attrs(p)==a for p,h,a in originals))
            check('rejected sources leave both native PGM and captured caller usable', 'INLINE_TOTAL22' in call('CALL','PGM(QGPL/IFGOOD)')['message'] and 'C_CONTINUED' in call('CALL','PGM(QGPL/IFBOUND)')['message'])
            number = call('SBMJOB','CMD(CALL PGM(QGPL/IFGOOD))','JOB(IFJOB)')['message'].split()[1]
            deadline = time.monotonic()+40
            while runtime.state()['jobs'][number]['state'] not in ['Completed','Failed','Interrupted','Ended','Cancelled']:
                if time.monotonic()>deadline:
                    raise AssertionError('loop batch completion timeout')
                time.sleep(.01)
            log = call('DSPJOBLOG',f'JOB({number})')
            check('batch stores ordinary terminal result after complete loop', runtime.state()['jobs'][number]['state']=='Completed' and 'INLINE_TOTAL22' in log['message'])
            check('nested IF and transfers emit no runtime dispatch or following effect', all(row[2] not in ['IF','LEAVE','ITERATE','CRTLIB'] for row in log['tables'][0]['rows']))
            env = dict(runtime.env,L400_RUNTIME_SOCKET=str(runtime.endpoint));env.pop('L400_RUNTIME_FD',None)
            cli = subprocess.run([str(runtime.binaries/'l400cmd'),'CALL','PGM(QGPL/IFGOOD)'],env=env,capture_output=True,text=True,timeout=10)
            check('configured CLI executes complete CL loop',cli.returncode==0 and 'INLINE_TOTAL22' in cli.stdout)
            paths = [program,module,runtime.root/'QGPL/IFBOUND'];ids=[os.getxattr(p,'user.l400.id') for p in paths]
            runtime.stop();runtime.start()
            check('daemon restart preserves object IDs static binding and terminal batch', ids==[os.getxattr(p,'user.l400.id') for p in paths] and 'C_CONTINUED' in call('CALL','PGM(QGPL/IFBOUND)')['message'] and runtime.state()['jobs'][number]['state']=='Completed')
            check('command schema matches the source and no following catalog effects occur',os.getxattr(runtime.root/'QSYS/CRTCLPGM','user.l400.cmd.schema') == command_schema() and not (runtime.root/'IFBAD').exists())
            report['result']='PASS'
    except Exception as error:
        report['error']=repr(error)
    finally:
        if runtime is not None:
            report['commands']=runtime.calls;report['runtime_log']=runtime.runtime_log[-32768:]
        args.evidence.parent.mkdir(parents=True,exist_ok=True)
        args.evidence.write_text(json.dumps(report,indent=2)+'\n')
    if report['result']!='PASS':
        raise SystemExit(report.get('error','FAIL'))


if __name__=='__main__':
    main()
