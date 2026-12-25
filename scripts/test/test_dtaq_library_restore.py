#!/usr/bin/env python3
"""Cold DTAQ plus absent private library; actual CL/C, binary queues and restart."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
from command_schema import command_schema
from local_runtime_fixture import PrivateRuntime
from test_dtaq_component_backup import C_SOURCE, CL_SOURCE


def attrs(path):
    return {n: os.getxattr(path, n) for n in os.listxattr(path)}


def rows(response):
    t = response['tables'][0]
    return [dict(zip(t['columns'], r)) for r in t['rows']]


def variant(original, output, change):
    data = original.read_bytes()
    length = int.from_bytes(data[8:16], 'big')
    m = json.loads(data[16:16+length])
    change(m)
    body = json.dumps(m, separators=(',', ':')).encode()
    changed = data[:8] + len(body).to_bytes(8, 'big') + body + data[16+length:]
    output.write_bytes(changed)
    output.chmod(0o600)
    return hashlib.sha256(changed).hexdigest()


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('--bin-dir', type=Path, required=True)
    p.add_argument('--evidence', type=Path, required=True)
    a = p.parse_args()
    if a.evidence.exists():
        p.error('Preserve existing evidence')
    b = a.bin_dir.resolve()
    report = {'result': 'FAIL', 'scope': 'Original F05/F09 cold single-DTAQ library dependency recovery; private same-UID root, actual sled FIFO/keyed/drained allocator, CLI/C/CL and daemon restart. Explicit missing library only, no SAVLIB, uncaptured objects, user remap, cross-boot migration, real UID/kernel/ARM64/PG/Oracle/ISO/physical powerloss or installed acceptance.', 'checks': [], 'commands': [], 'binaries_sha256': {n: hashlib.sha256((b/n).read_bytes()).hexdigest() for n in ['l400-runtime', 'l400-bootstrap', 'l400-dtaq-backup', 'l400cmd', 'clc', 'c400c', 'libl400.a', 'examples/dtaq_cold_guard_probe']}}
    source = target = None

    def check(label, ok):
        report['checks'].append({'label': label, 'status': 'PASS' if ok else 'FAIL'})
        print(('PASS ' if ok else 'FAIL ') + label, flush=True)
        if not ok:
            raise AssertionError(label)

    def command(*argv, success=True, structured=True):
        done = subprocess.run(list(map(str, argv)), env=source.env, text=True, capture_output=True, timeout=30)
        report['commands'].append({'argv': list(map(str, argv)), 'exit': done.returncode, 'stdout': done.stdout, 'stderr': done.stderr})
        if (done.returncode == 0) != success:
            raise AssertionError(report['commands'][-1])
        return json.loads(done.stdout) if success and structured else done.stdout + done.stderr

    def op(*argv, **kw):
        return command(b/'l400-dtaq-backup', *argv, **kw)

    def fresh(label):
        path = source.directory / label
        path.mkdir(mode=0o700)
        return path

    try:
        with PrivateRuntime(b) as source, PrivateRuntime(b) as target:
            call = source.call
            call('CRTLIB', 'LIB(BACKLIB)')
            library = source.root/'BACKLIB'
            library.chmod(0o700)
            for n, extra in [('FIFO', []), ('KEYED', ['SEQ(*KEYED)', 'KEYLEN(1)']), ('EMPTY', [])]:
                call('CRTDTAQ', f'DTAQ(BACKLIB/{n})', 'MAXLEN(16)', 'MAXENTRIES(8)', 'MAXBYTES(128)', *extra)
            call('CRTDTAARA', 'DTAARA(BACKLIB/UNSAVED)', 'TYPE(*CHAR)', 'LEN(8)', 'VALUE(PRIVATE)')
            for data in ['00ff80', '410042', '']:
                call('SNDDTAQ', 'DTAQ(BACKLIB/FIFO)', f"DATAHEX('{data}')")
            for key, data in [('41', '00ff80'), ('41', 'aa'), ('42', 'bb')]:
                call('SNDDTAQ', 'DTAQ(BACKLIB/KEYED)', f'KEYHEX({key})', f'DATAHEX({data})')
            target.compile_member('LIBCL', CL_SOURCE.replace('QGPL/BACKKEY', 'BACKLIB/KEYED'))
            # Same explicit selected-header contract as the existing native backup gate.
            header = (Path(__file__).resolve().parents[2]/'libl400/include/l400_runtime.h').read_text()
            for n, text in [('L400API', header), ('LIBC', C_SOURCE.replace('QGPL/BACKFIFO', 'BACKLIB/FIFO'))]:
                target.call('ADDPFM', 'FILE(QGPL/CTXSRC)', f'MBR({n})', 'SRCTYPE(C)')
                rev = target.call('L400SRC', 'OP(READ)', 'FILE(QGPL/CTXSRC)', f'MBR({n})')['tables'][0]['rows'][0][1]
                text = "'" + text.replace("'", "''") + "'"
                target.call('L400SRC', 'OP(WRITE)', 'FILE(QGPL/CTXSRC)', f'MBR({n})', f'CONTENT({text})', f'REVISION({rev})')
            target.call('CRTPGM', 'PGM(QGPL/LIBC)', 'SRCFILE(QGPL/CTXSRC)', 'SRCMBR(LIBC)', 'INCSRCFILE(QGPL/CTXSRC)', 'INCSRCMBR(L400API)')
            check('command metadata and existing DTAQ/CL/C setup use current authenticated catalog', os.getxattr(target.root/'QSYS/CRTDTAQ', 'user.l400.cmd.schema') == command_schema())
            source.stop()
            marker = source.root/'.synthetic-dtaq-fixture'
            marker.write_bytes(b'linux400-test-only'); marker.chmod(0o600)
            seeded = command(b/'examples/dtaq_cold_guard_probe', source.root, 'BACKLIB/EMPTY', 'seed', structured=False)
            check('independent native synthetic allocator seeding succeeds', 'SEEDED=' in seeded)
            source.start()
            call('SNDDTAQ', 'DTAQ(BACKLIB/EMPTY)', 'DATAHEX(abcd)')
            high = int(rows(call('RCVDTAQ', 'DTAQ(BACKLIB/EMPTY)', 'RCVFMT(*HEX)'))[0]['SEQUENCE'])
            check('synthetic high allocator queue is drained before cold capture', high >= 9999 and int(rows(call('DSPDTAQ', 'DTAQ(BACKLIB/EMPTY)'))[0]['COUNT']) == 0)
            ids = {n: os.getxattr(library/n, 'user.l400.id') for n in ['FIFO', 'KEYED', 'EMPTY']}
            libattrs = attrs(library)
            source.stop()
            packages, summaries = {}, {}
            for n, count in [('FIFO', 3), ('KEYED', 3), ('EMPTY', 0)]:
                packages[n] = source.directory/(n+'.bin')
                summaries[n] = op('capture', '--root', source.root, '--queue', 'BACKLIB/'+n, '--output', packages[n])
                check(n+' captures physical component with private library dependency and original count', summaries[n]['entries'] == count and attrs(library) == libattrs)
                check(n+' strict standalone verify preserves summary without source changes', op('verify', '--input', packages[n], '--sha256', summaries[n]['sha256']) == summaries[n])
            package, digest = packages['FIFO'], summaries['FIFO']['sha256']
            helptext = op('restore', '--help', structured=False)
            check('CLI exposes opt-in restore-library only on restore', '--restore-library' in helptext and '--restore-library' not in op('capture', '--help', structured=False))
            op('restore', '--root', target.root, '--input', package, '--sha256', digest, '--restore-library', success=False)
            check('live target runtime lease refuses new library restore before effects', not (target.root/'BACKLIB').exists())
            target.stop()
            qsys = attrs(target.root/'QSYS')
            op('restore', '--root', target.root, '--input', package, '--sha256', digest, success=False)
            check('default restore still requires independently recovered library without implicit creation', not (target.root/'BACKLIB').exists())
            op('restore', '--root', target.root, '--input', package, '--sha256', '0'*64, '--restore-library', success=False)
            check('wrong SHA refuses before any library publication', not (target.root/'BACKLIB').exists())
            for n in ['KEYED', 'EMPTY']:
                root = fresh('isolated-'+n)
                check(n+' absent library and queue publish together by explicit flag', op('restore', '--root', root, '--input', packages[n], '--sha256', summaries[n]['sha256'], '--restore-library') == summaries[n] and set(x.name for x in (root/'BACKLIB').iterdir()) == {n} and attrs(root/'BACKLIB') == libattrs and os.getxattr(root/'BACKLIB'/n, 'user.l400.id') == ids[n])
            mutations = [
                ('nonprivate', lambda m: m['catalog'][0].update(mode=0o755)),
                ('foreignxattr', lambda m: m['catalog'][0]['attributes'].update({'user.unapproved': list(b'no')})),
                ('fallbackid', lambda m: m['catalog'][0]['attributes'].update({'user.l400.id': list(b'FS:1:2')})),
                ('ambiguousid', lambda m: m['catalog'][0]['attributes'].update({'user.l400.id': m['catalog'][1]['attributes']['user.l400.id']})),
                ('authmanifest', lambda m: m['catalog'][0]['attributes'].update({'user.l400.auth.manifest': list(b'corrupt')})),
            ]
            for label, change in mutations:
                bad = source.directory/(label+'.bin')
                badsha = variant(package, bad, change)
                root = fresh('reject-'+label)
                op('restore', '--root', root, '--input', bad, '--sha256', badsha, '--restore-library', success=False)
                check('self-consistent archive '+label+' refuses without visible library or lingering import', not (root/'BACKLIB').exists() and not list(root.glob('.dtaq-library-restore-*')))
            for name in ['QSYS', 'QTEMP']:
                def change(m):
                    m['queue'] = name+'/FIFO'; m['catalog'][0]['path'] = name; m['catalog'][1]['path'] = name+'/FIFO'
                bad = source.directory/(name+'.bin'); badsha = variant(package, bad, change);root = fresh('reject-'+name)
                op('restore', '--root', root, '--input', bad, '--sha256', badsha, '--restore-library', success=False)
                check(name+' shell cannot be reconstructed by this option', not (root/name).exists())
            for queue_alias in [False, True]:
                root = fresh('queue-alias' if queue_alias else 'library-alias')
                other = root/'OTHER'; other.mkdir(mode=0o700)
                for k, v in libattrs.items(): os.setxattr(other, k, v)
                if queue_alias:
                    os.setxattr(other, 'user.l400.id', b'0123456789abcdef0123456789abcdef')
                    alias = other/'DIFFERENT'; alias.write_bytes(b'UNIQUE')
                    os.setxattr(alias, 'user.l400.id', ids['FIFO'])
                op('restore', '--root', root, '--input', package, '--sha256', digest, '--restore-library', success=False)
                check(('queue' if queue_alias else 'library')+' identity found at another path refuses without adoption', not (root/'BACKLIB').exists() and other.exists() and (not queue_alias or alias.read_bytes() == b'UNIQUE'))
            pending = target.root/'.catalog-pending/synthetic'; pending.write_bytes(b'preserve-pending')
            op('restore', '--root', target.root, '--input', package, '--sha256', digest, '--restore-library', success=False)
            check('pending catalog recovery refuses without repair or publication', pending.read_bytes() == b'preserve-pending' and not (target.root/'BACKLIB').exists())
            pending.unlink()  # remove only this fixture's own injected pending marker
            for n in ['FIFO', 'KEYED', 'EMPTY']:
                check(n+' opt-in restore composes absent or exact existing library without overwrite', op('restore', '--root', target.root, '--input', packages[n], '--sha256', summaries[n]['sha256'], '--restore-library') == summaries[n] and attrs(target.root/'BACKLIB') == libattrs and os.getxattr(target.root/'BACKLIB'/n, 'user.l400.id') == ids[n])
            pending.write_bytes(b'preserve-existing-library')
            refusals = [op('restore', '--root', target.root, '--input', package, '--sha256', digest, *extra, success=False) for extra in [[], ['--restore-library']]]
            check('pending recovery blocks both restore forms with an existing library without repair', pending.read_bytes() == b'preserve-existing-library' and all('Catalog recovery is pending' in text for text in refusals))
            pending.unlink()
            source_pending = source.root/'.catalog-pending/synthetic'
            source_pending.write_bytes(b'preserve-source-pending')
            blocked_output = source.directory/'pending-capture.bin'
            op('capture', '--root', source.root, '--queue', 'BACKLIB/FIFO', '--output', blocked_output, success=False)
            check('pending source catalog blocks capture without output or source repair', not blocked_output.exists() and source_pending.read_bytes() == b'preserve-source-pending')
            source_pending.unlink()
            check('only captured queues restored; unrelated program/source/data area bytes not invented', {p.name for p in (target.root/'BACKLIB').iterdir()} == {'FIFO', 'KEYED', 'EMPTY'} and (source.root/'BACKLIB/UNSAVED').exists())
            check('independent QSYS metadata preserved', attrs(target.root/'QSYS') == qsys)
            before = {p.name: (p.stat().st_ino, attrs(p)) for p in (target.root/'BACKLIB').iterdir()}
            op('restore', '--root', target.root, '--input', package, '--sha256', digest, '--restore-library', success=False)
            check('retry against existing queue rejects without inode/attrs replacement', {p.name: (p.stat().st_ino, attrs(p)) for p in (target.root/'BACKLIB').iterdir()} == before)
            target.start()
            call = target.call
            for n, count in [('FIFO', 3), ('KEYED', 3), ('EMPTY', 0)]:
                view = rows(call('DSPDTAQ', f'DTAQ(BACKLIB/{n})', *(['KEYHEX(00)', 'KEYORDER(GE)'] if n == 'KEYED' else [])))[0]
                check(n+' authenticated runtime observes same ID count bounds after library recovery', view['ID'].encode() == ids[n] and int(view['COUNT']) == count and view['MAX_ENTRY_LENGTH'] == '16' and view['MAX_ENTRIES'] == '8' and view['MAX_BYTES'] == '128')
            check('actual native C ABI consumes original binary FIFO once', 'RESTORED_C_BINARY_OK' in call('CALL', 'PGM(QGPL/LIBC)')['message'])
            output = call('CALL', 'PGM(QGPL/LIBCL)')['message']
            check('actual native CL typed outputs consume original keyed binary once', '00ff80' in output and '41' in output)
            check('remaining FIFO binary and zero-length values keep order', [rows(call('RCVDTAQ', 'DTAQ(BACKLIB/FIFO)', 'RCVFMT(*HEX)'))[0]['DATA_HEX'] for _ in range(2)] == ['410042', ''])
            check('remaining duplicate keyed entry retains FIFO order', rows(call('RCVDTAQ', 'DTAQ(BACKLIB/KEYED)', 'KEYHEX(41)', 'RCVFMT(*HEX)'))[0]['DATA_HEX'] == 'aa')
            call('SNDDTAQ', 'DTAQ(BACKLIB/EMPTY)', 'DATAHEX(cafe)')
            next_id = int(rows(call('RCVDTAQ', 'DTAQ(BACKLIB/EMPTY)', 'RCVFMT(*HEX)'))[0]['SEQUENCE'])
            check('drained restored allocator advances beyond prebackup high watermark', next_id > high)
            call('SNDDTAQ', 'DTAQ(BACKLIB/FIFO)', 'DATAHEX(beef)')
            target.stop(); target.start()
            check('actual daemon restart retains new library and never replays consumed backup values', int(rows(call('DSPDTAQ', 'DTAQ(BACKLIB/FIFO)'))[0]['COUNT']) == 1 and rows(call('RCVDTAQ', 'DTAQ(BACKLIB/FIFO)', 'RCVFMT(*HEX)'))[0]['DATA_HEX'] == 'beef' and int(rows(call('DSPDTAQ', 'DTAQ(BACKLIB/EMPTY)'))[0]['COUNT']) == 0)
            check('other keyed value survives recovery consumption and restart', rows(call('RCVDTAQ', 'DTAQ(BACKLIB/KEYED)', 'KEYHEX(42)', 'RCVFMT(*HEX)'))[0]['DATA_HEX'] == 'bb')
            check('all original component archives unchanged after recovery and rejection tests', all(hashlib.sha256(packages[n].read_bytes()).hexdigest() == summaries[n]['sha256'] for n in summaries))
            report['allocator'] = {'before': high, 'after': next_id}
            report['result'] = 'PASS'
    except BaseException as error:
        report['error'] = repr(error)
        raise
    finally:
        if source is not None: report['source_operations'] = source.calls; report['source_log'] = source.runtime_log
        if target is not None: report['target_operations'] = target.calls; report['target_log'] = target.runtime_log
        a.evidence.parent.mkdir(parents=True, exist_ok=True)
        a.evidence.write_text(json.dumps(report, indent=2) + '\n')


if __name__ == '__main__':
    main()
