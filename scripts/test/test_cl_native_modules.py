#!/usr/bin/env python3
"""Actual native C->CL static text-v1 modules and CPF boundary; own-UID fixture."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import struct
import subprocess
import sys
import tempfile
from local_runtime_fixture import PrivateRuntime


TYPED = """PGM PARM(&TEXT &DECIMAL &NUMBER &FLAG)
DCL VAR(&TEXT) TYPE(*CHAR) LEN(32) VALUE('DEFAULT')
DCL VAR(&DECIMAL) TYPE(*DEC) LEN(18 2) VALUE(9007199254740992.03)
DCL VAR(&NUMBER) TYPE(*INT) LEN(2) VALUE(7)
DCL VAR(&FLAG) TYPE(*LGL) VALUE(1)
SNDPGMMSG MSG('TYPED-BODY')
SNDPGMMSG MSG(&TEXT)
SNDPGMMSG MSG(&DECIMAL)
SNDPGMMSG MSG(&NUMBER)
SNDPGMMSG MSG(&FLAG)
CHGVAR VAR(&NUMBER) VALUE(&NUMBER + 1)
ENDPGM
"""
ESCAPE = "PGM\nSNDPGMMSG MSG('MODULE-ESCAPE') MSGTYPE(*ESCAPE) MSGID(CPF9898)\nSNDPGMMSG MSG('UNREACHABLE')\nENDPGM\n"
HANDLED = "PGM\nSNDPGMMSG MSG('INNER-ESCAPE') MSGTYPE(*ESCAPE) MSGID(CPF9898)\nMONMSG MSGID(CPF9898) EXEC(SNDPGMMSG MSG('INNER-HANDLED'))\nENDPGM\n"
DRIVER = r'''
#include "l400_runtime.h"
#include <stdio.h>
#include <string.h>
extern void l400_set_status_cpf(const char*);
extern uint32_t L400CL_TYPED(uint32_t,const char*const*);
extern uint32_t L400CL_ESCAPE(uint32_t,const char*const*);
extern uint32_t L400CL_HANDLED(uint32_t,const char*const*);
extern uint32_t L400CL_MANY(uint32_t,const char*const*);
static int expected(uint32_t actual,uint32_t value) {
 if(actual!=value || l400_last_cpf_code()!=value) {printf("WRONG-CPF:%u:%u\n",actual,l400_last_cpf_code());return 1;}
 return 0;
}
int main(int argc,char**argv) {
 const char *mode=argc>1?argv[1]:"success";
 const char *good[]={"ñá東京","-9007199254740992.03","32766","0"};
 if(!strcmp(mode,"success")) {
  l400_set_status_cpf("CPF9999");
  l400_cl_module_entry_v1 entry=L400CL_TYPED;
  if(expected(entry(4,good),0) || expected(entry(0,NULL),0) || expected(entry(4,good),0))return 11;
 } else if(!strcmp(mode,"empty")) {
  const char *empty[]={""};if(expected(L400CL_TYPED(1,empty),0))return 12;
 } else if(!strcmp(mode,"typed-negative")) {
  const char *values[4];for(int i=0;i<4;i++)values[i]=good[i];
  int field=argc>2?argv[2][0]-'0':0;
  const char *invalid[]={"012345678901234567890123456789012","90071992547409923.04","32768","2"};
  values[field]=invalid[field];if(expected(L400CL_TYPED(4,values),6))return 13;
 } else if(!strcmp(mode,"invalid-utf8")) {
  const char bad[]={ (char)0xc0,(char)0xaf,0 };const char *values[]={bad};
  if(expected(L400CL_TYPED(1,values),6))return 14;
 } else if(!strcmp(mode,"null-array")) {
  if(expected(L400CL_TYPED(1,NULL),6))return 15;
 } else if(!strcmp(mode,"null-value")) {
  const char *values[]={NULL};if(expected(L400CL_TYPED(1,values),6))return 16;
 } else if(!strcmp(mode,"excess-declared")) {
  if(expected(L400CL_TYPED(5,good),6))return 17;
 } else if(!strcmp(mode,"excess-cap")) {
  if(expected(L400CL_MANY(65,NULL),6))return 18;
 } else if(!strcmp(mode,"length")) {
  char text[L400_CL_MODULE_MAX_ARGUMENT_BYTES+2];memset(text,'A',sizeof(text)-1);text[sizeof(text)-1]=0;
  const char *values[]={text};if(expected(L400CL_TYPED(1,values),6))return 19;
 } else if(!strcmp(mode,"aggregate")) {
  char text[1025];memset(text,'A',1024);text[1024]=0;
  char normal[1024];memset(normal,'B',1023);normal[1023]=0;
  const char *values[L400_CL_MODULE_MAX_PARAMETERS];for(unsigned i=0;i<L400_CL_MODULE_MAX_PARAMETERS;i++)values[i]=normal;
  if(argc>2 && !strcmp(argv[2],"over"))values[0]=text;
  if(expected(L400CL_MANY(64,values),argc>2?6:0))return 20;
 } else if(!strcmp(mode,"escape")) {
  if(expected(L400CL_ESCAPE(0,NULL),9898))return 21;
  l400_clear_status();
  if(expected(L400CL_HANDLED(0,NULL),0))return 22;
  puts("C-HANDLED-MODULE");return (int)l400_finish_program();
 } else if(!strcmp(mode,"propagate")) {
  if(expected(L400CL_ESCAPE(0,NULL),9898))return 23;
  return (int)l400_finish_program();
 } else return 24;
 puts("C-OK");return 0;
}
'''


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def attrs(path):
    return {k: os.getxattr(path, k).hex() for k in os.listxattr(path)}


def manifest(path):
    return dict(line.split('=', 1) for line in os.getxattr(path, 'user.l400.toolchain.manifest').decode().splitlines())


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--bin-dir', required=True, type=Path)
    parser.add_argument('--evidence', required=True, type=Path)
    args = parser.parse_args()
    if args.evidence.exists():
        parser.error('Preserve existing evidence')
    binaries = args.bin_dir.resolve()
    include = Path(__file__).resolve().parents[2] / 'libl400/include'
    env = dict(os.environ, L400_TOOLCHAIN_ARTIFACT_ONLY='1', L400_LIB_PATH=str(binaries))
    for k in ['L400_RUNTIME_SOCKET', 'L400_RUNTIME_FD', 'L400_ROOT', 'L400_RUN_DIR', 'L400_SPOOL_DIR']:
        env.pop(k, None)
    direct = env.copy(); direct.pop('L400_TOOLCHAIN_ARTIFACT_ONLY')
    report = {'result': 'FAIL', 'scope': 'Actual cached native compiler/linker, C->CL static text-v1 ABI, direct producer catalog, real own-UID authenticated outer C CALL/CPF and restart. Synthetic wrong-output producer explicitly labelled. No authenticated CL module import/binding, general ILE/byref/SRVPGM, optional LLVM, installed kernel/ARM64/full/foreignUID/current PG/ISO/Oracle, container/install/host/security/access effects.', 'checks': [], 'commands': [], 'binaries_sha256': {n: digest(binaries / n) for n in ['clc', 'c400c', 'libl400.a', 'l400-runtime']}}
    runtime = None

    def check(label, valid):
        report['checks'].append({'label': label, 'status': 'PASS' if valid else 'FAIL'})
        print(('PASS ' if valid else 'FAIL ') + label, flush=True)
        if not valid:
            raise AssertionError(label)

    def run(argv, selected=env):
        result = subprocess.run(list(map(str, argv)), env=selected, text=True, capture_output=True, timeout=30)
        report['commands'].append({'argv': list(map(str, argv)), 'exit': result.returncode, 'stdout': result.stdout, 'stderr': result.stderr})
        return result

    def compile(source, target, entry='L400CL_TYPED', selected=env):
        return run([binaries / 'clc', '--input', source, '--output', target, '--module', '--entry', entry], selected)

    def link(source, target, modules, selected=env):
        return run([binaries / 'c400c', '--input', source, '--output', target, '-I', include, *[a for m in modules for a in ['--link', m]]], selected)

    try:
        with tempfile.TemporaryDirectory(prefix='l400-cl-native-modules-') as temporary:
            d = Path(temporary); source = d / 'typed.clp'; source.write_text(TYPED); module = d / 'typed.o'
            result = compile(source, module, selected=dict(env, L400_LIB_PATH=str(d / 'absent')))
            check('actual artifact-only CL module emits native nonexec ET_REL without runtime link or catalog attrs', result.returncode == 0 and struct.unpack_from('<H', module.read_bytes(), 16)[0] == 1 and module.stat().st_mode & 0o777 == 0o600 and not any(k.startswith('user.l400.') for k in os.listxattr(module)) and not list(d.glob('.clc-*')))
            modules = [module]
            for name, text in [('ESCAPE', ESCAPE), ('HANDLED', HANDLED), ('MANY', 'PGM PARM(' + ' '.join('&P' + str(i) for i in range(64)) + ")\nSNDPGMMSG MSG('MANY-BODY')\nENDPGM\n")]:
                src = d / (name + '.clp'); src.write_text(text); output = d / (name + '.o')
                result = compile(src, output, 'L400CL_' + name, direct)
                check('actual direct ' + name + ' module records CL ABI entry and checksum without a program signature marker', result.returncode == 0 and os.getxattr(output, 'user.l400.objtype') == b'*MODULE' and os.getxattr(output, 'user.l400.objattr') == b'CL' and output.stat().st_mode & 0o777 == 0o600 and manifest(output).get('module_abi') == 'l400-cl-text-v1' and manifest(output).get('module_entry') == 'L400CL_' + name and manifest(output).get('checksum') == digest(output) and 'user.l400.signature' not in os.listxattr(output))
                modules.append(output)
            main_source = d / 'caller.c'; main_source.write_text(DRIVER); program = d / 'bound'
            result = link(main_source, program, modules, direct)
            check('actual C links four CL modules without helper/main symbol collisions and captures ordered bytes', result.returncode == 0 and manifest(program).get('module_count') == '4' and all(manifest(program).get('module_' + str(i) + '_sha256') == digest(m) for i, m in enumerate(modules)))
            result = run([program, 'success'])
            check('repeated C->CL entries preserve supplied UTF8/exactdecimal/INT/LGL values and reset local defaults and old CPF', result.returncode == 0 and result.stdout.count('TYPED-BODY') == 3 and result.stdout.count('ñá東京') == 2 and result.stdout.count('-9007199254740992.03') == 2 and 'DEFAULT' in result.stdout and '\n[L400 SNDPGMMSG] 7\n' in result.stdout and 'C-OK' in result.stdout)
            result = run([program, 'empty'])
            check('explicit empty argument is distinct from omitted default', result.returncode == 0 and 'DEFAULT' not in result.stdout and 'TYPED-BODY' in result.stdout)
            for i in range(4):
                result = run([program, 'typed-negative', str(i)])
                check('typed argument ' + str(i) + ' fails CPF0006 before CL body or message effects', result.returncode == 0 and 'C-OK' in result.stdout and 'TYPED-BODY' not in result.stdout and '[clc]' not in result.stdout)
            for mode in ['invalid-utf8', 'null-array', 'null-value', 'excess-declared', 'excess-cap', 'length']:
                result = run([program, mode])
                check(mode + ' fails CPF0006 before any CL body/banner effects', result.returncode == 0 and 'C-OK' in result.stdout and '[clc]' not in result.stdout and 'BODY' not in result.stdout)
            result = run([program, 'aggregate'])
            check('64 parameters with exactly65536 bytes including NULs enter the real CL body', result.returncode == 0 and 'MANY-BODY' in result.stdout and 'C-OK' in result.stdout)
            result = run([program, 'aggregate', 'over'])
            check('65537 aggregate bytes fail before any CL entry effects', result.returncode == 0 and 'C-OK' in result.stdout and 'MANY-BODY' not in result.stdout and '[clc]' not in result.stdout)
            result = run([program, 'escape'])
            check('C captures uncaught module CPF9898, clears it and invokes an internally handled CL escape', result.returncode == 0 and 'C-HANDLED-MODULE' in result.stdout and 'INNER-HANDLED' in result.stdout and 'UNREACHABLE' not in result.stdout)
            result = run([program, 'propagate'])
            check('C can explicitly propagate final uncaught CPF as program failure', result.returncode == 1 and 'UNREACHABLE' not in result.stdout)
            old = modules[1].read_bytes(); old_attrs = attrs(modules[1])
            result = compile(source, modules[1], selected=direct)
            check('existing CL module and all catalog metadata survive attempted replacement', result.returncode != 0 and modules[1].read_bytes() == old and attrs(modules[1]) == old_attrs and not list(d.glob('.clc-*')))
            bad = d / 'bad.clp'; bad.write_text('PGM\nCHGVAR VAR(NOAMP) VALUE(1)\nENDPGM\n'); output = d / 'bad.o'
            result = compile(bad, output)
            check('located CL validation fails before module emission without output or staging', result.returncode != 0 and 'CPF0006 line=2' in result.stderr and not output.exists() and not list(d.glob('.clc-*')))
            too_many = d / 'too-many.clp'; too_many.write_text('PGM PARM(' + ' '.join('&P' + str(i) for i in range(65)) + ')\nENDPGM\n'); output = d / 'too-many.o'
            result = compile(too_many, output)
            check('declared parameter count65 is rejected without native producer or publication', result.returncode != 0 and 'at most 64' in result.stderr and not output.exists() and not list(d.glob('.clc-*')))
            for symbol in ['main', 'l400_finish_program', 'L400CL_', 'L400CL_a', 'L400CL_X;', 'L400CL_Á', 'L400CL_' + 'A' * 57]:
                output = d / 'invalid-entry.o'; result = compile(source, output, symbol)
                check('unsafe or reserved entry symbol rejected: ' + symbol, result.returncode != 0 and 'Entry must be' in result.stderr and not output.exists())
            for flags in [['--module'], ['--entry', 'L400CL_TYPED']]:
                output = d / 'missing-flag.o'; result = run([binaries / 'clc', '--input', source, '--output', output, *flags])
                check('module and explicit entry must be requested together: ' + flags[0], result.returncode != 0 and not output.exists())
            max_entry = 'L400CL_' + 'A' * 56; output = d / 'max-entry.o'
            check('maximum63byte safe entry compiles as actual module', compile(source, output, max_entry).returncode == 0 and output.exists())
            # Same private fixture, cached frontend and authenticated CALL. No service
            # module import is implied: standalone C binding creates this catalog PGM.
            with PrivateRuntime(binaries) as runtime:
                installed = runtime.root / 'QGPL/CLBOUND'; result = link(main_source, installed, modules, direct)
                check('own-UID standalone C binder publishes a catalog PGM containing CL static modules', result.returncode == 0 and os.getxattr(installed, 'user.l400.objtype') == b'*PGM')
                response = runtime.call('CALL', 'PGM(QGPL/CLBOUND)', "PARM('escape')")
                check('real authenticated outer C CALL succeeds after handling module CPF instead of receiving early L400RETURNCPF', response['code'] == 'CPF0000' and 'C-HANDLED-MODULE' in response['message'] and 'INNER-HANDLED' in response['message'])
                response = runtime.call('CALL', 'PGM(QGPL/CLBOUND)', "PARM('propagate')", success=False)
                check('real outer C CALL receives CPF9898 only when C explicitly finishes with it', response['code'] == 'CPF9898' and 'UNREACHABLE' not in response['message'])
                native_module = runtime.root / 'QGPL/CLMOD'; result = compile(source, native_module, selected=direct)
                rejected = runtime.call('CALL', 'PGM(QGPL/CLMOD)', success=False)
                check('actual runtime rejects calling native CL module directly by object type', result.returncode == 0 and rejected['code'] == 'CPF0001' and rejected['message'] == 'Not Found: QGPL/CLMOD *PGM')
                # Constructor attrs from standalone CLI cannot replace authenticated catalog provenance.
                runtime.compile_member('MAIN', 'int main(void){return 0;}\n', 'C')
                rejected = runtime.call('CRTPGM', 'PGM(QGPL/BADBOUND)', 'SRCFILE(QGPL/CTXSRC)', 'SRCMBR(MAIN)', 'MODULE(QGPL/CLMOD)', success=False)
                check('catalog service refuses standalone CL descriptor lacking authenticated source record', rejected['code'] != 'CPF0000' and not (runtime.root / 'QGPL/BADBOUND').exists())
                for m in modules:
                    m.unlink()
                runtime.stop(); runtime.start()
                response = runtime.call('CALL', 'PGM(QGPL/CLBOUND)', "PARM('escape')")
                check('static mixed-language PGM survives module artifact deletion and private runtime restart', response['code'] == 'CPF0000' and 'C-HANDLED-MODULE' in response['message'])
            # Deliberately synthetic producer outputs must not acquire MODULE metadata.
            fake = d / 'fake'; fake.mkdir(); producer = fake / 'clang'
            producer.write_text(f'#!{sys.executable}\nimport shutil,sys\nif "--version" in sys.argv:raise SystemExit(0)\nshutil.copyfile({str(program)!r},sys.argv[sys.argv.index("-o")+1])\n'); producer.chmod(0o700)
            output = d / 'wrong-kind.o'; result = compile(source, output, selected=dict(direct, PATH=str(fake) + os.pathsep + env['PATH']))
            check('synthetic successful producer returning executable cannot publish a module', result.returncode != 0 and not output.exists() and not list(d.glob('.clc-*')))
            report['result'] = 'PASS'
    finally:
        if runtime:
            report['operations'] = runtime.calls
            report['runtime_log'] = runtime.runtime_log
        args.evidence.parent.mkdir(parents=True, exist_ok=True)
        args.evidence.write_text(json.dumps(report, indent=2) + '\n')


if __name__ == '__main__':
    main()
