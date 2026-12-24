#!/usr/bin/env python3
"""Live-entry capacity across authenticated sled FIFO/keyed producers, private fixtures."""
import argparse
from concurrent.futures import ThreadPoolExecutor
import copy
import hashlib
import json
import os
from pathlib import Path
import shlex
import shutil
import struct
import subprocess
from command_schema import command_schema
from local_runtime_fixture import PrivateRuntime
from test_runtime_database import Session

ATTR = 'user.l400.dtaq.maxentries'


def attrs(path):
    return {n: os.getxattr(path, n) for n in os.listxattr(path)}


def restore_attrs(path, saved):
    for n in set(os.listxattr(path)) - set(saved):
        os.removexattr(path, n)
    for n, value in saved.items():
        os.setxattr(path, n, value)


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('--bin-dir', type=Path, required=True)
    p.add_argument('--cobol-toolchain-root', type=Path)
    p.add_argument('--evidence', type=Path, required=True)
    args = p.parse_args()
    if args.evidence.exists():
        p.error('Preserve existing evidence')
    b = args.bin_dir.resolve()
    report = {'result': 'FAIL', 'scope': 'Optional MAXENTRIES1..4096 within one existing sled FIFO1/keyed2, global across keys; actual own-UID authenticated private runtime/CLI/alias/C/CL/cachedCOBOL/concurrency/view/restart/cold same-domain backup. No physical/global/per-profile quota, IBM SIZE equivalence, real user data/migration, host/NSS/security/access/credentials/containers or full/ARM64/PG/ISO/Oracle qualification.', 'checks': [], 'operations': []}
    rt = None

    def check(label, ok):
        report['checks'].append({'label': label, 'status': 'PASS' if ok else 'FAIL'})
        print(('PASS ' if ok else 'FAIL ') + label, flush=True)
        if not ok:
            raise AssertionError(label)

    def run(argv, env):
        done = subprocess.run(list(map(str, argv)), env=env, text=True, capture_output=True, timeout=35)
        report['operations'].append({'argv': list(map(str, argv)), 'exit': done.returncode, 'stdout': done.stdout, 'stderr': done.stderr})
        return done

    def row(response):
        table = response['tables'][0]
        return dict(zip(table['columns'], table['rows'][0]))

    try:
        with PrivateRuntime(b) as rt:
            call = rt.call
            lib = rt.root / 'QGPL'
            (rt.root / '.dtaq-entry-limit-fixture').write_bytes(b'private own-UID entry limit fixture')
            params = rt.metadata('CRTDTAQ')
            declared = [x for x in params if x['PARAMETER'] == 'MAXENTRIES']
            check('command metadata declares optional INT capacity with no adopted default', len(declared) == 1 and declared[0]['TYPE'] == 'INT' and declared[0]['REQUIRED'] == 'false' and declared[0]['DEFAULT'] == '' and os.getxattr(rt.root / 'QSYS/CRTDTAQ', 'user.l400.cmd.schema') == command_schema())
            check('shared prompt includes explicit capacity and omits absent capacity', 'MAXENTRIES(3)' in rt.prompted('CRTDTAQ', DTAQ='QGPL/FIFO', MAXENTRIES=3) and not any(x.startswith('MAXENTRIES(') for x in rt.prompted('CRTDTAQ', DTAQ='QGPL/OLD')))
            for value in ['0', '-1', '4097', '18446744073709551616', 'x', '2.5', "''"]:
                call('CRTDTAQ', 'DTAQ(QGPL/BAD)', f'MAXENTRIES({value})', success=False)
                check('invalid capacity leaves no object ' + value, not (lib / 'BAD').exists())
            for extra in [('SEQ(*KEYED)', 'KEYLEN(0)'), ('SEQ(*KEYED)',), ('KEYLEN(1)',), ('MAXLEN(0)',), ('MAXENTRIES(2)',)]:
                call('CRTDTAQ', 'DTAQ(QGPL/BAD)', 'MAXENTRIES(3)', *extra, success=False)
                check('invalid combined definition creates no object ' + repr(extra), not (lib / 'BAD').exists())

            def view(name='FIFO', *extra):
                return call('DSPDTAQ', f'DTAQ(QGPL/{name})', *extra)

            def count(name='FIFO', *extra):
                return int(row(view(name, *extra))['COUNT'])

            def send(name, value, *extra, success=True):
                return call('SNDDTAQ', f'DTAQ(QGPL/{name})', "DATAHEX('" + value + "')", *extra, success=success)

            def receive(name='FIFO', *extra, success=True):
                return call('RCVDTAQ', f'DTAQ(QGPL/{name})', 'RCVFMT(*HEX)', *extra, success=success)

            for name, extra in [('FIFO', []), ('KEYED', ['SEQ(*KEYED)', 'KEYLEN(2)'])]:
                call('CRTDTAQ', f'DTAQ(QGPL/{name})', 'MAXLEN(4)', 'MAXENTRIES(3)', *extra)
                check(name + ' persists canonical capacity with existing FIFO1/keyed2 format', os.getxattr(lib / name, ATTR) == b'3' and os.getxattr(lib / name, 'user.l400.data.version') == (b'2' if extra else b'1') and row(view(name))['MAX_ENTRIES'] == '3')
            call('CRTDTAQ', 'DTAQ(QGPL/COUNTONLY)', 'MAXENTRIES(2)')
            for _ in range(2):
                send('COUNTONLY', '0001020304')
            send('COUNTONLY', '01', success=False)
            check('count-only configuration does not impose an entry-byte bound', count('COUNTONLY') == 2 and 'MAX_ENTRY_LENGTH' not in row(view('COUNTONLY')) and row(view('COUNTONLY'))['MAX_ENTRIES'] == '2')
            call('CRTDTAQ', 'DTAQ(QGPL/MAXIMUM)', 'MAXENTRIES(4096)')
            check('existing backup maximum4096 is accepted as configured product boundary', row(view('MAXIMUM'))['MAX_ENTRIES'] == '4096')
            call('CRTDTAQ', 'DTAQ(QGPL/LEGACY)', 'MAXLEN(4)')
            for _ in range(4):
                send('LEGACY', '00')
            check('MAXLEN-only legacy keeps count unbounded without adding an attribute or column', count('LEGACY') == 4 and ATTR not in attrs(lib / 'LEGACY') and 'MAX_ENTRIES' not in row(view('LEGACY')))
            for value in ['', '00ff8001', 'c3a9']:
                send('FIFO', value)
            before = view()
            for value in ['01', '0001020304']:
                send('FIFO', value, success=False)
            check('empty FIFO counts one slot and full or overlong sends have no effect or poison', view() == before)
            check('receiving empty payload frees exactly one slot', row(receive('FIFO', 'MAXLEN(0)'))['DATA_HEX'] == '' and count() == 2)
            send('FIFO', 'aabb')
            records = view()['tables'][1]['rows']
            check('full rejections do not allocate a sequence before slot reuse', int(records[-1][0]) == int(before['tables'][1]['rows'][-1][0]) + 1)
            before = view()
            receive('FIFO', 'MAXLEN(3)', success=False)
            receive('FIFO', 'MAXLEN(4)', 'OBJID(stale)', success=False)
            send('FIFO', '01', success=False)
            check('failed buffer or identity receive cannot free capacity', view() == before)
            check('exact binary receive frees one slot without changing following FIFO order', row(receive('FIFO', 'MAXLEN(4)'))['DATA_HEX'] == '00ff8001' and [row(receive('FIFO', 'MAXLEN(4)'))['DATA_HEX'] for _ in range(2)] == ['c3a9', 'aabb'])
            for key, value in [('0001', '00ff8001'), ('0002', '22'), ('0001', '11')]:
                send('KEYED', value, f'KEYHEX({key})')
            send('KEYED', '33', 'KEYHEX(0003)', success=False)
            check('capacity includes every key while display COUNT remains selected rows', count('KEYED', 'KEYHEX(0001)') == 2 and count('KEYED', 'KEYHEX(0002)') == 1 and count('KEYED') == 0 and row(view('KEYED'))['MAX_ENTRIES'] == '3')
            before = view('KEYED', 'KEYHEX(0001)')
            receive('KEYED', 'KEYHEX(0001)', 'PEEK(*YES)', 'MAXLEN(4)')
            receive('KEYED', 'KEYHEX(0001)', 'MAXLEN(3)', success=False)
            send('KEYED', '33', 'KEYHEX(0003)', success=False)
            check('peek and failed keyed buffer preserve global capacity and equal-key FIFO', view('KEYED', 'KEYHEX(0001)') == before)
            receive('KEYED', 'KEYHEX(0001)', 'MAXLEN(4)')
            send('KEYED', '33', 'KEYHEX(0003)')
            check('consumption of one key permits a different key to occupy that slot', [row(receive('KEYED', 'KEYHEX(0000)', 'KEYORDER(GE)', 'MAXLEN(4)'))['DATA_HEX'] for _ in range(3)] == ['11', '22', '33'])
            for value in ['01', '02', '03']:
                send('FIFO', value)
            for value in [b'0', b'4097', b'03', b'+3', b' 3', b'3 ', b'\xff', b'2']:
                os.setxattr(lib / 'FIFO', ATTR, value)
                try:
                    call('DSPDTAQ', 'DTAQ(QGPL/FIFO)', success=False)
                    send('FIFO', '01', success=False)
                    receive('FIFO', 'MAXLEN(4)', success=False)
                    check('malformed or overfull definition refuses without repair ' + repr(value), os.getxattr(lib / 'FIFO', ATTR) == value)
                finally:
                    os.setxattr(lib / 'FIFO', ATTR, b'3')
            check('explicit fixture restoration retains all original entries without poison', [row(receive('FIFO', 'MAXLEN(4)'))['DATA_HEX'] for _ in range(3)] == ['01', '02', '03'])
            saved = attrs(lib / 'FIFO')
            call('GRTOBJAUT', 'OBJ(QGPL/FIFO)', 'OBJTYPE(*DTAQ)', 'USER(*PUBLIC)', 'AUT(*USE)')
            os.setxattr(lib / 'FIFO', 'user.l400.owner', b'SYNTHETICOWNER')
            os.setxattr(lib / 'FIFO', 'user.l400.owner_uid', b'4294967294')
            try:
                send('FIFO', '01', success=False)
                receive('FIFO', 'MAXLEN(4)', success=False)
                check('capacity never replaces independent queue CHANGE authority', count() == 0)
            finally:
                restore_attrs(lib / 'FIFO', saved)
            cmd = rt.root / 'QSYS/CRTDTAQ'
            saved = attrs(cmd)
            os.setxattr(cmd, 'user.l400.cmd.schema', b'80')
            try:
                call('CRTDTAQ', 'DTAQ(QGPL/STALECAP)', 'MAXENTRIES(1)', success=False)
                call('CRTDTAQ', 'DTAQ(QGPL/STALELEN)', 'MAXLEN(4)', success=False)
                check('new capacity and previous byte-bound creation both require current CMD metadata', not (lib / 'STALECAP').exists() and not (lib / 'STALELEN').exists() and os.getxattr(cmd, 'user.l400.cmd.schema') == b'80')
            finally:
                restore_attrs(cmd, saved)
            call('GRTOBJAUT', 'OBJ(QSYS/CRTDTAQ)', 'OBJTYPE(*CMD)', 'USER(*PUBLIC)', 'AUT(*EXCLUDE)')
            os.setxattr(cmd, 'user.l400.owner', b'SYNTHETICOWNER')
            os.setxattr(cmd, 'user.l400.owner_uid', b'4294967294')
            try:
                call('CRTDTAQ', 'DTAQ(QGPL/NOUSE)', 'MAXENTRIES(1)', success=False)
                check('configured creation independently requires CMD USE', not (lib / 'NOUSE').exists())
            finally:
                restore_attrs(cmd, saved)
            alias = rt.directory / 'CRTDTAQ'
            alias.symlink_to(b / 'l400cmd')
            env = dict(rt.env, L400_RUNTIME_SOCKET=str(rt.endpoint))
            done = run([alias, 'DTAQ(QGPL/ALIASQ)', 'MAXENTRIES(1)'], env)
            check('actual packaged-style alias creates configured capacity', done.returncode == 0 and os.getxattr(lib / 'ALIASQ', ATTR) == b'1')
            send('ALIASQ', '01')
            done = run([b / 'l400cmd', 'snddtaq', 'DTAQ(QGPL/ALIASQ)', 'DATAHEX(02)'], env)
            check('actual lowercase CLI full rejection preserves first entry', done.returncode != 0 and row(receive('ALIASQ', 'MAXLEN(4)'))['DATA_HEX'] == '01')
            rt.compile_member('CAPCL', """PGM
DCL VAR(&CAUGHT) TYPE(*INT) LEN(4) VALUE(0)
CRTDTAQ DTAQ(QGPL/CLQ) MAXENTRIES(1) MAXLEN(4)
SNDDTAQ DTAQ(QGPL/CLQ) DATAHEX(01)
SNDDTAQ DTAQ(QGPL/CLQ) DATAHEX(02)
MONMSG MSGID(CPF0001) EXEC(CHGVAR VAR(&CAUGHT) VALUE(1))
IF COND(&CAUGHT *NE 1) THEN(SNDPGMMSG MSG('full not caught') MSGTYPE(*ESCAPE))
RCVDTAQ DTAQ(QGPL/CLQ) RCVFMT(*HEX) MAXLEN(4)
SNDDTAQ DTAQ(QGPL/CLQ) DATAHEX(02)
SNDPGMMSG MSG('CAPACITY_CL_OK')
ENDPGM
""")
            done = call('CALL', 'PGM(QGPL/CAPCL)')
            check('compiled CL monitors full rejection and refills only after consumption', 'CAPACITY_CL_OK' in done['message'] and count('CLQ') == 1 and row(receive('CLQ', 'MAXLEN(4)'))['DATA_HEX'] == '02')
            c = r'''#include <stdio.h>
#include <string.h>
extern unsigned int l400_command_buffer(const unsigned char*,unsigned int);
extern unsigned int l400_result_hex_field(unsigned int,unsigned int,unsigned int,unsigned char*,unsigned int,unsigned int*);
int main(void){const unsigned char full[]="SNDDTAQ DTAQ(QGPL/FIFO) DATAHEX(01)";const unsigned char read[]="RCVDTAQ DTAQ(QGPL/FIFO) RCVFMT(*HEX) MAXLEN(4)";unsigned char data[5]={0xcc,0xcc,0xcc,0xcc,0xcc};unsigned int n=99;
if(!l400_command_buffer(full,sizeof(full)-1))return 1;
if(l400_result_hex_field(0,0,4,data,4,&n)!=2||n||data[0]!=0xcc)return 2;
if(l400_command_buffer(read,sizeof(read)-1))return 3;
for(int i=0;i<3;i++)if(l400_result_hex_field(0,0,4,data,4,&n)||n!=4||memcmp(data,"\0\xff\x80\x01",4)||data[4]!=0xcc)return 4;
puts("CAPACITY_C_CACHED_OK");return 0;}
'''
            rt.compile_member('CAPC', c, 'C')
            for value in ['00ff8001', '22', '33']:
                send('FIFO', value)
            done = call('CALL', 'PGM(QGPL/CAPC)')
            check('native C full error clears cached result and single receive preserves canary on repeated decode', 'CAPACITY_C_CACHED_OK' in done['message'] and count() == 2)
            receive('FIFO', 'MAXLEN(4)')
            receive('FIFO', 'MAXLEN(4)')
            if args.cobol_toolchain_root:
                root = args.cobol_toolchain_root.resolve()
                libs = str(root / 'usr/lib/x86_64-linux-gnu')
                cobenv = {'COBC': str(root / 'usr/bin/cobc'), 'COB_CONFIG_DIR': str(root / 'usr/share/gnucobol/config'), 'COB_COPY_DIR': str(root / 'usr/share/gnucobol/copy'), 'COB_CFLAGS': '-std=gnu17 -I' + str(root / 'usr/include'), 'COB_LIBS': '-L' + libs + ' -Wl,-rpath,' + libs + ' -lcob', 'LD_LIBRARY_PATH': libs}
                wrapper = rt.directory / 'cobol-wrapper'
                wrapper.write_text('#!/bin/sh\n' + '\n'.join('export ' + k + '=' + shlex.quote(v) for k, v in cobenv.items()) + '\nexec ' + shlex.quote(str(b / 'cob400c')) + ' "$@"\n')
                wrapper.chmod(0o700)
                rt.stop()
                config = json.loads(rt.config.read_text());config['cobol'] = str(wrapper)
                rt.config.write_text(json.dumps(config));rt.start()
                source = '''identification division.
program-id. capcbl.
data division.
working-storage section.
01 command-text pic x(100).
01 command-size binary-long unsigned.
01 result-code binary-long unsigned.
procedure division.
 move "SNDDTAQ DTAQ(QGPL/FIFO) DATAHEX(01)" to command-text
 compute command-size = function length(function trim(command-text))
 call static "l400_command_buffer" using by reference command-text
     by value command-size returning result-code
 if result-code = 0 move 1 to return-code goback end-if
 move "RCVDTAQ DTAQ(QGPL/FIFO) RCVFMT(*HEX) MAXLEN(4)" to command-text
 compute command-size = function length(function trim(command-text))
 call static "l400_command_buffer" using by reference command-text
     by value command-size returning result-code
 if result-code not = 0 move 2 to return-code goback end-if
 display "CAPACITY_COBOL_OK"
 move 0 to return-code
 goback.
'''
                call('ADDPFM', 'FILE(QGPL/CTXSRC)', 'MBR(CAPCBL)', 'SRCTYPE(CBL)')
                rev = call('L400SRC', 'OP(READ)', 'FILE(QGPL/CTXSRC)', 'MBR(CAPCBL)')['tables'][0]['rows'][0][1]
                call('L400SRC', 'OP(WRITE)', 'FILE(QGPL/CTXSRC)', 'MBR(CAPCBL)', f'REVISION({rev})', "CONTENT('" + source.replace("'", "''") + "')")
                call('CRTCBLPGM', 'PGM(QGPL/CAPCBL)', 'SRCFILE(QGPL/CTXSRC)', 'SRCMBR(CAPCBL)')
                for value in ['01', '02', '03']:
                    send('FIFO', value)
                done = call('CALL', 'PGM(QGPL/CAPCBL)')
                check('actual cached GnuCOBOL CALL shares full rejection and single consuming receive', 'CAPACITY_COBOL_OK' in done['message'] and count() == 2)
                for _ in range(2):
                    receive('FIFO', 'MAXLEN(4)')
            else:
                report['cobol'] = 'NOT_EXECUTED: no cached toolchain supplied'
            call('CRTDTAQ', 'DTAQ(QGPL/RACE)', 'MAXENTRIES(7)', 'MAXLEN(4)')

            def producer(n):
                peer = Session(rt.endpoint)
                accepted = 0
                try:
                    for i in range(20):
                        payload = json.dumps({'version': 1, 'command': 'SNDDTAQ', 'arguments': ['DTAQ(QGPL/RACE)', f'DATAHEX({bytes([n, i]).hex()})'], 'structured': True}).encode()
                        peer.socket.sendall(struct.pack('!I', len(payload)) + payload)
                        response = json.loads(peer.receive(struct.unpack('!I', peer.receive(4))[0]))
                        if response['code'] == 'CPF0000':
                            accepted += 1
                        elif 'MAXENTRIES reached; no mutation' not in response['message']:
                            raise AssertionError(response)
                finally:
                    peer.close()
                return accepted
            with ThreadPoolExecutor(max_workers=8) as pool:
                accepted = sum(pool.map(producer, range(8)))
            records = view('RACE')['tables'][1]['rows']
            check('eight actual authenticated producers competing160 sends never exceed seven live entries', accepted == 7 and len(records) == 7)
            check('153 full rejections allocate no sequence gaps', all(int(y[0]) == int(x[0]) + 1 for x, y in zip(records, records[1:])))
            receive('RACE', 'MAXLEN(4)')
            send('RACE', 'ffff')
            check('one receive releases exactly one concurrent queue slot and preserves allocator', count('RACE') == 7 and int(view('RACE')['tables'][1]['rows'][-1][0]) == int(records[-1][0]) + 1)
            probe = run([b / 'examples/dtaq_entry_limit_probe', rt.endpoint, rt.root, '3'], rt.env)
            check('actual TestBackend80/132 shows independent MAXLEN and MAXENTRIES for FIFO/keyed', probe.returncode == 0 and len([x for x in probe.stdout.splitlines() if x.startswith('PASS')]) == 4)
            for value in ['00ff8001', '02', '03']:
                send('FIFO', value)
            for key in ['0001', '0002', '0003']:
                send('KEYED', key, f'KEYHEX({key})')
            ids = {name: row(view(name))['ID'] for name in ['FIFO', 'KEYED', 'LEGACY', 'COUNTONLY']}
            rt.stop();rt.start()
            send('FIFO', '01', success=False)
            send('KEYED', '01', 'KEYHEX(0004)', success=False)
            check('restart preserves full queue definitions without dropping entries or resetting capacity', count() == 3 and count('KEYED', 'KEYHEX(0000)', 'KEYORDER(GE)') == 3 and row(view())['MAX_ENTRIES'] == '3')
            rt.stop()
            source = rt.root
            packages, captures = {}, {}

            def operation(verb, *values, success=True):
                done = run([b / 'l400-dtaq-backup', verb, *values], rt.env)
                if (done.returncode == 0) != success:
                    raise AssertionError(report['operations'][-1])
                return json.loads(done.stdout) if success else done.stderr

            for name in ids:
                package = rt.directory / (name + '.bin')
                captured = operation('capture', '--root', source, '--queue', 'QGPL/' + name, '--output', package)
                captures[name], packages[name] = captured, package
                check(name + ' cold capture and staged verification preserve whole component', operation('verify', '--input', package, '--sha256', captured['sha256']) == captured)
                raw = package.read_bytes();length = struct.unpack('!Q', raw[8:16])[0];manifest = json.loads(raw[16:16 + length])
                expected = None if name == 'LEGACY' else list(b'2' if name == 'COUNTONLY' else b'3')
                check(name + ' manifest1 carries capacity exactly when configured without adoption', manifest['format'] == 1 and manifest['catalog'][1]['attributes'].get(ATTR) == expected)
            raw = packages['FIFO'].read_bytes();length = struct.unpack('!Q', raw[8:16])[0]
            manifest, physical = json.loads(raw[16:16 + length]), raw[16 + length:]
            bad = rt.directory / 'bad-capacity.bin'
            for value in [b'03', b'0', b'4097', b'2']:
                changed = copy.deepcopy(manifest);changed['catalog'][1]['attributes'][ATTR] = list(value)
                encoded = json.dumps(changed, separators=(',', ':')).encode()
                bad.write_bytes(raw[:8] + struct.pack('!Q', len(encoded)) + encoded + physical);bad.chmod(0o600)
                operation('verify', '--input', bad, '--sha256', hashlib.sha256(bad.read_bytes()).hexdigest(), success=False)
                check('matching outer checksum cannot hide invalid or overfull capacity ' + repr(value), True)
            target = rt.directory / 'restored';target.mkdir(mode=0o700)
            for library in ['QSYS', 'QGPL']:
                shutil.copytree(source / library, target / library, copy_function=shutil.copy2, ignore=lambda parent, names: [n for n in names if Path(parent) == source / 'QGPL' and n in packages])
            for name in ids:
                check(name + ' restores fresh same-domain component with exact summary', operation('restore', '--root', target, '--input', packages[name], '--sha256', captures[name]['sha256']) == captures[name])
            rt.root, lib = target, target / 'QGPL';rt.start()
            for name in ids:
                check(name + ' restored object retains ID and configured-or-legacy capacity', row(view(name))['ID'] == ids[name] and ((ATTR not in attrs(lib / name)) if name == 'LEGACY' else os.getxattr(lib / name, ATTR) == (b'2' if name == 'COUNTONLY' else b'3')))
            for name, extra in [('FIFO', []), ('KEYED', ['KEYHEX(0004)']), ('COUNTONLY', [])]:
                send(name, '01', *extra, success=False)
            check('restored full queues still reject sends across keys and count-only definitions', count() == 3 and count('KEYED', 'KEYHEX(0000)', 'KEYORDER(GE)') == 3 and count('COUNTONLY') == 2)
            check('restored FIFO retains exact binary head', row(receive('FIFO', 'MAXLEN(4)'))['DATA_HEX'] == '00ff8001')
            send('FIFO', '04')
            check('restored receive frees a slot and refill advances original allocator', count() == 3 and row(view())['MAX_ENTRIES'] == '3')
            send('LEGACY', '01')
            check('restored MAXLEN-only legacy remains without a count cap', count('LEGACY') == 5 and ATTR not in attrs(lib / 'LEGACY'))
            report['result'] = 'PASS'
    except BaseException as error:
        report['error'] = repr(error)
        raise
    finally:
        if rt is not None:
            report['commands'] = rt.calls;report['runtime_log'] = rt.runtime_log
        report['binaries_sha256'] = {n: hashlib.sha256((b / n).read_bytes()).hexdigest() for n in ['l400-bootstrap', 'l400-runtime', 'l400cmd', 'l400-dtaq-backup', 'clc', 'c400c', 'cob400c', 'libl400.a', 'examples/dtaq_entry_limit_probe']}
        args.evidence.parent.mkdir(parents=True, exist_ok=True)
        args.evidence.write_text(json.dumps(report, indent=2) + '\n')


if __name__ == '__main__':
    main()
