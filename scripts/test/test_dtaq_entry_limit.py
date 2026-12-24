#!/usr/bin/env python3
"""Configured per-entry DTAQ limits in private same-UID sled fixtures only."""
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

ATTRIBUTE = 'user.l400.dtaq.maxlen'


def attrs(path):
    return {n: os.getxattr(path, n) for n in os.listxattr(path)}


def restore_attrs(path, saved):
    for n in set(os.listxattr(path)) - set(saved):
        os.removexattr(path, n)
    for n, value in saved.items():
        os.setxattr(path, n, value)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--bin-dir', type=Path, required=True)
    parser.add_argument('--cobol-toolchain-root', type=Path)
    parser.add_argument('--evidence', type=Path, required=True)
    args = parser.parse_args()
    if args.evidence.exists():
        parser.error('Preserve existing evidence')
    b = args.bin_dir.resolve()
    report = {'result': 'FAIL', 'scope': 'Optional immutable configured payload-byte bound for existing sled FIFO1/keyed2; absence remains legacy. Actual private own-UID runtime/CLI/alias/C/CL and optional cached GnuCOBOL; same-domain cold component backup/restart and TestBackend80/132 only. Synthetic catalog corruption and authority fixtures, no host/credentials/NSS/user-data migration or general quotas/ABI/full/ARM64/PG/ISO/Oracle acceptance.', 'checks': [], 'operations': []}
    rt = None

    def check(label, ok):
        report['checks'].append({'label': label, 'status': 'PASS' if ok else 'FAIL'})
        print(('PASS ' if ok else 'FAIL ') + label, flush=True)
        if not ok:
            raise AssertionError(label)

    def run(argv, env):
        result = subprocess.run(list(map(str, argv)), env=env, text=True, capture_output=True, timeout=35)
        report['operations'].append({'argv': list(map(str, argv)), 'exit': result.returncode, 'stdout': result.stdout, 'stderr': result.stderr})
        return result

    def row(response, index=0):
        t = response['tables'][index]
        return dict(zip(t['columns'], t['rows'][0]))

    try:
        with PrivateRuntime(b) as rt:
            call = rt.call
            lib = rt.root / 'QGPL'
            (rt.root / '.dtaq-entry-limit-fixture').write_bytes(b'private own-UID entry limit fixture')
            parameters = rt.metadata('CRTDTAQ')
            maximum = [p for p in parameters if p['PARAMETER'] == 'MAXLEN']
            check('current metadata exposes optional MAXLEN without adopting a default', len(maximum) == 1 and maximum[0]['DEFAULT'] == '' and maximum[0]['REQUIRED'] == 'false' and os.getxattr(rt.root / 'QSYS/CRTDTAQ', 'user.l400.cmd.schema') == command_schema())
            check('prompt accepts explicit MAXLEN and leaves it absent when omitted', 'MAXLEN(4)' in rt.prompted('CRTDTAQ', DTAQ='QGPL/FIFO', MAXLEN=4) and not any(x.startswith('MAXLEN(') for x in rt.prompted('CRTDTAQ', DTAQ='QGPL/LEGACY')))
            for value in ['0', '-1', '64513', '18446744073709551616', 'x', "''"]:
                call('CRTDTAQ', 'DTAQ(QGPL/BAD)', f'MAXLEN({value})', success=False)
                check('invalid creation MAXLEN ' + value + ' leaves no object', not (lib / 'BAD').exists())
            for extra in [('SEQ(*KEYED)', 'KEYLEN(0)'), ('SEQ(*KEYED)', 'KEYLEN(257)'), ('SEQ(*KEYED)',), ('KEYLEN(2)',), ('SEQ(*LIFO)',), ('MAXLEN(2)',)]:
                call('CRTDTAQ', 'DTAQ(QGPL/BAD)', 'MAXLEN(4)', *extra, success=False)
                check('invalid layout or duplicate MAXLEN creates no object ' + repr(extra), not (lib / 'BAD').exists())
            for name, extra in [('FIFO', []), ('KEYED', ['SEQ(*KEYED)', 'KEYLEN(2)'])]:
                call('CRTDTAQ', *rt.prompted('CRTDTAQ', DTAQ='QGPL/' + name, MAXLEN=4, **({'SEQ': '*KEYED', 'KEYLEN': 2} if extra else {})))
                check(name + ' stores canonical explicit bound without changing data format', os.getxattr(lib / name, ATTRIBUTE) == b'4' and os.getxattr(lib / name, 'user.l400.data.version') == (b'2' if extra else b'1'))
            call('CRTDTAQ', 'DTAQ(QGPL/LEGACY)')
            call('SNDDTAQ', 'DTAQ(QGPL/LEGACY)', 'MSG(12345)')
            legacy_view = call('DSPDTAQ', 'DTAQ(QGPL/LEGACY)')
            check('legacy queue retains five-byte value and original three-column display', row(legacy_view)['COUNT'] == '1' and legacy_view['tables'][0]['columns'] == ['DTAQ', 'ID', 'COUNT'] and ATTRIBUTE not in attrs(lib / 'LEGACY'))

            def display(name='FIFO', *extra):
                return call('DSPDTAQ', 'DTAQ(QGPL/' + name + ')', *extra)

            def receive(name='FIFO', *extra, success=True):
                return call('RCVDTAQ', 'DTAQ(QGPL/' + name + ')', 'RCVFMT(*HEX)', *extra, success=success)

            def send(name, payload, *extra, success=True):
                return call('SNDDTAQ', 'DTAQ(QGPL/' + name + ')', "DATAHEX('" + payload + "')", *extra, success=success)

            check('new FIFO and keyed display advertise the bound', row(display())['MAX_ENTRY_LENGTH'] == '4' and row(display('KEYED'))['MAX_ENTRY_LENGTH'] == '4')
            send('FIFO', '')
            send('FIFO', '00ff8001')
            before = display()
            send('FIFO', '0001020304', success=False)
            call('SNDDTAQ', 'DTAQ(QGPL/FIFO)', "MSG('ééé')", success=False)
            check('binary and UTF8 oversize rejection returns no insertion or poison', display() == before)
            call('SNDDTAQ', 'DTAQ(QGPL/FIFO)', "MSG('éé')")
            entries = display()['tables'][1]['rows']
            check('configured limit counts UTF8 bytes and definite failures do not allocate IDs', entries[2][2] == 'c3a9c3a9' and int(entries[2][0]) == int(entries[1][0]) + 1)
            check('empty FIFO still succeeds with zero caller buffer', row(receive('FIFO', 'MAXLEN(0)'))['DATA_HEX'] == '')
            before = display()
            receive('FIFO', 'MAXLEN(3)', success=False)
            check('caller receive capacity remains separate and preserves oversized head', display() == before)
            check('exact bound receives binary bytes', row(receive('FIFO', 'MAXLEN(4)'))['DATA_HEX'] == '00ff8001')
            check('legacy text receive also respects configured queue', call('RCVDTAQ', 'DTAQ(QGPL/FIFO)')['message'] == 'éé')
            for payload in ['', '0001020304']:
                send('KEYED', payload, 'KEYHEX(00ff)', success=False)
            send('KEYED', '00ff8001', 'KEYHEX(00ff)')
            before = display('KEYED', 'KEYHEX(00ff)')
            send('KEYED', '0001020304', 'KEYHEX(00ff)', success=False)
            check('key bytes are independent from four-byte payload bound; failed send preserves view', display('KEYED', 'KEYHEX(00ff)') == before)
            receive('KEYED', 'KEYHEX(00ff)', 'MAXLEN(3)', success=False)
            check('keyed caller receive limit preserves head', display('KEYED', 'KEYHEX(00ff)') == before)
            check('keyed peek and exact receive retain same bytes and sequence', row(receive('KEYED', 'KEYHEX(00ff)', 'MAXLEN(4)', 'PEEK(*YES)')) == row(receive('KEYED', 'KEYHEX(00ff)', 'MAXLEN(4)')) | {'PEEK': '*YES'})
            send('KEYED', '41', 'KEYHEX(4242)')
            check('relational keyed receive shares bound and returns qualifying actual key', row(receive('KEYED', 'KEYHEX(0000)', 'KEYORDER(GE)', 'MAXLEN(4)'))['KEYHEX'] == '4242')
            identity = row(display())['ID']
            send('FIFO', '01', 'OBJID(stale)', success=False)
            check('bound does not bypass existing OBJID precondition', row(display())['COUNT'] == '0' and row(display())['ID'] == identity)
            for raw in [b'0', b'64513', b'04', b'+4', b' 4', b'4 ', b'\xff']:
                os.setxattr(lib / 'FIFO', ATTRIBUTE, raw)
                try:
                    send('FIFO', '01', success=False)
                    display_failed = call('DSPDTAQ', 'DTAQ(QGPL/FIFO)', success=False)
                    check('corrupt definition refuses without repair ' + repr(raw), display_failed.get('tables', []) == [] and os.getxattr(lib / 'FIFO', ATTRIBUTE) == raw)
                finally:
                    os.setxattr(lib / 'FIFO', ATTRIBUTE, b'4')
            send('FIFO', '1234')
            check('explicit fixture restoration permits valid send without clearing a poison', row(receive('FIFO', 'MAXLEN(4)'))['DATA_HEX'] == '1234')
            saved = attrs(lib / 'FIFO')
            call('GRTOBJAUT', 'OBJ(QGPL/FIFO)', 'OBJTYPE(*DTAQ)', 'USER(*PUBLIC)', 'AUT(*USE)')
            os.setxattr(lib / 'FIFO', 'user.l400.owner', b'SYNTHETICOWNER')
            os.setxattr(lib / 'FIFO', 'user.l400.owner_uid', b'4294967294')
            try:
                send('FIFO', '01', success=False)
                receive('FIFO', success=False)
                check('configured queue preserves independent CHANGE authority requirement', row(display())['COUNT'] == '0')
            finally:
                restore_attrs(lib / 'FIFO', saved)

            cmd = rt.root / 'QSYS/CRTDTAQ'
            saved_cmd = attrs(cmd)
            os.setxattr(cmd, 'user.l400.cmd.schema', b'79')
            try:
                call('CRTDTAQ', 'DTAQ(QGPL/NOOLD)', 'MAXLEN(4)', success=False)
                check('configured creation refuses prior metadata79 without adoption', not (lib / 'NOOLD').exists() and os.getxattr(cmd, 'user.l400.cmd.schema') == b'79')
            finally:
                restore_attrs(cmd, saved_cmd)
            call('GRTOBJAUT', 'OBJ(QSYS/CRTDTAQ)', 'OBJTYPE(*CMD)', 'USER(*PUBLIC)', 'AUT(*EXCLUDE)')
            os.setxattr(cmd, 'user.l400.owner', b'SYNTHETICOWNER')
            os.setxattr(cmd, 'user.l400.owner_uid', b'4294967294')
            try:
                call('CRTDTAQ', 'DTAQ(QGPL/NOCMD)', 'MAXLEN(4)', success=False)
                check('new configured creation requires current CMD USE independently of queue library rights', not (lib / 'NOCMD').exists())
            finally:
                restore_attrs(cmd, saved_cmd)
            env = dict(rt.env, L400_RUNTIME_SOCKET=str(rt.endpoint))
            alias = rt.directory / 'CRTDTAQ'
            alias.symlink_to(b / 'l400cmd')
            done = run([alias, 'DTAQ(QGPL/ALIASQ)', 'MAXLEN(4)'], env)
            check('actual packaged-style alias creates configured queue through runtime', done.returncode == 0 and os.getxattr(lib / 'ALIASQ', ATTRIBUTE) == b'4')
            done = run([b / 'l400cmd', 'snddtaq', 'DTAQ(QGPL/ALIASQ)', 'DATAHEX(0001020304)'], env)
            check('actual CLI lowercase send rejects oversize before effect', done.returncode != 0 and row(display('ALIASQ'))['COUNT'] == '0')
            rt.compile_member('BOUNDCL', """PGM
DCL VAR(&CAUGHT) TYPE(*INT) LEN(4) VALUE(0)
DCL VAR(&H) TYPE(*CHAR) LEN(8)
DCL VAR(&N) TYPE(*DEC) LEN(5)
CRTDTAQ DTAQ(QGPL/CLQ) MAXLEN(4)
SNDDTAQ DTAQ(QGPL/CLQ) DATAHEX(0001020304)
MONMSG MSGID(CPF0001) EXEC(CHGVAR VAR(&CAUGHT) VALUE(1))
IF COND(&CAUGHT *NE 1) THEN(SNDPGMMSG MSG('missing rejection') MSGTYPE(*ESCAPE))
SNDDTAQ DTAQ(QGPL/CLQ) DATAHEX(00ff8001)
RCVDTAQ DTAQ(QGPL/CLQ) RCVFMT(*HEX) MAXLEN(4) HEXVAR(&H) LENVAR(&N)
SNDPGMMSG MSG(&H)
SNDPGMMSG MSG(&N)
ENDPGM
""")
            result = call('CALL', 'PGM(QGPL/BOUNDCL)')
            check('compiled CL creates bounded queue monitors rejected send and receives staged bytes', '00ff8001' in result['message'] and os.getxattr(lib / 'CLQ', ATTRIBUTE) == b'4' and row(display('CLQ'))['COUNT'] == '0')
            c = r'''#include <stdio.h>
#include <string.h>
extern unsigned int l400_command_buffer(const unsigned char *,unsigned int);
extern unsigned int l400_result_hex_field(unsigned int,unsigned int,unsigned int,unsigned char *,unsigned int,unsigned int *);
int main(void){
 const unsigned char bad[]="SNDDTAQ DTAQ(QGPL/FIFO) DATAHEX(0001020304)";
 const unsigned char good[]="RCVDTAQ DTAQ(QGPL/FIFO) RCVFMT(*HEX) MAXLEN(4)";
 unsigned char raw[5]={0xcc,0xcc,0xcc,0xcc,0xcc};unsigned int n=0;
 if(!l400_command_buffer(bad,sizeof(bad)-1)||l400_command_buffer(good,sizeof(good)-1))return 1;
 for(int i=0;i<3;i++)if(l400_result_hex_field(0,0,4,raw,4,&n)||n!=4||memcmp(raw,"\0\xff\x80\x01",4)||raw[4]!=0xcc)return 2;
 puts("BOUND_C_CACHED_BYTES_OK");return 0;}
'''
            rt.compile_member('BOUNDC', c, 'C')
            send('FIFO', '00ff8001')
            result = call('CALL', 'PGM(QGPL/BOUNDC)')
            check('native C rejects oversize and reads exact cached receipt repeatedly with canary', 'BOUND_C_CACHED_BYTES_OK' in result['message'] and row(display())['COUNT'] == '0')
            if args.cobol_toolchain_root:
                root = args.cobol_toolchain_root.resolve()
                cobenv = {'COBC': str(root / 'usr/bin/cobc'), 'COB_CONFIG_DIR': str(root / 'usr/share/gnucobol/config'), 'COB_COPY_DIR': str(root / 'usr/share/gnucobol/copy'), 'COB_CFLAGS': '-std=gnu17 -I' + str(root / 'usr/include'), 'COB_LIBS': '-L' + str(root / 'usr/lib/x86_64-linux-gnu') + ' -Wl,-rpath,' + str(root / 'usr/lib/x86_64-linux-gnu') + ' -lcob', 'LD_LIBRARY_PATH': str(root / 'usr/lib/x86_64-linux-gnu')}
                wrapper = rt.directory / 'cobol-wrapper'
                wrapper.write_text('#!/bin/sh\n' + '\n'.join('export ' + k + '=' + shlex.quote(v) for k, v in cobenv.items()) + '\nexec ' + shlex.quote(str(b / 'cob400c')) + ' "$@"\n')
                wrapper.chmod(0o700)
                rt.stop()
                config = json.loads(rt.config.read_text())
                config['cobol'] = str(wrapper)
                rt.config.write_text(json.dumps(config))
                rt.start()
                content = '''identification division.
program-id. boundcbl.
data division.
working-storage section.
01 command-text pic x(100).
01 command-size binary-long unsigned.
01 result-code binary-long unsigned.
procedure division.
 move "SNDDTAQ DTAQ(QGPL/FIFO) DATAHEX(0001020304)" to command-text
 compute command-size = function length(function trim(command-text))
 call static "l400_command_buffer" using by reference command-text
     by value command-size returning result-code
 if result-code = 0 move 1 to return-code goback end-if
 move "SNDDTAQ DTAQ(QGPL/FIFO) DATAHEX(00ff8001)" to command-text
 compute command-size = function length(function trim(command-text))
 call static "l400_command_buffer" using by reference command-text
     by value command-size returning result-code
 if result-code not = 0 move 2 to return-code goback end-if
 display "BOUND_COBOL_OK"
 move 0 to return-code
 goback.
'''
                call('ADDPFM', 'FILE(QGPL/CTXSRC)', 'MBR(BOUNDCBL)', 'SRCTYPE(CBL)')
                rev = call('L400SRC', 'OP(READ)', 'FILE(QGPL/CTXSRC)', 'MBR(BOUNDCBL)')['tables'][0]['rows'][0][1]
                call('L400SRC', 'OP(WRITE)', 'FILE(QGPL/CTXSRC)', 'MBR(BOUNDCBL)', f'REVISION({rev})', "CONTENT('" + content.replace("'", "''") + "')")
                call('CRTCBLPGM', 'PGM(QGPL/BOUNDCBL)', 'SRCFILE(QGPL/CTXSRC)', 'SRCMBR(BOUNDCBL)')
                result = call('CALL', 'PGM(QGPL/BOUNDCBL)')
                check('cached GnuCOBOL actual CALL shares send bound without a new ABI', 'BOUND_COBOL_OK' in result['message'] and row(receive('FIFO', 'MAXLEN(4)'))['DATA_HEX'] == '00ff8001')
            else:
                report['cobol'] = 'NOT_EXECUTED: --cobol-toolchain-root not supplied'

            def producer(n):
                peer = Session(rt.endpoint)
                try:
                    for i in range(10):
                        peer.call('SNDDTAQ', 'DTAQ(QGPL/FIFO)', 'DATAHEX(0001020304)', succeeds=False)
                        peer.call('SNDDTAQ', 'DTAQ(QGPL/FIFO)', f'DATAHEX({bytes([n, i, 0, 255]).hex()})')
                finally:
                    peer.close()
            with ThreadPoolExecutor(max_workers=4) as pool:
                list(pool.map(producer, range(4)))
            records = display()['tables'][1]['rows']
            check('four authenticated producers retain all forty exact-size messages without sequence gaps on rejection', len(records) == 40 and all(int(y[0]) == int(x[0]) + 1 for x, y in zip(records, records[1:])))
            check('per-producer FIFO payload order remains stable', all([bytes.fromhex(r[2])[1] for r in records if bytes.fromhex(r[2])[0] == n] == list(range(10)) for n in range(4)))
            for _ in records:
                receive('FIFO', 'MAXLEN(4)')
            done = run([b / 'examples/dtaq_entry_limit_probe', rt.endpoint, rt.root], rt.env)
            check('actual viewer TestBackend80/132 validates and displays FIFO/keyed bound', done.returncode == 0 and len([x for x in done.stdout.splitlines() if x.startswith('PASS')]) == 4)
            send('FIFO', '00ff8001')
            send('KEYED', '01020304', 'KEYHEX(00ff)')
            source = rt.root
            identity = {name: row(display(name))['ID'] for name in ['FIFO', 'KEYED', 'LEGACY']}
            rt.stop()
            rt.start()
            check('restart preserves definitions payloads and absent legacy attribute', row(display())['MAX_ENTRY_LENGTH'] == '4' and row(display('KEYED'))['MAX_ENTRY_LENGTH'] == '4' and ATTRIBUTE not in attrs(lib / 'LEGACY'))
            send('FIFO', '0001020304', success=False)
            check('restart cannot silently relax explicit bound', row(display())['COUNT'] == '1')
            rt.stop()

            def operation(verb, *values, success=True):
                done = run([b / 'l400-dtaq-backup', verb, *values], rt.env)
                if (done.returncode == 0) != success:
                    raise AssertionError(report['operations'][-1])
                return json.loads(done.stdout) if success else done.stderr

            packages = {}
            captures = {}
            for name in ['FIFO', 'KEYED', 'LEGACY']:
                path = rt.directory / (name + '.bin')
                captured = operation('capture', '--root', source, '--queue', 'QGPL/' + name, '--output', path)
                packages[name], captures[name] = path, captured
                check(name + ' cold capture and staged verification preserve complete queue', operation('verify', '--input', path, '--sha256', captured['sha256']) == captured)
                raw = path.read_bytes()
                length = struct.unpack('!Q', raw[8:16])[0]
                manifest = json.loads(raw[16:16 + length])
                attribute = manifest['catalog'][1]['attributes'].get(ATTRIBUTE)
                check(name + ' existing manifest1 transports explicit bound only when present', manifest['format'] == 1 and attribute == (None if name == 'LEGACY' else list(b'4')))
            raw = packages['FIFO'].read_bytes()
            length = struct.unpack('!Q', raw[8:16])[0]
            manifest, physical = json.loads(raw[16:16 + length]), raw[16 + length:]
            bad = rt.directory / 'invalid-bound.bin'
            for value in [b'04', b'0', b'64513', b'3']:
                changed = copy.deepcopy(manifest)
                changed['catalog'][1]['attributes'][ATTRIBUTE] = list(value)
                encoded = json.dumps(changed, separators=(',', ':')).encode()
                bad.write_bytes(raw[:8] + struct.pack('!Q', len(encoded)) + encoded + physical)
                bad.chmod(0o600)
                digest = hashlib.sha256(bad.read_bytes()).hexdigest()
                operation('verify', '--input', bad, '--sha256', digest, success=False)
                check('self-consistent outer hash cannot hide malformed or smaller-than-payload bound ' + repr(value), True)
            target = rt.directory / 'restored'
            target.mkdir(mode=0o700)
            for library in ['QSYS', 'QGPL']:
                shutil.copytree(source / library, target / library, copy_function=shutil.copy2, ignore=lambda p, names: [n for n in names if Path(p) == source / 'QGPL' and n in packages])
            for name in packages:
                check(name + ' fresh restore preserves original component summary', operation('restore', '--root', target, '--input', packages[name], '--sha256', captures[name]['sha256']) == captures[name])
            rt.root, lib = target, target / 'QGPL'
            rt.start()
            for name in packages:
                check(name + ' restored current ID and definition retain legacy distinction', row(display(name))['ID'] == identity[name] and os.getxattr(lib / name, ATTRIBUTE) == b'4' if name != 'LEGACY' else row(display(name))['ID'] == identity[name] and ATTRIBUTE not in attrs(lib / name))
            send('FIFO', '0001020304', success=False)
            send('KEYED', '0001020304', 'KEYHEX(00ff)', success=False)
            check('restored FIFO and keyed still reject oversized sends', row(display())['COUNT'] == '1' and row(display('KEYED', 'KEYHEX(00ff)'))['COUNT'] == '1')
            check('restore retains exact binary FIFO/keyed payloads', row(receive('FIFO', 'MAXLEN(4)'))['DATA_HEX'] == '00ff8001' and row(receive('KEYED', 'KEYHEX(00ff)', 'MAXLEN(4)'))['DATA_HEX'] == '01020304')
            send('LEGACY', '0001020304')
            check('restored legacy remains without implicit bound or migration', row(display('LEGACY'))['COUNT'] == '2' and ATTRIBUTE not in attrs(lib / 'LEGACY'))
            report['result'] = 'PASS'
    except BaseException as error:
        report['error'] = repr(error)
        raise
    finally:
        if rt is not None:
            report['commands'] = rt.calls
            report['runtime_log'] = rt.runtime_log
        report['binaries_sha256'] = {n: hashlib.sha256((b / n).read_bytes()).hexdigest() for n in ['l400-bootstrap', 'l400-runtime', 'l400cmd', 'l400-dtaq-backup', 'clc', 'c400c', 'cob400c', 'libl400.a', 'examples/dtaq_entry_limit_probe']}
        args.evidence.parent.mkdir(parents=True, exist_ok=True)
        args.evidence.write_text(json.dumps(report, indent=2) + '\n')


if __name__ == '__main__':
    main()
