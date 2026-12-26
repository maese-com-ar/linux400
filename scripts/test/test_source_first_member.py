#!/usr/bin/env python3
"""Isolated own-UID CPYSRCF *FIRST; no actual user data or host changes."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
from command_schema import command_schema
from local_runtime_fixture import PrivateRuntime


def sha(p):
    return hashlib.sha256(p.read_bytes()).hexdigest()


def attrs(p):
    return {n: os.getxattr(p, n) for n in os.listxattr(p)}


def restore(p, values):
    for n in set(os.listxattr(p)) - set(values):
        os.removexattr(p, n)
    for n, value in values.items():
        os.setxattr(p, n, value)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--bin-dir', type=Path, required=True)
    parser.add_argument('--evidence', type=Path, required=True)
    args = parser.parse_args()
    if args.evidence.exists():
        parser.error('Preserve existing evidence')
    b = args.bin_dir.resolve()
    report = {'result': 'FAIL', 'scope': 'Actual authenticated CPYSRCF FIRST selector, metadata/default/CLI alias/CL/C dispatch; exact canonical lexical Linux400 name order, bounded1000entries, existing source/dest revision/authority/journal/data records copy contracts. Own-UID isolated new fixture roots only; synthetic bad paths/metadata/owner/large size explicitly labelled, no existing user dataset or migration, no IBM physical-member creation-order equivalence/full/ARM64/root0/foreignUID/PG/ISO/Oracle/LLVM/container/install/host/security/credentials/access qualification.', 'checks': [], 'commands': [], 'binaries_sha256': {n: sha(b / n) for n in ['l400-bootstrap', 'l400-runtime', 'l400cmd', 'c400c', 'clc', 'libl400.a']}}
    rt = None

    def check(label, ok):
        report['checks'].append({'label': label, 'status': 'PASS' if ok else 'FAIL'})
        print(('PASS ' if ok else 'FAIL ') + label, flush=True)
        if not ok:
            raise AssertionError(label)

    def run(argv, env):
        result = subprocess.run(list(map(str, argv)), env=env, capture_output=True, text=True, timeout=25)
        report['commands'].append({'argv': list(map(str, argv)), 'exit': result.returncode, 'stdout': result.stdout, 'stderr': result.stderr})
        return result

    try:
        with PrivateRuntime(b) as rt:
            call = rt.call
            for name in ['SRC', 'DST', 'EMPTY', 'BAD', 'BIG']:
                call('CRTSRCPF', f'FILE(QGPL/{name})')
            src, dst = rt.root / 'QGPL/SRC', rt.root / 'QGPL/DST'

            def read(file, name):
                return call('L400SRC', 'OP(READ)', f'FILE(QGPL/{file})', f'MBR({name})')

            def source(file, name, content, kind='C', text='source fixture'):
                call('ADDPFM', f'FILE(QGPL/{file})', f'MBR({name})', f'SRCTYPE({kind})', "TEXT('" + text + "')")
                revision = read(file, name)['tables'][0]['rows'][0][1]
                quoted = "'" + content.replace("'", "''") + "'"
                call('L400SRC', 'OP(WRITE)', f'FILE(QGPL/{file})', f'MBR({name})', f'CONTENT({quoted})', f'REVISION({revision})')

            def copy(target=None, *extra, first='*FIRST', file='SRC', success=True):
                return call('CPYSRCF', f'FROMFILE(QGPL/{file})', f'FROMMBR({first})', 'TOFILE(QGPL/DST)', *([f'TOMBR({target})'] if target else []), *extra, success=success)

            for name, value in [('Z', 'last created first\n'), ('FIRST', 'literal named FIRST\n'), ('A1', 'second by lexical name\n'), ('A.C', 'selected α\n')]:
                source('SRC', name, value)
            chosen = src / 'A.C'
            selected_bytes, selected_attrs = chosen.read_bytes(), attrs(chosen)
            revision = read('SRC', 'A.C')['tables'][0]['rows'][0][1]
            listing = call('WRKMBRPDM', 'FILE(QGPL/SRC)')['tables'][0]['rows']
            params = rt.metadata('CPYSRCF')
            check('current schema retains freeform FROMMBR', os.getxattr(rt.root / 'QSYS/CPYSRCF', 'user.l400.cmd.schema') == command_schema() and next(p for p in params if p['PARAMETER'] == 'FROMMBR')['TYPE'] == 'NAME')
            result = call('CPYSRCF', *rt.prompted('CPYSRCF', FROMFILE='QGPL/SRC', FROMMBR='*FIRST', TOFILE='QGPL/DST', TOREVISION='*NEW'))
            check('FIRST chooses lexical catalog name instead of creation order and reports choice', listing[0][0] == 'A.C' and (dst / 'A.C').read_bytes() == selected_bytes and 'First member selected: A.C.' in result['message'])
            check('default FROMMBR target preserves exact source type text and record metadata', all(os.getxattr(dst / 'A.C', n) == selected_attrs[n] for n in ['user.l400.srctype', 'user.l400.text', 'user.l400.source.records']))
            check('selected source content and attributes remain unchanged', chosen.read_bytes() == selected_bytes and attrs(chosen) == selected_attrs)
            copy('LOWER', first='*first')
            check('selector token is case insensitive with explicit target', (dst / 'LOWER').read_bytes() == selected_bytes)
            named = copy('LITERAL', first='FIRST')
            check('literal FIRST remains exact and keeps legacy named-copy response', (dst / 'LITERAL').read_text() == 'literal named FIRST\n' and named['message'] == 'Member copied')
            copy('EXACT', first='A1')
            check('explicit member selector remains exact', (dst / 'EXACT').read_text() == 'second by lexical name\n')
            copy('PINNED', f'REVISION({revision})', 'TOREVISION(*NEW)')
            saved = (dst / 'PINNED').read_bytes(), attrs(dst / 'PINNED')
            copy('PINNED', 'REVISION(stale-generation)', success=False)
            check('source revision guards resolved member generation before replacement', ((dst / 'PINNED').read_bytes(), attrs(dst / 'PINNED')) == saved)
            copy('PINNED', 'TOREVISION(*NEW)', success=False)
            check('NEW target precondition preserves existing fixture generation', ((dst / 'PINNED').read_bytes(), attrs(dst / 'PINNED')) == saved)
            copy('PINNED', 'TOREVISION(stale-target)', success=False)
            check('stale destination revision refuses replacement with no effects', ((dst / 'PINNED').read_bytes(), attrs(dst / 'PINNED')) == saved)
            current = read('DST', 'PINNED')['tables'][0]['rows'][0][1]
            copy('PINNED', f'TOREVISION({current})', f'REVISION({revision})')
            check('matching source and target revisions support explicit fixture replacement', (dst / 'PINNED').read_bytes() == selected_bytes)
            source('DST', 'APPEND', 'prefix')
            copy('APPEND', 'MBROPT(*ADD)')
            check('ADD uses existing separator and source record contract', (dst / 'APPEND').read_text() == 'prefix\nselected α\n' and read('DST', 'APPEND')['tables'][1]['rows'][0][1] == 'TRACKED')
            empty = copy('EMPTYFAIL', file='EMPTY', success=False)
            check('empty source refuses without creating a target', 'no members' in empty['message'] and not (dst / 'EMPTYFAIL').exists())
            call('CPYSRCF', 'FROMFILE(QGPL/SRC)', 'FROMMBR(*FIRST)', 'TOFILE(QGPL/SRC)', success=False)
            check('resolved self copy remains refused without source mutation', chosen.read_bytes() == selected_bytes and attrs(chosen) == selected_attrs)
            for selector in ['*ALL', '*LAST', 'A*', '../A', 'A/B']:
                copy('UNSUP', first=selector, success=False)
                check('unsupported selector stays rejected: ' + selector, not (dst / 'UNSUP').exists())
            call('CPYMBR', 'FILE(QGPL/SRC)', 'MBR(*FIRST)', 'TOFILE(QGPL/DST)', 'TOMBR(OTHER)', success=False)
            check('FIRST is not enabled for other member operations', not (dst / 'OTHER').exists())
            z = src / 'Z'
            old_z, old_z_attrs = z.read_bytes(), attrs(z)
            z.write_bytes(b'\xff')
            try:
                copy('SKIPZ')
                check('unselected payload is not opened or adopted', (dst / 'SKIPZ').read_bytes() == selected_bytes and z.read_bytes() == b'\xff' and attrs(z) == old_z_attrs)
            finally:
                z.write_bytes(old_z)
            bad = rt.root / 'QGPL/BAD'
            (bad / 'Z').write_text('later valid legacy member')
            first = bad / 'A'
            for kind in ['symlink', 'fifo', 'directory', 'hardlink', 'oversize', 'bad-records', 'invalid-utf8']:
                other = None
                if kind == 'symlink':
                    first.symlink_to(chosen)
                elif kind == 'fifo':
                    os.mkfifo(first)
                elif kind == 'directory':
                    first.mkdir()
                elif kind == 'hardlink':
                    other = bad / 'HARD'
                    other.write_text('same inode')
                    os.link(other, first)
                elif kind == 'oversize':
                    first.write_bytes(b'x' * 65537)
                elif kind == 'bad-records':
                    first.write_text('bad snapshot')
                    os.setxattr(first, 'user.l400.source.records', b'invalid-private-fixture')
                else:
                    first.write_bytes(b'\xff')
                try:
                    copy('BADFIRST', file='BAD', success=False)
                    check('selected synthetic ' + kind + ' is rejected without skipping to later member', not (dst / 'BADFIRST').exists() and (bad / 'Z').read_text() == 'later valid legacy member')
                finally:
                    first.rmdir() if kind == 'directory' else first.unlink()
                    if other is not None:
                        other.unlink()
            for label, name in [('lowercase', 'lower'), ('invalid-name', 'BAD NAME'), ('non-utf8', os.fsdecode(b'\xff'))]:
                path = bad / name
                path.write_text('private malformed name')
                try:
                    copy('BADNAME', file='BAD', success=False)
                    check('noncanonical synthetic ' + label + ' name is not silently skipped or aliased', not (dst / 'BADNAME').exists())
                finally:
                    path.unlink()
            big = rt.root / 'QGPL/BIG'
            for i in reversed(range(1000)):
                (big / f'M{i:09}').write_bytes(b'')
            copy('LIMITOK', file='BIG')
            check('exact1000 member catalog selects complete minimum with legacy unknown dates', (dst / 'LIMITOK').read_bytes() == b'' and read('DST', 'LIMITOK')['tables'][2]['rows'][0][2] is None)
            (big / 'Z').write_bytes(b'')
            copy('OVER', file='BIG', success=False)
            check('more than1000 members refuses without silent truncation or target creation', not (dst / 'OVER').exists())
            source_auth, dst_auth = attrs(src), attrs(dst)
            call('GRTOBJAUT', 'OBJ(QGPL/SRC)', 'OBJTYPE(*FILE)', 'USER(*PUBLIC)', 'AUT(*EXCLUDE)')
            os.setxattr(src, 'user.l400.owner', b'SYNTHETICOWNER')
            os.setxattr(src, 'user.l400.owner_uid', b'4294967294')
            try:
                copy('DENYSRC', success=False)
                check('synthetic source authority denial precedes selection and copy', not (dst / 'DENYSRC').exists())
            finally:
                restore(src, source_auth)
            call('GRTOBJAUT', 'OBJ(QGPL/DST)', 'OBJTYPE(*FILE)', 'USER(*PUBLIC)', 'AUT(*USE)')
            os.setxattr(dst, 'user.l400.owner', b'SYNTHETICOWNER')
            os.setxattr(dst, 'user.l400.owner_uid', b'4294967294')
            try:
                copy('DENYDST', success=False)
                check('synthetic target USE does not permit source copy requiring CHANGE', not (dst / 'DENYDST').exists())
            finally:
                restore(dst, dst_auth)
            cmd = rt.root / 'QSYS/CPYSRCF'
            cmd_attrs = attrs(cmd)
            os.setxattr(cmd, 'user.l400.cmd.schema', b'78')
            try:
                denied = copy('DENYCMD', success=False)
                check('FIRST requires current compiled command definition before selecting or copying', 'Command definition differs' in denied['message'] and not (dst / 'DENYCMD').exists() and os.getxattr(cmd, 'user.l400.cmd.schema') == b'78')
            finally:
                restore(cmd, cmd_attrs)
            call('GRTOBJAUT', 'OBJ(QSYS/CPYSRCF)', 'OBJTYPE(*CMD)', 'USER(*PUBLIC)', 'AUT(*EXCLUDE)')
            os.setxattr(cmd, 'user.l400.owner', b'SYNTHETICOWNER')
            os.setxattr(cmd, 'user.l400.owner_uid', b'4294967294')
            try:
                copy('CMDPERM', success=False)
                check('synthetic command USE revocation denies new selector without effect', not (dst / 'CMDPERM').exists())
            finally:
                restore(cmd, cmd_attrs)
            lib = rt.root / 'QGPL'
            lib_attrs = attrs(lib)
            call('GRTOBJAUT', 'OBJ(QSYS/QGPL)', 'OBJTYPE(*LIB)', 'USER(*PUBLIC)', 'AUT(*EXCLUDE)')
            os.setxattr(lib, 'user.l400.owner', b'SYNTHETICOWNER')
            os.setxattr(lib, 'user.l400.owner_uid', b'4294967294')
            try:
                copy('DENYLIB', success=False)
                check('synthetic source library authority is required independently of selected member', not (dst / 'DENYLIB').exists())
            finally:
                restore(lib, lib_attrs)
            cli_env = dict(rt.env, L400_RUNTIME_SOCKET=str(rt.endpoint))
            result = run([b / 'l400cmd', 'CPYSRCF', 'FROMFILE(QGPL/SRC)', 'FROMMBR(*FIRST)', 'TOFILE(QGPL/DST)', 'TOMBR(FROMCLI)', 'TOREVISION(*NEW)'], cli_env)
            check('actual l400cmd dispatch uses shared FIRST selector', result.returncode == 0 and 'First member selected: A.C.' in result.stdout and (dst / 'FROMCLI').read_bytes() == selected_bytes)
            alias = rt.directory / 'CPYSRCF'
            alias.symlink_to(b / 'l400cmd')
            result = run([alias, 'FROMFILE(QGPL/SRC)', 'FROMMBR(*FIRST)', 'TOFILE(QGPL/DST)', 'TOMBR(ALIAS)'], cli_env)
            check('private packaged-style command alias resolves same selector', result.returncode == 0 and (dst / 'ALIAS').read_bytes() == selected_bytes)
            rt.compile_member('COPYCL', "PGM\nCPYSRCF FROMFILE(QGPL/SRC) FROMMBR(*FIRST) TOFILE(QGPL/DST) TOMBR(FROMCL) TOREVISION(*NEW)\nENDPGM\n")
            call('CALL', 'PGM(QGPL/COPYCL)')
            check('actual compiled CL shares selector without a second command parser', (dst / 'FROMCL').read_bytes() == selected_bytes)
            c = r'''#include <stdio.h>
extern unsigned int l400_command_buffer(const unsigned char*,unsigned int);
int main(void){const unsigned char cmd[]="CPYSRCF FROMFILE(QGPL/SRC) FROMMBR(*FIRST) TOFILE(QGPL/DST) TOMBR(FROMC) TOREVISION(*NEW)";if(l400_command_buffer(cmd,sizeof(cmd)-1))return 1;puts("COPY-FIRST-C-OK");return 0;}
'''
            rt.compile_member('COPYC', c, 'C')
            result = call('CALL', 'PGM(QGPL/COPYC)')
            check('actual C buffer ABI shares selector without ABI additions', 'COPY-FIRST-C-OK' in result['message'] and (dst / 'FROMC').read_bytes() == selected_bytes)
            source('SRC', 'A', 'later addition changes lexical minimum\n')
            copy('CHANGED')
            check('selector resolves current name order per request rather than caching old first', (dst / 'CHANGED').read_text() == 'later addition changes lexical minimum\n')
            copy('OLDPIN', f'REVISION({revision})', success=False)
            check('old resolved source revision cannot silently pin a newly selected different generation', not (dst / 'OLDPIN').exists())
            saved = (dst / 'CHANGED').read_bytes(), attrs(dst / 'CHANGED')
            rt.stop()
            rt.start()
            copy('RESTART')
            check('service restart preserves prior copies and current deterministic selection', (dst / 'RESTART').read_bytes() == saved[0] and ((dst / 'CHANGED').read_bytes(), attrs(dst / 'CHANGED')) == saved)
            check('original selected member remains intact across all copy and refusal fixtures', chosen.read_bytes() == selected_bytes and attrs(chosen) == selected_attrs)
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
