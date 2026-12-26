#!/usr/bin/env python3
"""Existing typed data-area copy/integrity in fresh private own-UID fixtures."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import struct
from command_schema import command_schema
from local_runtime_fixture import PrivateRuntime
from test_runtime_database import Session

ATTR = 'user.l400.data_area'


def sha(p):
    return hashlib.sha256(p.read_bytes()).hexdigest()


def attrs(p):
    return {n: os.getxattr(p, n) for n in os.listxattr(p)}


def restore(p, values):
    for n in set(os.listxattr(p)) - set(values):
        os.removexattr(p, n)
    for n, v in values.items():
        os.setxattr(p, n, v)


def snapshot(p):
    return p.read_bytes(), attrs(p)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--bin-dir', type=Path, required=True)
    parser.add_argument('--evidence', type=Path, required=True)
    args = parser.parse_args()
    if args.evidence.exists():
        parser.error('Preserve existing evidence')
    b = args.bin_dir.resolve()
    report = {'result': 'FAIL', 'scope': 'Original R02/R06/F05 typed data-area lifecycle: CPYOBJ exact independent private CHAR/LGL/DEC and CHKOBJINT logical metadata/authority/payload verification. New own-UID private synthetic roots only; corruption/owner/grants/unsafe paths labelled fixture mutations. No real user data/migration/adoption, host/security/NSS/credentials/container/install/remote changes or ARM64/full/foreignUID/PG/ISO/Oracle/LLVM qualification.', 'checks': [], 'binaries_sha256': {n: sha(b / n) for n in ['l400-runtime', 'l400-bootstrap', 'l400cmd', 'clc', 'c400c', 'libl400.a']}}
    rt = None

    def check(label, ok):
        report['checks'].append({'label': label, 'status': 'PASS' if ok else 'FAIL'})
        print(('PASS ' if ok else 'FAIL ') + label, flush=True)
        if not ok:
            raise AssertionError(label)

    try:
        with PrivateRuntime(b) as rt:
            call = rt.call
            root = rt.root / 'QGPL'

            def value(name):
                return call('RTVDTAARA', f'DTAARA({name if "/" in name else "QGPL/" + name})')

            def copy(name, target, *extra, success=True):
                return call('CPYOBJ', f'OBJ(QGPL/{name})', 'OBJTYPE(*DTAARA)', f'TOOBJ(QGPL/{target})', *extra, success=success)

            def integrity(name, *extra, success=True):
                return call('CHKOBJINT', f'OBJ(QGPL/{name})', 'OBJTYPE(*DTAARA)', *extra, success=success)

            fixtures = [('CHAR', '*CHAR', '8', 'SECRET'), ('MAXCHAR', '*CHAR', '2000', 'A' * 2000), ('FLAG', '*LGL', '1', '1'), ('AMOUNT', '*DEC', '18 2', '-9007199254740992.03'), ('MAXDEC', '*DEC', '63 31', '-' + '9' * 32 + '.' + '8' * 31)]
            expected_after_restart = {}
            for name, kind, length, source_value in fixtures:
                call('CRTDTAARA', f'DTAARA(QGPL/{name})', f'TYPE({kind})', f'LEN({length})', f"VALUE('{source_value}')", "TEXT('typed copy α')")
                call('GRTOBJAUT', f'OBJ(QGPL/{name})', 'OBJTYPE(*DTAARA)', 'USER(*PUBLIC)', 'AUT(*USE)')
                p = root / name
                before = snapshot(p)
                result = integrity(name)
                check(name + ' logical integrity uses existing result schema without exposing payload', result['tables'][0]['columns'] == ['CHECK', 'RESULT', 'DETAIL'] and len(result['tables'][0]['rows']) == 3 and all(row[1] == 'OK' for row in result['tables'][0]['rows']) and 'VALUE' not in result['message'] and (len(source_value) < 4 or source_value not in result['message']))
                copy(name, name + 'COPY', 'OBJID(' + os.getxattr(p, 'user.l400.id').decode() + ')')
                copied = root / (name + 'COPY')
                check(name + ' exact payload type descriptor and text copied', os.getxattr(copied, ATTR) == before[1][ATTR] and os.getxattr(copied, 'user.l400.text') == before[1]['user.l400.text'] and value(name + 'COPY')['tables'][0]['rows'][0] == value(name)['tables'][0]['rows'][0])
                check(name + ' new ID private grants current owner and nonexecutable empty carrier', os.getxattr(copied, 'user.l400.id') != before[1]['user.l400.id'] and os.getxattr(copied, 'user.l400.owner_uid') == str(os.getuid()).encode() and os.getxattr(copied, 'user.l400.auth') == b'*PUBLIC:*EXCLUDE' and copied.stat().st_mode & 0o7777 == 0o600 and copied.stat().st_size == 0)
                check(name + ' source bytes and metadata remain unchanged by copy and integrity', snapshot(p) == before)
                changed = 'X' if kind == '*CHAR' else '0'
                call('CHGDTAARA', f'DTAARA(QGPL/{name}COPY)', f'VALUE({changed})')
                check(name + ' copied value changes independently of original', os.getxattr(copied, ATTR) != before[1][ATTR] and snapshot(p) == before)
                saved = snapshot(copied)
                copy(name, name + 'COPY', success=False)
                copy(name, name + 'NODATA', 'DATA(*NO)', success=False)
                check(name + ' destination collision and nonDB DATA NO refuse without effects', snapshot(copied) == saved and not (root / (name + 'NODATA')).exists() and snapshot(p) == before)
                expected_after_restart[name + 'COPY'] = saved

            check('command metadata matches the source schema', all(os.getxattr(rt.root / 'QSYS' / n, 'user.l400.cmd.schema') == command_schema() for n in ['CPYOBJ', 'CHKOBJINT']))
            call('CPYOBJ', 'OBJ(QGPL/AMOUNT)', 'OBJTYPE(*ALL)', 'TOOBJ(QGPL/ANYCOPY)')
            any_check = call('CHKOBJINT', 'OBJ(QGPL/ANYCOPY)')
            check('generic existing object selection routes typed data-area copy and integrity', bool(any_check['tables']) and os.getxattr(root / 'ANYCOPY', ATTR) == os.getxattr(root / 'AMOUNT', ATTR))
            before = snapshot(root / 'CHAR')
            copy('CHAR', 'STALE', 'OBJID(stale-selection)', success=False)
            integrity('CHAR', 'OBJID(stale-selection)', success=False)
            integrity('CHAR', 'REPAIR(*YES)', success=False)
            check('reviewed ID and no-repair preconditions preserve source and target namespace', snapshot(root / 'CHAR') == before and not (root / 'STALE').exists())

            call('CRTDTAARA', 'DTAARA(QGPL/BAD)', 'TYPE(*CHAR)', 'LEN(4)', 'VALUE(TEST)')
            bad = root / 'BAD'
            saved_attrs = attrs(bad)

            def corrupt_denied(label):
                before = snapshot(bad)
                copied = copy('BAD', 'BADRESULT', success=False)
                checked = integrity('BAD', success=False)
                check(label, copied['code'] != 'CPF0000' and checked['code'] != 'CPF0000' and checked.get('tables', []) == [] and snapshot(bad) == before and not (root / 'BADRESULT').exists())

            invalid_payloads = [b'', b'L4A9', b'L4A1\0\0', b'L4A1\0\4BAD', b'L4A1\0\1\x01', b'L4A1\0\2\xc3\xa9', b'L4A2L\0\1' + b'2', b'L4A2L\0\2' + b'01', b'L4A3D\0\0\0\1' + b'0', b'L4A3D\x04\x05\0\1' + b'0', b'L4A3D\x04\x02\0\5-0.00', b'L4A3D\x04\x02\0\5+1.00', b'L4A3D\x04\x02' + struct.pack('>H', 6) + b'001.00', b'x' * 2007]
            for i, raw in enumerate(invalid_payloads):
                os.setxattr(bad, ATTR, raw)
                try:
                    corrupt_denied('synthetic noncanonical payload refuses without adoption/repair ' + str(i))
                finally:
                    restore(bad, saved_attrs)
            for key, raw in [('user.l400.objattr', b'SRC'), ('user.l400.id', b'bad/id'), ('user.l400.owner', b''), ('user.l400.owner_uid', b'4294967296'), ('user.l400.size', b'1'), ('user.l400.created', b'0'), ('user.l400.changed', b'0'), ('user.l400.data.version', b'99'), ('user.l400.text', b'x' * 257), ('user.l400.auth.manifest', b'corrupt'), ('user.l400.auth.version', b'99'), ('user.l400.auth', b'*PUBLIC:*ALL')]:
                os.setxattr(bad, key, raw)
                try:
                    corrupt_denied('synthetic catalog corruption refuses without repair: ' + key)
                finally:
                    restore(bad, saved_attrs)
            os.removexattr(bad, ATTR)
            try:
                corrupt_denied('missing data-area payload is not treated as empty or adopted')
            finally:
                restore(bad, saved_attrs)
            bad.write_bytes(b'not an empty carrier')
            try:
                corrupt_denied('unexpected carrier bytes cannot become a data-area copy')
            finally:
                bad.write_bytes(b'')
            held = rt.directory / 'saved-bad'
            for kind in ['symlink', 'hardlink', 'fifo', 'directory']:
                bad.rename(held)
                try:
                    if kind == 'symlink':
                        bad.symlink_to(held)
                    elif kind == 'hardlink':
                        os.link(held, bad)
                    elif kind == 'fifo':
                        os.mkfifo(bad)
                    else:
                        bad.mkdir()
                        restore(bad, saved_attrs)
                    cp = copy('BAD', 'UNSAFE', success=False)
                    ck = integrity('BAD', success=False)
                    check('synthetic ' + kind + ' cannot be copied or certified', cp['code'] != 'CPF0000' and ck['code'] != 'CPF0000' and not (root / 'UNSAFE').exists() and held.read_bytes() == b'' and attrs(held) == saved_attrs)
                finally:
                    if kind == 'directory':
                        bad.rmdir()
                    else:
                        bad.unlink()
                    held.rename(bad)

            char = root / 'CHAR'
            char_saved = attrs(char)
            os.setxattr(char, 'user.l400.owner', b'SYNTHETICOWNER')
            os.setxattr(char, 'user.l400.owner_uid', b'4294967294')
            try:
                copy('CHAR', 'USEONLY')
                integrity('CHAR')
                call('CHGDTAARA', 'DTAARA(QGPL/CHAR)', 'VALUE(no)', success=False)
                check('synthetic nonowner public USE permits read-only check/copy without source CHANGE', os.getxattr(root / 'USEONLY', ATTR) == char_saved[ATTR] and os.getxattr(char, ATTR) == char_saved[ATTR])
            finally:
                restore(char, char_saved)
            call('GRTOBJAUT', 'OBJ(QGPL/CHAR)', 'OBJTYPE(*DTAARA)', 'USER(*PUBLIC)', 'AUT(*EXCLUDE)')
            os.setxattr(char, 'user.l400.owner', b'SYNTHETICOWNER')
            os.setxattr(char, 'user.l400.owner_uid', b'4294967294')
            try:
                copy('CHAR', 'NOAUTH', success=False)
                integrity('CHAR', success=False)
                check('synthetic revoked source USE denies both operations', not (root / 'NOAUTH').exists() and os.getxattr(char, ATTR) == char_saved[ATTR])
            finally:
                restore(char, char_saved)
            lib_saved = attrs(root)
            call('GRTOBJAUT', 'OBJ(QSYS/QGPL)', 'OBJTYPE(*LIB)', 'USER(*PUBLIC)', 'AUT(*USE)')
            os.setxattr(root, 'user.l400.owner', b'SYNTHETICOWNER')
            os.setxattr(root, 'user.l400.owner_uid', b'4294967294')
            try:
                copy('CHAR', 'NOCHANGE', success=False)
                integrity('CHAR')
                check('library USE allows integrity and does not grant copy destination CHANGE', not (root / 'NOCHANGE').exists())
            finally:
                restore(root, lib_saved)

            call('CPYOBJ', 'OBJ(QGPL/FLAG)', 'OBJTYPE(*DTAARA)', 'TOOBJ(QTEMP/TEMPAREA)')
            check('copy resolves authenticated job QTEMP with typed value intact', value('QTEMP/TEMPAREA')['message'] == '1')
            second = Session(rt.endpoint)
            try:
                result = second.call('RTVDTAARA', 'DTAARA(QTEMP/TEMPAREA)', succeeds=False, structured=True)
                check('another own-UID session cannot see copied job-private area', result['code'] != 'CPF0000')
            finally:
                second.close()
            call('CRTLIB', 'LIB(ALT)')
            call('CPYOBJ', 'OBJ(AMOUNT)', 'LIB(QGPL)', 'OBJTYPE(*DTAARA)', 'TOOBJ(OTHER)', 'TOLIB(ALT)')
            check('existing separate library and target selectors retain exact DEC value', value('ALT/OTHER')['message'] == value('AMOUNT')['message'])

            rt.compile_member('AREACL', 'PGM\nCPYOBJ OBJ(QGPL/AMOUNT) OBJTYPE(*DTAARA) TOOBJ(QGPL/CLAREA)\nCHKOBJINT OBJ(QGPL/CLAREA) OBJTYPE(*DTAARA)\nENDPGM\n')
            call('CALL', 'PGM(QGPL/AREACL)')
            check('actual compiled CL copies and verifies exact decimal area through service', value('CLAREA')['message'] == '-9007199254740992.03')
            c = r'''#include <stdio.h>
#include <string.h>
extern unsigned int l400_command_buffer(const unsigned char*,unsigned int);
static unsigned int cmd(const char *s){return l400_command_buffer((const unsigned char*)s,strlen(s));}
int main(void){if(cmd("CPYOBJ OBJ(QGPL/FLAG) OBJTYPE(*DTAARA) TOOBJ(QGPL/CAREA)") || cmd("CHKOBJINT OBJ(QGPL/CAREA) OBJTYPE(*DTAARA)"))return 1;puts("AREA-COPY-C-OK");return 0;}
'''
            rt.compile_member('AREAC', c, 'C')
            result = call('CALL', 'PGM(QGPL/AREAC)')
            check('actual C command ABI copies and verifies logical area without ABI changes', 'AREA-COPY-C-OK' in result['message'] and value('CAREA')['message'] == '1')
            audits = [json.loads(p.read_text()) for p in (rt.root / '.catalog-audit').glob('*.json')]
            check('successful copy is audited as CPYOBJ under caller job without a program manifest', sum(x['command'] == 'CPYOBJ' for x in audits) >= len(fixtures) and 'user.l400.toolchain.manifest' not in os.listxattr(root / 'CAREA'))
            rt.stop()
            rt.start()
            for name, saved in expected_after_restart.items():
                integrity(name)
                check(name + ' restart preserves private copied value and identity exactly', snapshot(root / name) == saved)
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
