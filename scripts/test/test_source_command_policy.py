#!/usr/bin/env python3
"""Registered source command authority in private same-UID fixtures only."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
from local_runtime_fixture import PrivateRuntime


def sha(p):
    return hashlib.sha256(p.read_bytes()).hexdigest()


def attrs(p):
    return {n: os.getxattr(p, n) for n in os.listxattr(p)}


def restore(p, values):
    for n in set(os.listxattr(p)) - set(values):
        os.removexattr(p, n)
    for n, v in values.items():
        os.setxattr(p, n, v)


def snapshot(root):
    return {str(p.relative_to(root)): (p.is_dir(), b'' if p.is_dir() else p.read_bytes(), attrs(p))
            for p in [root, *sorted(root.rglob('*'))]}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--bin-dir', type=Path, required=True)
    parser.add_argument('--evidence', type=Path, required=True)
    args = parser.parse_args()
    if args.evidence.exists():
        parser.error('Preserve existing evidence')
    b = args.bin_dir.resolve()
    report = {'result': 'FAIL', 'scope': 'Actual authenticated registered source command QSYS definition/USE gates, file authority/revision/journal unchanged; synthetic catalog/owner/grant/unsafe entry mutations in fresh private own-UID fixtures only. No real user data, NSS/host/security/access/credentials/containers/installation/remote changes or full/ARM64/foreignUID/currentPG/ISO/Oracle/LLVM acceptance.', 'checks': [], 'commands': [], 'binaries_sha256': {n: sha(b / n) for n in ['l400-bootstrap', 'l400-runtime', 'l400cmd', 'clc', 'c400c', 'libl400.a']}}
    rt = None

    def check(label, ok):
        report['checks'].append({'label': label, 'status': 'PASS' if ok else 'FAIL'})
        print(('PASS ' if ok else 'FAIL ') + label, flush=True)
        if not ok:
            raise AssertionError(label)

    def run(argv, env):
        p = subprocess.run(list(map(str, argv)), env=env, capture_output=True, text=True, timeout=25)
        report['commands'].append({'argv': list(map(str, argv)), 'exit': p.returncode, 'stdout': p.stdout, 'stderr': p.stderr})
        return p

    try:
        with PrivateRuntime(b) as rt:
            call = rt.call
            for name in ['SRC', 'DST']:
                call('CRTSRCPF', f'FILE(QGPL/{name})')
            src, dst, lib = rt.root / 'QGPL/SRC', rt.root / 'QGPL/DST', rt.root / 'QGPL'
            for name in ['BASE', 'LEGACY', 'REMOVE']:
                call('ADDPFM', 'FILE(QGPL/SRC)', f'MBR({name})', 'SRCTYPE(C)')

            def read():
                return call('L400SRC', 'OP(READ)', 'FILE(QGPL/SRC)', 'MBR(BASE)')

            def write(text):
                rev = read()['tables'][0]['rows'][0][1]
                call('L400SRC', 'OP(WRITE)', 'FILE(QGPL/SRC)', 'MBR(BASE)', f'REVISION({rev})', "CONTENT('" + text.replace("'", "''") + "')")

            write('source command policy fixture\n')
            initial = read()['tables'][0]['rows'][0][1]
            operations = [
                ('CRTSRCPF', ['FILE(QGPL/CREATED)'], lambda x: (lib / 'CREATED').is_dir()),
                ('WRKMBRPDM', ['FILE(QGPL/SRC)'], lambda x: bool(x['tables'][0]['rows'])),
                ('ADDPFM', ['FILE(QGPL/SRC)', 'MBR(ADDED)'], lambda x: (src / 'ADDED').is_file()),
                ('CPYMBR', ['FILE(QGPL/SRC)', 'MBR(BASE)', 'TOFILE(QGPL/DST)', 'TOMBR(LEGACYCOPY)'], lambda x: (dst / 'LEGACYCOPY').read_bytes() == (src / 'BASE').read_bytes()),
                ('CPYSRCF', ['FROMFILE(QGPL/SRC)', 'FROMMBR(BASE)', 'TOFILE(QGPL/DST)', 'TOMBR(EXACTCOPY)'], lambda x: (dst / 'EXACTCOPY').read_bytes() == (src / 'BASE').read_bytes()),
                ('CHGMBRD', ['FILE(QGPL/SRC)', 'MBR(BASE)', "TEXT('changed legacy')"], lambda x: os.getxattr(src / 'BASE', 'user.l400.text') == b'changed legacy'),
                ('CHGPFM', ['FILE(QGPL/SRC)', 'MBR(BASE)', 'SRCTYPE(CBL)'], lambda x: os.getxattr(src / 'BASE', 'user.l400.srctype') == b'CBL'),
                ('DLTMBR', ['FILE(QGPL/SRC)', 'MBR(LEGACY)', 'CONFIRM(*YES)'], lambda x: not (src / 'LEGACY').exists()),
                ('RMVM', ['FILE(QGPL/SRC)', 'MBR(REMOVE)'], lambda x: not (src / 'REMOVE').exists()),
            ]

            def denied(command, arguments, message=None):
                before = snapshot(lib)
                result = call(command, *arguments, success=False)
                return result['code'] == 'CPF0001' and result.get('tables', []) == [] and bool(result.get('session')) and snapshot(lib) == before and (message is None or message in result['message'])

            def public(command, authority):
                call('GRTOBJAUT', f'OBJ(QSYS/{command})', 'OBJTYPE(*CMD)', 'USER(*PUBLIC)', f'AUT({authority})')
                p = rt.root / 'QSYS' / command
                os.setxattr(p, 'user.l400.owner', b'SYNTHETICOWNER')
                os.setxattr(p, 'user.l400.owner_uid', b'4294967294')

            for command, arguments, effect in operations:
                p = rt.root / 'QSYS' / command
                saved = attrs(p)
                os.setxattr(p, 'user.l400.cmd.schema', b'78')
                try:
                    check(command + ' stale definition denies without source/catalog effects or repair', denied(command, arguments, 'Command definition differs') and os.getxattr(p, 'user.l400.cmd.schema') == b'78')
                finally:
                    restore(p, saved)
                public(command, '*EXCLUDE')
                try:
                    check(command + ' synthetic CMD USE exclusion denies without file effects', denied(command, arguments, 'unauthorized'))
                finally:
                    restore(p, saved)
                public(command, '*USE')
                try:
                    result = call(command, *arguments)
                    check(command + ' current CMD USE suffices independently of operation authority label', effect(result))
                finally:
                    restore(p, saved)

            check('nine registered source commands retain shared metadata86', all(os.getxattr(rt.root / 'QSYS' / name, 'user.l400.cmd.schema') == b'86' for name, _, _ in operations))
            cmd = rt.root / 'QSYS/CPYSRCF'
            cmd_saved = attrs(cmd)
            copy_args = ['FROMFILE(QGPL/SRC)', 'FROMMBR(BASE)', 'TOFILE(QGPL/DST)', 'TOMBR(TAMPER)']
            for attr, value in [('objtype', b'*PGM'), ('cmd.text', b'synthetic mismatch'), ('cmd.authority', b'*USE'), ('cmd.status', b'synthetic mismatch'), ('cmd.params', b'synthetic mismatch'), ('id', b'bad/id')]:
                os.setxattr(cmd, 'user.l400.' + attr, value)
                try:
                    check('synthetic catalog ' + attr + ' tampering refuses without repair/effect', denied('CPYSRCF', copy_args) and os.getxattr(cmd, 'user.l400.' + attr) == value)
                finally:
                    restore(cmd, cmd_saved)
            os.removexattr(cmd, 'user.l400.cmd.schema')
            try:
                check('missing current schema is not adopted by source execution', denied('CPYSRCF', copy_args) and 'user.l400.cmd.schema' not in os.listxattr(cmd))
            finally:
                restore(cmd, cmd_saved)

            held = rt.directory / 'saved-cmd'
            for kind in ['symlink', 'hardlink', 'fifo', 'directory', 'missing']:
                cmd.rename(held)
                try:
                    if kind == 'symlink':
                        cmd.symlink_to(held)
                    elif kind == 'hardlink':
                        os.link(held, cmd)
                    elif kind == 'fifo':
                        os.mkfifo(cmd)
                    elif kind == 'directory':
                        cmd.mkdir()
                    check('synthetic CMD ' + kind + ' refuses promptly without file effects', denied('CPYSRCF', copy_args))
                finally:
                    if kind == 'directory':
                        cmd.rmdir()
                    elif kind != 'missing':
                        cmd.unlink()
                    held.rename(cmd)
            qsys = rt.root / 'QSYS'
            qsys_saved = attrs(qsys)
            os.setxattr(qsys, 'user.l400.objtype', b'*FILE')
            try:
                check('current QSYS library type required before member action', denied('CPYSRCF', copy_args))
            finally:
                restore(qsys, qsys_saved)
            call('GRTOBJAUT', 'OBJ(QSYS/QSYS)', 'OBJTYPE(*LIB)', 'USER(*PUBLIC)', 'AUT(*EXCLUDE)')
            os.setxattr(qsys, 'user.l400.owner', b'SYNTHETICOWNER')
            os.setxattr(qsys, 'user.l400.owner_uid', b'4294967294')
            try:
                check('synthetic QSYS USE exclusion independently denies registered action', denied('CPYSRCF', copy_args))
            finally:
                restore(qsys, qsys_saved)

            src_saved, dst_saved = attrs(src), attrs(dst)
            call('GRTOBJAUT', 'OBJ(QGPL/SRC)', 'OBJTYPE(*FILE)', 'USER(*PUBLIC)', 'AUT(*USE)')
            os.setxattr(src, 'user.l400.owner', b'SYNTHETICOWNER')
            os.setxattr(src, 'user.l400.owner_uid', b'4294967294')
            try:
                before = snapshot(lib)
                read_result = read()
                rev = read_result['tables'][0]['rows'][0][1]
                call('L400SRC', 'OP(WRITE)', 'FILE(QGPL/SRC)', 'MBR(BASE)', f'REVISION({rev})', "CONTENT('blocked')", success=False)
                call('RMVM', 'FILE(QGPL/SRC)', 'MBR(BASE)', success=False)
                call('ADDPFM', 'FILE(QGPL/SRC)', 'MBR(NOCHANGE)', success=False)
                check('valid CMD does not replace source CHANGE/ALL; internal USE read stays allowed', snapshot(lib) == before and bool(read_result['tables']))
            finally:
                restore(src, src_saved)
            call('GRTOBJAUT', 'OBJ(QGPL/DST)', 'OBJTYPE(*FILE)', 'USER(*PUBLIC)', 'AUT(*USE)')
            os.setxattr(dst, 'user.l400.owner', b'SYNTHETICOWNER')
            os.setxattr(dst, 'user.l400.owner_uid', b'4294967294')
            try:
                check('valid CMD does not replace copy target CHANGE authority', denied('CPYSRCF', copy_args))
            finally:
                restore(dst, dst_saved)
            check('internal L400SRC remains without a fabricated CMD object', not (qsys / 'L400SRC').exists())
            os.setxattr(qsys / 'ADDPFM', 'user.l400.cmd.schema', b'78')
            try:
                write('authorized internal source write\n')
                check('existing internal READ/WRITE use file rights without unrelated ADDPFM CMD dependency', read()['tables'][0]['rows'][0][0] == 'authorized internal source write\n')
            finally:
                os.setxattr(qsys / 'ADDPFM', 'user.l400.cmd.schema', b'86')
            rev = read()['tables'][0]['rows'][0][1]
            before = snapshot(lib)
            call('CHGPFM', 'FILE(QGPL/SRC)', 'MBR(BASE)', 'REVISION(stale)', "TEXT('no')", success=False)
            check('current CMD preserves existing source revision precondition', snapshot(lib) == before and rev != initial)

            rt.compile_member('GUARDCL', 'PGM\nCPYSRCF FROMFILE(QGPL/SRC) FROMMBR(BASE) TOFILE(QGPL/DST) TOMBR(CLBOUND)\nENDPGM\n')
            c = r'''#include <stdio.h>
extern unsigned int l400_command_buffer(const unsigned char*,unsigned int);
int main(void){const unsigned char cmd[]="CPYSRCF FROMFILE(QGPL/SRC) FROMMBR(BASE) TOFILE(QGPL/DST) TOMBR(CBOUND)";unsigned int rc=l400_command_buffer(cmd,sizeof(cmd)-1);puts(rc?"C-COMMAND-DENIED":"C-COMMAND-OK");return 0;}
'''
            rt.compile_member('GUARDC', c, 'C')
            env = dict(rt.env, L400_RUNTIME_SOCKET=str(rt.endpoint))
            alias = rt.directory / 'CPYSRCF'
            alias.symlink_to(b / 'l400cmd')
            os.setxattr(cmd, 'user.l400.cmd.schema', b'78')
            try:
                p = run([b / 'l400cmd', 'cpysrcf', *copy_args], env)
                check('actual CLI lowercase command cannot bypass current CMD gate', p.returncode != 0 and 'Command definition differs' in p.stdout + p.stderr and not (dst / 'TAMPER').exists())
                p = run([alias, *copy_args], env)
                check('private packaged-style alias shares current CMD denial', p.returncode != 0 and not (dst / 'TAMPER').exists())
                call('CALL', 'PGM(QGPL/GUARDCL)', success=False)
                check('compiled CL source command returns denial without target publication', not (dst / 'CLBOUND').exists())
                result = call('CALL', 'PGM(QGPL/GUARDC)')
                check('actual C command buffer observes same denial without ABI changes', 'C-COMMAND-DENIED' in result['message'] and not (dst / 'CBOUND').exists())
                rt.stop()
                rt.start()
                check('restart preserves stale CMD and denies without adopting or repairing it', denied('CPYSRCF', copy_args) and os.getxattr(cmd, 'user.l400.cmd.schema') == b'78')
            finally:
                restore(cmd, cmd_saved)
            call('CALL', 'PGM(QGPL/GUARDCL)')
            result = call('CALL', 'PGM(QGPL/GUARDC)')
            p = run([alias, *copy_args], env)
            check('explicit fixture metadata restoration permits CL C and alias normally', p.returncode == 0 and 'C-COMMAND-OK' in result['message'] and all((dst / n).read_bytes() == (src / 'BASE').read_bytes() for n in ['CLBOUND', 'CBOUND', 'TAMPER']))
            call('CPYSRCF', 'FROMFILE(QGPL/SRC)', 'FROMMBR(*FIRST)', 'TOFILE(QGPL/DST)', 'TOMBR(FIRST)')
            check('existing FIRST selector shares uniform policy and remains available', (dst / 'FIRST').read_bytes() == (src / 'ADDED').read_bytes())
            report['result'] = 'PASS'
    except BaseException as error:
        report['error'] = repr(error)
        raise
    finally:
        if rt is not None:
            report['runtime_log'] = rt.runtime_log
            report['operations'] = rt.calls
        args.evidence.parent.mkdir(parents=True, exist_ok=True)
        args.evidence.write_text(json.dumps(report, indent=2) + '\n')


if __name__ == '__main__':
    main()
