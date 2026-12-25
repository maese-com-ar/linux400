#!/usr/bin/env python3
"""Own-UID source record dates/sequences; no IBM format/full/ISO qualification."""
import argparse
from datetime import datetime, timezone
import hashlib
import json
import os
from pathlib import Path
import struct
import subprocess
import sys
from local_runtime_fixture import PrivateRuntime

ATTR = 'user.l400.source.records'
MAGIC = b'L4SRC1\0\0'


def sha(p):
    return hashlib.sha256(p.read_bytes()).hexdigest()


def attrs(p):
    return {n: os.getxattr(p, n) for n in os.listxattr(p)}


def restore(p, original):
    for n in set(os.listxattr(p)) - set(original):
        os.removexattr(p, n)
    for n, v in original.items():
        os.setxattr(p, n, v)


def encoded(content, dates):
    """Synthetic fixture encoder; never derives history from file times."""
    assert len(dates) == len(content.split('\n'))
    body = MAGIC + hashlib.sha256(content.encode()).digest() + struct.pack('<I', len(dates))
    start = 0
    for end in range(1, len(dates) + 1):
        if end == len(dates) or dates[end] != dates[start]:
            body += struct.pack('<II', end - start, dates[start] or 0)
            start = end
    return body


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--bin-dir', type=Path, required=True)
    parser.add_argument('--cobol-toolchain-root', type=Path, required=True)
    parser.add_argument('--evidence', type=Path, required=True)
    args = parser.parse_args()
    if args.evidence.exists():
        parser.error('Preserve existing evidence')
    b, cob = args.bin_dir.resolve(), args.cobol_toolchain_root.resolve()
    report = {'result': 'FAIL', 'scope': 'Real authenticated own-UID source record create/write/read/copy/append/legacy-copy migration/metadata+content revision/restart/auth/bounds; synthetic private historical dates/corruption/mtime explicitly labelled; cached C/CL/glibcCOBOL actual compilation/CALL, private libcob RPATH. Ordinal sequences; observed UTC dates, unknown legacy. No SEU date field editing/IBM binary format/generalF07/ISO/ARM64/root0/foreignUID/kernel/PG/Oracle/LLVM/container/install/host/security/access/credentials qualification.', 'checks': [], 'commands': [], 'binaries_sha256': {n: sha(b / n) for n in ['l400-bootstrap', 'l400-runtime', 'l400cmd', 'c400c', 'clc', 'cob400c', 'libl400.a']}}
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
            rt.stop()
            lib = cob / 'usr/lib/x86_64-linux-gnu'
            wrapper = rt.directory / 'cob-wrapper'
            cobenv = {'COBC': str(cob / 'usr/bin/cobc'), 'COB_CONFIG_DIR': str(cob / 'usr/share/gnucobol/config'), 'COB_COPY_DIR': str(cob / 'usr/share/gnucobol/copy'), 'COB_CFLAGS': f'-std=gnu17 -I{cob / "usr/include"}', 'COB_LIBS': f'-L{lib} -Wl,-rpath,{lib} -lcob', 'LD_LIBRARY_PATH': str(lib)}
            wrapper.write_text(f'#!{sys.executable}\nimport os,sys\nos.environ.update({cobenv!r})\nos.execv({str(b / "cob400c")!r},["cob400c",*sys.argv[1:]])\n')
            wrapper.chmod(0o700)
            config = json.loads(rt.config.read_text())
            config['cobol'] = str(wrapper)
            rt.config.write_text(json.dumps(config))
            rt.start()
            call = rt.call
            call('CRTSRCPF', 'FILE(QGPL/RSRC)')
            root = rt.root / 'QGPL/RSRC'

            def read(name):
                return call('L400SRC', 'OP(READ)', 'FILE(QGPL/RSRC)', f'MBR({name})')

            def data(response):
                table = response['tables'][0]
                doc = dict(zip(table['columns'], table['rows'][0]))
                table = response['tables'][1]
                info = dict(zip(table['columns'], table['rows'][0]))
                dates = []
                for start, end, date in response['tables'][2]['rows']:
                    assert int(start) == len(dates) + 1 and int(end) >= int(start)
                    dates.extend([date] * (int(end) - int(start) + 1))
                assert len(dates) == int(info['RECORD_COUNT']) == len(doc['CONTENT'].split('\n'))
                return doc, info, dates

            def create(name, content='', kind='C'):
                call('ADDPFM', 'FILE(QGPL/RSRC)', f'MBR({name})', f'SRCTYPE({kind})')
                return write(name, content) if content else read(name)

            def write(name, content, revision=None, success=True):
                revision = revision or data(read(name))[0]['REVISION']
                quoted = "'" + content.replace("'", "''") + "'"
                return call('L400SRC', 'OP(WRITE)', 'FILE(QGPL/RSRC)', f'MBR({name})', f'CONTENT({quoted})', f'REVISION({revision})', success=success)

            def seed(name, dates):
                content = data(read(name))[0]['CONTENT']
                os.setxattr(root / name, ATTR, encoded(content, dates))

            d, info, dates = data(create('NEW'))
            check('new empty member tracks one unknown logical row without changing plain UTF8', d['CONTENT'] == '' and dates == [None] and info['TRACKING'] == 'TRACKED' and info['SEQUENCE_POLICY'] == 'ORDINAL_1_BASED' and info['DATE_ZONE'] == 'UTC' and (root / 'NEW').read_bytes() == b'')
            before = datetime.now(timezone.utc).date().isoformat()
            d, _, dates = data(write('NEW', 'a\nb\nc\n'))
            after = datetime.now(timezone.utc).date().isoformat()
            today = dates[0]
            check('new content records observed UTC day and preserves unknown trailing row', today in {before, after} and dates == [today, today, today, None])
            seed('NEW', [20260101, 20260102, 20260103, None])
            d, _, dates = data(write('NEW', 'a\nB\nc\n'))
            check('synthetic history retained only for unchanged anchored records', dates == ['2026-01-01', today, '2026-01-03', None])
            metadata = os.getxattr(root / 'NEW', ATTR)
            write('NEW', d['CONTENT'])
            check('no-op save preserves exact canonical record metadata', os.getxattr(root / 'NEW', ATTR) == metadata)
            _, _, dates = data(write('NEW', 'c\na\nB\n'))
            check('unambiguous moved content preserves dates with ordinal resequencing', dates == ['2026-01-03', '2026-01-01', today, None])
            create('AMBIG', 'prefix\na\nb\na\nsuffix')
            seed('AMBIG', [None, 20260101, 20260102, 20260103, 20260104])
            _, _, dates = data(write('AMBIG', 'prefix\nb\na\nx\na\nz\nsuffix'))
            check('ambiguous repeated middle content stays unknown instead of guessed historical date', dates == [None, '2026-01-02', None, today, None, today, '2026-01-04'])
            os.utime(root / 'AMBIG', (946684800, 946684800))
            check('synthetic member mtime change never becomes record date', data(read('AMBIG'))[2] == dates)
            saved = os.getxattr(root / 'NEW', ATTR)
            call('CHGPFM', 'FILE(QGPL/RSRC)', 'MBR(NEW)', "TEXT('metadata only')", 'SRCTYPE(C)')
            check('description-only change preserves record dates and plain content', os.getxattr(root / 'NEW', ATTR) == saved and data(read('NEW'))[0]['CONTENT'] == 'c\na\nB\n')
            source_before = (root / 'NEW').read_bytes(), attrs(root / 'NEW')
            call('CPYMBR', 'FILE(QGPL/RSRC)', 'MBR(NEW)', 'TOMBR(COPY)')
            check('explicit member copy preserves captured source dates and leaves source intact', os.getxattr(root / 'COPY', ATTR) == saved and ((root / 'NEW').read_bytes(), attrs(root / 'NEW')) == source_before)
            create('RPLC', 'prior', 'CLP')
            call('CHGPFM', 'FILE(QGPL/RSRC)', 'MBR(RPLC)', "TEXT('destination description')")
            call('CPYSRCF', 'FROMFILE(QGPL/RSRC)', 'FROMMBR(NEW)', 'TOFILE(QGPL/RSRC)', 'TOMBR(RPLC)', 'MBROPT(*REPLACE)')
            copied_doc, _, copied_dates = data(read('RPLC'))
            check('REPLACE transfers source record dates while retaining destination description and type', copied_dates == data(read('NEW'))[2] and copied_doc['CONTENT'] == data(read('NEW'))[0]['CONTENT'] and copied_doc['SRCTYPE'] == 'CLP' and copied_doc['TEXT'] == 'destination description')
            create('APP', 'b\n')
            seed('APP', [20260102, None])
            for name, content, initial_dates in [('DEST1', 'a', [20260101]), ('DEST2', 'a\n', [20260101, None])]:
                create(name, content)
                seed(name, initial_dates)
                call('CPYSRCF', 'FROMFILE(QGPL/RSRC)', 'FROMMBR(APP)', 'TOFILE(QGPL/RSRC)', f'TOMBR({name})', 'MBROPT(*ADD)')
                d, _, dates = data(read(name))
                check('ADD preserves both origins and correct separator/trailing row for ' + name, d['CONTENT'] == 'a\nb\n' and dates == ['2026-01-01', '2026-01-02', None])
            create('EMPTY')
            saved = attrs(root / 'DEST2'), (root / 'DEST2').read_bytes()
            call('CPYSRCF', 'FROMFILE(QGPL/RSRC)', 'FROMMBR(EMPTY)', 'TOFILE(QGPL/RSRC)', 'TOMBR(DEST2)', 'MBROPT(*ADD)')
            check('adding empty member preserves content and exact record metadata', (root / 'DEST2').read_bytes() == saved[1] and os.getxattr(root / 'DEST2', ATTR) == saved[0][ATTR])
            legacy = root / 'LEGACY'
            legacy.write_text('old\n')
            os.setxattr(legacy, 'user.l400.srctype', b'C')
            before_attrs = attrs(legacy)
            d, info, dates = data(read('LEGACY'))
            check('genuine plain legacy member reports unknown dates without creating metadata', info['TRACKING'] == 'LEGACY_UNKNOWN' and dates == [None, None] and attrs(legacy) == before_attrs)
            write('LEGACY', 'old\nchanged\n')
            check('legacy save stays untracked without silent date adoption', ATTR not in os.listxattr(legacy) and data(read('LEGACY'))[2] == [None, None, None])
            legacy_before = attrs(legacy), legacy.read_bytes()
            call('CPYMBR', 'FILE(QGPL/RSRC)', 'MBR(LEGACY)', 'TOMBR(MIGRATED)')
            check('explicit legacy copy initializes tracked unknowns and preserves original', data(read('MIGRATED'))[1]['TRACKING'] == 'TRACKED' and data(read('MIGRATED'))[2] == [None, None, None] and (attrs(legacy), legacy.read_bytes()) == legacy_before)
            check('editing migrated member observes only changed content date', data(write('MIGRATED', 'old\nNEW\n'))[2] == [None, today, None])
            old_revision = data(read('NEW'))[0]['REVISION']
            seed('NEW', [20260106, 20260107, 20260108, None])
            saved = (root / 'NEW').read_bytes(), attrs(root / 'NEW')
            rejected = write('NEW', 'stale edit', old_revision, success=False)
            check('metadata-only generation change invalidates source revision before staging', 'changed' in rejected['message'] and ((root / 'NEW').read_bytes(), attrs(root / 'NEW')) == saved)
            csource = '#include <stdio.h>\nint main(void){puts("RECORD-C-OK");return 0;}\n'
            for kind, name, command, content, marker in [('C', 'CSRC', 'CRTPGM', csource, 'RECORD-C-OK'), ('CLP', 'CLSRC', 'CRTCLPGM', "PGM\nSNDPGMMSG MSG('RECORD-CL-OK')\nENDPGM\n", 'RECORD-CL-OK'), ('CBL', 'CBLSRC', 'CRTCBLPGM', "identification division.\nprogram-id. recordtest.\nprocedure division.\n display 'RECORD-CBL-OK'\n goback.\n", 'RECORD-CBL-OK')]:
                create(name, content, kind)
                call(command, f'PGM(QGPL/{name})', 'SRCFILE(QGPL/RSRC)', f'SRCMBR({name})')
                response = call('CALL', f'PGM(QGPL/{name})')
                check('actual tracked ' + kind + ' compiles plain payload and CALLs unchanged', marker in response['message'] and (root / name).read_text() == content and os.getxattr(root / name, ATTR).startswith(MAGIC))
            view_c = r'''#include <stdio.h>
#include <string.h>
extern unsigned int l400_command_buffer(const unsigned char*,unsigned int);
extern unsigned int l400_result_cstring(unsigned int,unsigned int,unsigned int,unsigned char*,unsigned int,unsigned int*);
int main(void){const unsigned char cmd[]="L400SRC OP(READ) FILE(QGPL/RSRC) MBR(CSRC)";unsigned char v[64];unsigned int n=0;if(l400_command_buffer(cmd,sizeof(cmd)-1))return 1;if(l400_result_cstring(1,0,1,v,sizeof(v),&n)||strcmp((char*)v,"TRACKED"))return 2;puts("RECORD-STRUCTURED-OK");return 0;}
'''
            create('VIEWC', view_c, 'C')
            call('CRTPGM', 'PGM(QGPL/VIEWC)', 'SRCFILE(QGPL/RSRC)', 'SRCMBR(VIEWC)')
            check('existing C result ABI reads additive record summary without ABI change', 'RECORD-STRUCTURED-OK' in call('CALL', 'PGM(QGPL/VIEWC)')['message'])
            result = run([b / 'l400cmd', 'L400SRC', 'OP(READ)', 'FILE(QGPL/RSRC)', 'MBR(CSRC)'], dict(rt.env, L400_RUNTIME_SOCKET=str(rt.endpoint)))
            check('l400cmd renders source record sequence spans dates and unknown legacy marker contract', result.returncode == 0 and all(v in result.stdout for v in ['FROM_SEQUENCE', 'TO_SEQUENCE', 'CHANGE_DATE', 'TRACKED', today]))
            bad = root / 'CSRC'
            good_attrs, good_bytes = attrs(bad), bad.read_bytes()
            pgm = rt.root / 'QGPL/CSRC'
            pgm_attrs, pgm_bytes = attrs(pgm), pgm.read_bytes()
            revision = data(read('CSRC'))[0]['REVISION']
            raw = good_attrs[ATTR]
            invalid_dates = bytearray(raw)
            invalid_dates[48:52] = struct.pack('<I', 20260230)
            bad_count = bytearray(raw)
            bad_count[40:44] = struct.pack('<I', 0)
            for label, body in [('version', b'X' + raw[1:]), ('hash', raw[:8] + b'X' * 32 + raw[40:]), ('truncated', raw[:-1]), ('invalid-date', bytes(invalid_dates)), ('count', bytes(bad_count)), ('oversize', b'X' * 16385)]:
                os.setxattr(bad, ATTR, body)
                try:
                    denied = call('L400SRC', 'OP(READ)', 'FILE(QGPL/RSRC)', 'MBR(CSRC)', success=False)
                    check('synthetic ' + label + ' record metadata denied with no repair', not denied.get('tables') and os.getxattr(bad, ATTR) == body and bad.read_bytes() == good_bytes)
                    write('CSRC', 'attempted repair', revision, success=False)
                    check('synthetic ' + label + ' record metadata refuses WRITE without implicit repair or staging', bad.read_bytes() == good_bytes and os.getxattr(bad, ATTR) == body)
                    call('CRTPGM', 'PGM(QGPL/CSRC)', 'SRCFILE(QGPL/RSRC)', 'SRCMBR(CSRC)', 'REPLACE(*YES)', success=False)
                    check('corrupt ' + label + ' source never replaces previously useful PGM', pgm.read_bytes() == pgm_bytes and attrs(pgm) == pgm_attrs)
                finally:
                    restore(bad, good_attrs)
            bad.write_bytes(good_bytes + b' ')
            try:
                denied = call('L400SRC', 'OP(READ)', 'FILE(QGPL/RSRC)', 'MBR(CSRC)', success=False)
                check('external synthetic plain content edit fails bound record hash instead of guessing dates', 'hash differs' in denied['message'] and os.getxattr(bad, ATTR) == raw)
            finally:
                bad.write_bytes(good_bytes)
            content = '\n'.join(f'R{i:04}' for i in range(2042))
            create('BUDGET', content)
            seed('BUDGET', [20260101 + i % 2 for i in range(2042)])
            budget = root / 'BUDGET'
            saved = budget.read_bytes(), attrs(budget), budget.stat().st_ino
            stages = list((rt.root / '.catalog-stage').iterdir())
            denied = write('BUDGET', content + '\nEXTRA', success=False)
            check('date run budget refuses before staging and preserves full prior generation', '16384' in denied['message'] and (budget.read_bytes(), attrs(budget), budget.stat().st_ino) == saved and list((rt.root / '.catalog-stage').iterdir()) == stages)
            create('BIG')
            d, _, dates = data(write('BIG', '\n' * 65536))
            check('65536byte member with65537 logical rows retains bounded complete date spans', len(d['CONTENT']) == 65536 and len(dates) == 65537 and len(os.getxattr(root / 'BIG', ATTR)) < 60 + 8)
            saved = (root / 'BIG').read_bytes(), attrs(root / 'BIG')
            write('BIG', '\n' * 65537, success=False)
            check('oversize source refuses without metadata or content mutation', ((root / 'BIG').read_bytes(), attrs(root / 'BIG')) == saved)
            saved_auth = attrs(root)
            call('GRTOBJAUT', 'OBJ(QGPL/RSRC)', 'OBJTYPE(*FILE)', 'USER(*PUBLIC)', 'AUT(*EXCLUDE)')
            os.setxattr(root, 'user.l400.owner', b'SYNTHETICOWNER')
            os.setxattr(root, 'user.l400.owner_uid', b'4294967294')
            try:
                denied = call('L400SRC', 'OP(READ)', 'FILE(QGPL/RSRC)', 'MBR(CSRC)', success=False)
                check('synthetic private source authority revocation denies record disclosure', not denied.get('tables'))
            finally:
                restore(root, saved_auth)
            before = data(read('NEW'))
            before_attrs = attrs(root / 'NEW')
            rt.stop()
            rt.start()
            check('service restart retains content revision and dates without migration or replay', data(read('NEW')) == before and attrs(root / 'NEW') == before_attrs)
            check('prior tracked native PGM remains callable after restart', 'RECORD-C-OK' in call('CALL', 'PGM(QGPL/CSRC)')['message'])
            call('RMVM', 'FILE(QGPL/RSRC)', 'MBR(COPY)')
            check('member removal retires its record metadata without touching retained source', not (root / 'COPY').exists() and attrs(root / 'NEW') == before_attrs)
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
