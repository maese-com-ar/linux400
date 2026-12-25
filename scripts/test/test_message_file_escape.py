#!/usr/bin/env python3
"""MSGF call-local escape through actual CL/C/broker and synthetic authority gates."""
import argparse
import hashlib
import json
import os
from pathlib import Path
from command_schema import command_schema
from local_runtime_fixture import PrivateRuntime

ATTR = 'user.l400.message_file'


def attrs(path):
    return {n: os.getxattr(path, n) for n in os.listxattr(path)}


def restore(path, saved):
    for n in set(os.listxattr(path)) - set(saved):
        os.removexattr(path, n)
    for n, v in saved.items():
        os.setxattr(path, n, v)


def durable(root):
    return {str(p.relative_to(root)): (p.read_bytes(), attrs(p))
            for p in sorted((root / '.messages').rglob('*')) if p.is_file()}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--bin-dir', type=Path, required=True)
    parser.add_argument('--evidence', type=Path, required=True)
    args = parser.parse_args()
    if args.evidence.exists():
        parser.error('Preserve existing evidence')
    b = args.bin_dir.resolve()
    report = {'result': 'FAIL', 'scope': 'Original F05 MSGF escape partial: same-UID private authenticated runtime, actual CL/C binaries, inherited CALL CPF and MONMSG, MSGF1..3 text and current CMD/MSGF/library gates. Own synthetic attrs only. No foreign UID, real security/enforcement, general queue destinations, application non-CPF escape, ISO, installed restart, PG, Oracle or full acceptance.', 'checks': [], 'operations': [], 'binaries_sha256': {n: hashlib.sha256((b / n).read_bytes()).hexdigest() for n in ['l400-runtime', 'l400cmd', 'l400-bootstrap', 'clc', 'c400c', 'libl400.a']}}
    rt = None

    def check(label, ok):
        report['checks'].append({'label': label, 'status': 'PASS' if ok else 'FAIL'})
        print(('PASS ' if ok else 'FAIL ') + label, flush=True)
        if not ok:
            raise AssertionError(label)

    try:
        with PrivateRuntime(b) as rt:
            call = rt.call
            lib = rt.root / 'QGPL'
            call('CRTMSGF', 'MSGF(QGPL/ESCDEFS)')
            for ident, kind, text, parms in [('CPF1234', '*DIAG', 'ESCAPE_TEXT {1}', 1), ('CPF2345', '*INFO', 'SECOND_TEXT', 0), ('CPF3456', '*INQ', 'INQ_AS_TEXT', 0)]:
                call('ADDMSGD', 'MSGF(QGPL/ESCDEFS)', f'MSGID({ident})', f'MSGTYPE({kind})', f"MSG('{text}')", f'PARMS({parms})', 'SEV(45)')
            msgf = lib / 'ESCDEFS'
            saved_payload = os.getxattr(msgf, ATTR)
            meta = {p['PARAMETER']: p for p in rt.metadata('SNDPGMMSG')}
            check('current schema F4 permits explicit escape with no invented queue or retry key', os.getxattr(rt.root / 'QSYS/SNDPGMMSG', 'user.l400.cmd.schema') == command_schema() and meta['KEY']['REQUIRED'] == 'false' and meta['TOMSGQ']['REQUIRED'] == 'false' and '*ESCAPE' in meta['MSGTYPE']['VALUES'])
            arguments = rt.prompted('SNDPGMMSG', MSGTYPE='*ESCAPE', MSGF='QGPL/ESCDEFS', MSGID='CPF1234', ARG1='hello')
            before = durable(rt.root)
            response = call('SNDPGMMSG', *arguments, success=False)
            check('prompted direct response is exact CPF expanded text without result queue table', response['code'] == 'CPF1234' and response['message'] == 'ESCAPE_TEXT hello' and response.get('tables', []) == [])
            check('escape leaves message counters receipts waits and catalog payload unchanged', durable(rt.root) == before and os.getxattr(msgf, ATTR) == saved_payload)
            response = call('SNDPGMMSG', *arguments, success=False)
            check('second explicit invocation returns error again without durable allocation or replay receipt', response['code'] == 'CPF1234' and durable(rt.root) == before)
            response = call('SNDPGMMSG', 'MSGTYPE(*ESCAPE)', 'MSGF(ESCDEFS)', 'MSGID(cpf1234)', "ARG1('ñ (x) ''quoted''')", success=False)
            check('current library lower CPF normalization UTF8 quoted text share expansion', response['code'] == 'CPF1234' and response['message'] == "ESCAPE_TEXT ñ (x) 'quoted'")
            for version, kind in [(1, '*INFO'), (2, '*DIAG'), (3, '*INQ')]:
                definition = {'id': 'CPF4567', 'kind': kind, 'text': 'LEGACY_TEXT' if version == 1 else 'LEGACY_TEXT {1}'}
                if version >= 2:
                    definition['parameters'] = 1
                if version == 3:
                    definition['severity'] = 99
                payload = json.dumps({'version': version, 'definitions': [definition]}).encode()
                os.setxattr(msgf, ATTR, payload)
                response = call('SNDPGMMSG', 'MSGTYPE(*ESCAPE)', 'MSGF(QGPL/ESCDEFS)', 'MSGID(CPF4567)', *([] if version == 1 else ['ARG1(world)']), success=False)
                check(f'MSGF{version} {kind} source is text only and byte exact unchanged', response['code'] == 'CPF4567' and response['message'] == ('LEGACY_TEXT' if version == 1 else 'LEGACY_TEXT world') and os.getxattr(msgf, ATTR) == payload and durable(rt.root) == before)
            os.setxattr(msgf, ATTR, saved_payload)
            base = ['MSGTYPE(*ESCAPE)', 'MSGF(QGPL/ESCDEFS)', 'MSGID(CPF1234)', 'ARG1(x)']
            for extra in ['TOMSGQ(QGPL/QSYSOPR)', 'KEY(retry)', 'MSG(INLINE_LEAK)', 'SEV(45)', 'KEYVAR(&OUT)', 'TOPGMQ(*PRV)', 'ARG3(gap)']:
                response = call('SNDPGMMSG', *base, extra, success=False)
                check('invalid escape field ' + extra + ' refuses before output/store effects', response['code'] == 'CPF0006' and 'ESCAPE_TEXT' not in response['message'] and durable(rt.root) == before)
            for ident in ['CPF0000', 'CPF12AB', 'APP1234', 'CPF12345']:
                response = call('SNDPGMMSG', 'MSGTYPE(*ESCAPE)', 'MSGF(QGPL/ESCDEFS)', f'MSGID({ident})', success=False)
                check('unsupported escape ID ' + ident + ' is CPF0006', response['code'] == 'CPF0006' and durable(rt.root) == before)
            for fields in [['MSGTYPE(*ESCAPE)', 'MSGID(CPF1234)'], ['MSGTYPE(*ESCAPE)', 'MSGF(QGPL/ESCDEFS)'], base[:-1], base + ['ARG2(extra)']]:
                response = call('SNDPGMMSG', *fields, success=False)
                check('missing shape or mismatched template arity refuses without text and effects ' + repr(fields), response['code'] in ['CPF0006', 'CPF0001'] and 'ESCAPE_TEXT' not in response['message'] and durable(rt.root) == before)
            response = call('SNDPGMMSG', 'MSGTYPE(*ESCAPE)', 'MSGF(QGPL/ESCDEFS)', 'MSGID(CPF9999)', success=False)
            check('missing definition refuses instead of fabricating requested CPF', response['code'] == 'CPF0001' and durable(rt.root) == before)
            rt.compile_member('ESCLEAF', "PGM\nDCL VAR(&A) TYPE(*CHAR) LEN(40) VALUE('native ñ')\nSNDPGMMSG MSGTYPE(*ESCAPE) MSGF(QGPL/ESCDEFS) MSGID(CPF1234) ARG1(&A)\nSNDPGMMSG MSG(LEAF_AFTER)\nENDPGM\n")
            rt.compile_member('ESCMID', 'PGM\nCALL PGM(QGPL/ESCLEAF)\nSNDPGMMSG MSG(MID_AFTER)\nENDPGM\n')
            response = call('CALL', 'PGM(QGPL/ESCMID)', success=False)
            check('uncaught MSGF CPF crosses two actual CALL levels and stops later code', response['code'] == 'CPF1234' and response['message'].count('ESCAPE_TEXT') == 1 and 'LEAF_AFTER' not in response['message'] and 'MID_AFTER' not in response['message'])
            rt.compile_member('ESCCATCH', 'PGM\nMONMSG MSGID(CPF0000) EXEC(SNDPGMMSG MSG(PROGRAM_WRONG))\nCALL PGM(QGPL/ESCMID)\nMONMSG MSGID(CPF1234) EXEC(SNDPGMMSG MSG(LOCAL_CAUGHT))\nSNDPGMMSG MSG(AFTER_CAUGHT)\nENDPGM\n')
            response = call('CALL', 'PGM(QGPL/ESCCATCH)')
            check('caller exact command monitor precedes generic program and continues once', response['message'].count('ESCAPE_TEXT') == 1 and response['message'].count('LOCAL_CAUGHT') == 1 and 'AFTER_CAUGHT' in response['message'] and 'PROGRAM_WRONG' not in response['message'])
            rt.compile_member('ESCFALL', 'PGM\nMONMSG MSGID(CPF1234) EXEC(SNDPGMMSG MSG(PROGRAM_CAUGHT))\nCALL PGM(QGPL/ESCLEAF)\nMONMSG MSGID(CPF9999) EXEC(SNDPGMMSG MSG(LOCAL_WRONG))\nSNDPGMMSG MSG(AFTER_FALLBACK)\nENDPGM\n')
            response = call('CALL', 'PGM(QGPL/ESCFALL)')
            check('unmatched command falls back to program monitor', 'PROGRAM_CAUGHT' in response['message'] and 'AFTER_FALLBACK' in response['message'] and 'LOCAL_WRONG' not in response['message'])
            rt.compile_member('ESCHFAIL', 'PGM\nCALL PGM(QGPL/ESCLEAF)\nMONMSG MSGID(CPF1234) EXEC(SNDPGMMSG MSGTYPE(*ESCAPE) MSGF(QGPL/ESCDEFS) MSGID(CPF2345))\nSNDPGMMSG MSG(HANDLER_AFTER)\nENDPGM\n')
            response = call('CALL', 'PGM(QGPL/ESCHFAIL)', success=False)
            check('failing monitor handler propagates new definition CPF without retry', response['code'] == 'CPF2345' and response['message'].count('ESCAPE_TEXT') == 1 and response['message'].count('SECOND_TEXT') == 1 and 'HANDLER_AFTER' not in response['message'])
            c = '#include <string.h>\n#include <stdbool.h>\nextern unsigned int l400_command_buffer(const unsigned char*,unsigned int);\nextern bool l400_status_matches_cpf(const char*);\nextern unsigned int l400_finish_program(void);\nint main(void){const char *s="SNDPGMMSG MSGTYPE(*ESCAPE) MSGF(QGPL/ESCDEFS) MSGID(CPF3456)"; if(!l400_command_buffer((const unsigned char*)s,strlen(s))||!l400_status_matches_cpf("CPF3456")) return 9;return l400_finish_program();}\n'
            rt.compile_member('ESCC', c, 'C')
            response = call('CALL', 'PGM(QGPL/ESCC)', success=False)
            check('actual silent C buffer ABI preserves INQ template CPF through private return without printing', response['code'] == 'CPF3456' and 'INQ_AS_TEXT' not in response['message'])
            c = c.replace('#include <string.h>', '#include <string.h>\n#include <stddef.h>\nextern unsigned int l400_command_keywords(const char*,size_t,const char*const*,const char*const*);').replace('l400_command_buffer((const unsigned char*)s,strlen(s))', 'l400_command_keywords("SNDPGMMSG",3,(const char*[]){"MSGTYPE","MSGF","MSGID"},(const char*[]){"*ESCAPE","QGPL/ESCDEFS","CPF3456"})')
            # Remove the buffer text declaration to keep generated C warning-clean.
            c = c.replace('const char *s="SNDPGMMSG MSGTYPE(*ESCAPE) MSGF(QGPL/ESCDEFS) MSGID(CPF3456)"; ', '')
            rt.compile_member('ESCCPRINT', c, 'C')
            response = call('CALL', 'PGM(QGPL/ESCCPRINT)', success=False)
            check('actual C keyword ABI prints resolved text exactly once and retains typed return', response['code'] == 'CPF3456' and response['message'].count('INQ_AS_TEXT') == 1)
            rt.compile_member('ESCINVALID', "PGM\nSNDPGMMSG MSGTYPE(*ESCAPE) MSGF(QGPL/ESCDEFS) MSGID(CPF1234) ARG1(x) MSG(INLINE_LEAK)\nMONMSG MSGID(CPF0006) EXEC(SNDPGMMSG MSG(INVALID_CAUGHT))\nENDPGM\n")
            response = call('CALL', 'PGM(QGPL/ESCINVALID)')
            check('compiled invalid mixed form caught as CPF0006 without inline or template output', 'INVALID_CAUGHT' in response['message'] and 'INLINE_LEAK' not in response['message'] and 'ESCAPE_TEXT' not in response['message'])
            check('actual compiled escape circuits leave persistent message subsystem unchanged', durable(rt.root) == before)
            cmd = rt.root / 'QSYS/SNDPGMMSG'
            saved = attrs(cmd)
            for key, value in [('cmd.schema', b'82'), ('cmd.text', b'tampered'), ('objtype', b'*PGM')]:
                os.setxattr(cmd, 'user.l400.' + key, value)
                try:
                    response = call('SNDPGMMSG', *base, success=False)
                    nested = call('CALL', 'PGM(QGPL/ESCLEAF)', success=False)
                    check('current command gate ' + key + ' applies to direct and precompiled CL', response['code'] == nested['code'] == 'CPF0001' and 'ESCAPE_TEXT' not in response['message'] + nested['message'] and durable(rt.root) == before)
                finally:
                    restore(cmd, saved)
            for path, spec, objtype in [(cmd, 'QSYS/SNDPGMMSG', '*CMD'), (msgf, 'QGPL/ESCDEFS', '*MSGF'), (lib, 'QSYS/QGPL', '*LIB')]:
                saved = attrs(path)
                call('GRTOBJAUT', f'OBJ({spec})', f'OBJTYPE({objtype})', 'USER(*PUBLIC)', 'AUT(*EXCLUDE)')
                os.setxattr(path, 'user.l400.owner', b'SYNTHETICOWNER')
                os.setxattr(path, 'user.l400.owner_uid', b'4294967294')
                try:
                    response = call('SNDPGMMSG', *base, success=False)
                    check('synthetic ' + objtype + ' USE revocation blocks text without durable effect', response['code'] == 'CPF0001' and 'ESCAPE_TEXT' not in response['message'] and durable(rt.root) == before)
                finally:
                    restore(path, saved)
            original = os.getxattr(msgf, ATTR)
            os.setxattr(msgf, ATTR, b'{"version":99,"definitions":[]}')
            try:
                response = call('SNDPGMMSG', *base, success=False)
                check('corrupt immutable catalog rejected without template output or adoption', response['code'] == 'CPF0001' and 'ESCAPE_TEXT' not in response['message'] and os.getxattr(msgf, ATTR).startswith(b'{"version":99') and durable(rt.root) == before)
            finally:
                os.setxattr(msgf, ATTR, original)
            rt.stop()
            rt.start()
            response = call('CALL', 'PGM(QGPL/ESCCATCH)')
            check('actual private daemon restart retains definitions and captured program behavior', 'LOCAL_CAUGHT' in response['message'] and response['message'].count('ESCAPE_TEXT') == 1 and os.getxattr(msgf, ATTR) == original and durable(rt.root) == before)
            # Queue contract remains explicit after fields become conditionally required in F4.
            for missing in ['KEY', 'TOMSGQ']:
                fields = ['MSGTYPE(*INFO)', 'MSG(queued)'] + ([] if missing == 'KEY' else ['KEY(missing-queue)']) + ([] if missing == 'TOMSGQ' else ['TOMSGQ(QSYS/QSYSOPR)'])
                response = call('SNDPGMMSG', *fields, success=False)
                check('queued submission still requires ' + missing + ' with no silent default', response['code'] == 'CPF0001' and durable(rt.root) == before)
            report['result'] = 'PASS'
    except BaseException as error:
        report['error'] = repr(error)
        raise
    finally:
        if rt is not None:
            report['runtime_log'] = rt.runtime_log
            report['operations'] = rt.calls
        args.evidence.parent.mkdir(parents=True, exist_ok=True)
        args.evidence.write_text(json.dumps(report, indent=2, ensure_ascii=False) + '\n')


if __name__ == '__main__':
    main()
