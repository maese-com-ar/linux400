#!/usr/bin/env python3
"""Cold CHAR/LGL/DEC backup and absent-object restore, actual private CL/C/runtime."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
from command_schema import command_schema
from local_runtime_fixture import PrivateRuntime

ATTR = 'user.l400.data_area'


def attrs(path):
    return {n: os.getxattr(path, n) for n in os.listxattr(path)}


def reset(path, values):
    for n in set(os.listxattr(path)) - set(values): os.removexattr(path, n)
    for n, value in values.items(): os.setxattr(path, n, value)


def snapshot(path):
    return path.read_bytes(), attrs(path), path.stat().st_mode & 0o7777


def row(response):
    table = response['tables'][0]
    return dict(zip(table['columns'], table['rows'][0]))


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('--bin-dir', type=Path, required=True)
    p.add_argument('--evidence', type=Path, required=True)
    a = p.parse_args()
    if a.evidence.exists(): p.error('Preserve existing evidence')
    b = a.bin_dir.resolve()
    report = {'result': 'FAIL', 'scope': 'OriginalF05/F09 one cold typed DTAARA component, own realUID/private namespaces; canonical existing CHAR/LGL/DEC, actual CLI/CL/C/runtime/restart. Library is independently recovered by the actual cold-DTAQ library restore using a synthetic shared dataset. No SAVLIB/system/coordinated DB/jobs/spool checkpoint, new users/credentials/host/security, foreignUID, cross-boot remap, production, Oracle/PG/full/ARM64/ISO or physical powerloss acceptance.', 'checks': [], 'commands': [], 'binaries_sha256': {n: hashlib.sha256((b/n).read_bytes()).hexdigest() for n in ['l400-runtime', 'l400-bootstrap', 'l400-dtaara-backup', 'l400cmd', 'clc', 'c400c', 'libl400.a', 'l400-dtaq-backup']}}
    src = dst = None

    def check(label, ok):
        report['checks'].append({'label': label, 'status': 'PASS' if ok else 'FAIL'})
        print(('PASS ' if ok else 'FAIL ') + label, flush=True)
        if not ok: raise AssertionError(label)

    def op(*args, success=True, structured=True):
        done = subprocess.run([str(b/'l400-dtaara-backup'), *map(str, args)], env=src.env,
                              capture_output=True, text=True, timeout=25, umask=0o002)
        report['commands'].append({'arguments': list(map(str, args)), 'exit': done.returncode, 'stdout': done.stdout, 'stderr': done.stderr})
        if (done.returncode == 0) != success: raise AssertionError(report['commands'][-1])
        return json.loads(done.stdout) if success and structured else done.stdout + done.stderr

    def variant(original, label, change):
        value = json.loads(original.read_text())
        change(value)
        # Keep the serde struct field order and canonical sorted attributes.
        for entry in value['catalog']: entry['attributes'] = dict(sorted(entry['attributes'].items()))
        data = json.dumps(value, separators=(',', ':'), ensure_ascii=False).encode()
        out = src.directory/(label+'.json'); out.write_bytes(data); out.chmod(0o600)
        return out, hashlib.sha256(data).hexdigest()

    try:
        with PrivateRuntime(b) as src, PrivateRuntime(b) as dst:
            src.call('CRTLIB', 'LIB(AREAS)')
            library = src.root/'AREAS'; library.chmod(0o700)
            cases = [('CHAR', '*CHAR', '8', 'ORIGINAL'), ('FLAG', '*LGL', '1', '1'), ('AMOUNT', '*DEC', '18 2', '-9007199254740992.03')]
            for name, kind, length, value in cases:
                src.call('CRTDTAARA', f'DTAARA(AREAS/{name})', f'TYPE({kind})', f'LEN({length})', f'VALUE({value})')
            src.call('CRTDTAARA', 'DTAARA(AREAS/UNSAVED)', 'TYPE(*CHAR)', 'LEN(4)', 'VALUE(KEEP)')
            src.call('CRTDTAQ', 'DTAQ(AREAS/ANCHOR)')
            src.call('SNDDTAQ', 'DTAQ(AREAS/ANCHOR)', 'DATAHEX(00ff80)')
            original = {name: snapshot(library/name) for name, *_ in cases}
            cl = "PGM\nDCL VAR(&C) TYPE(*CHAR) LEN(8)\nDCL VAR(&L) TYPE(*LGL) LEN(1)\nDCL VAR(&D) TYPE(*DEC) LEN(18 2)\nRTVDTAARA DTAARA(AREAS/CHAR) CLVAR(&C)\nRTVDTAARA DTAARA(AREAS/FLAG) CLVAR(&L)\nRTVDTAARA DTAARA(AREAS/AMOUNT) CLVAR(&D)\nSNDPGMMSG MSG(&C)\nSNDPGMMSG MSG(&L)\nSNDPGMMSG MSG(&D)\nENDPGM\n"
            dst.compile_member('AREACL', cl)
            c = r'''#include "L400API"
#include <stdio.h>
#include <string.h>
int main(void){const char *commands[]={"RTVDTAARA DTAARA(AREAS/CHAR)","RTVDTAARA DTAARA(AREAS/FLAG)","RTVDTAARA DTAARA(AREAS/AMOUNT)"};const char *expected[]={"ORIGINAL","1","-9007199254740992.03"};for(unsigned int i=0;i<3;i++){unsigned char value[64];memset(value,0xcc,sizeof value);uint32_t length=99;if(l400_command_buffer((const unsigned char*)commands[i],strlen(commands[i]))||l400_result_field(0,0,4,value,63,&length)||length!=strlen(expected[i])||memcmp(value,expected[i],length)||value[63]!=0xcc)return 1;}puts("RESTORED_TYPED_C_OK");return 0;}
'''
            header = (Path(__file__).resolve().parents[2]/'libl400/include/l400_runtime.h').read_text()
            for member, text in [('L400API', header), ('AREAC', c)]:
                dst.call('ADDPFM', 'FILE(QGPL/CTXSRC)', f'MBR({member})', 'SRCTYPE(C)')
                rev = dst.call('L400SRC', 'OP(READ)', 'FILE(QGPL/CTXSRC)', f'MBR({member})')['tables'][0]['rows'][0][1]
                text = "'" + text.replace("'", "''") + "'"
                dst.call('L400SRC', 'OP(WRITE)', 'FILE(QGPL/CTXSRC)', f'MBR({member})', f'CONTENT({text})', f'REVISION({rev})')
            dst.call('CRTPGM', 'PGM(QGPL/AREAC)', 'SRCFILE(QGPL/CTXSRC)', 'SRCMBR(AREAC)', 'INCSRCFILE(QGPL/CTXSRC)', 'INCSRCMBR(L400API)')
            check('current catalog and explicitly selected C header compile native consumers', os.getxattr(dst.root/'QSYS/RTVDTAARA', 'user.l400.cmd.schema') == command_schema())
            live = src.directory/'live.json'
            op('capture', '--root', src.root, '--area', 'AREAS/CHAR', '--output', live, success=False)
            check('live source runtime lease blocks capture without output', not live.exists())
            src.stop()
            anchor = src.directory/'anchor.bin'
            done = subprocess.run([str(b/'l400-dtaq-backup'), 'capture', '--root', str(src.root), '--queue', 'AREAS/ANCHOR', '--output', str(anchor)], env=src.env, capture_output=True, text=True, timeout=25)
            report['commands'].append({'kind': 'DTAQ independent library dependency capture', 'exit': done.returncode, 'stdout': done.stdout, 'stderr': done.stderr})
            check('actual cold DTAQ captures the shared library dependency separately', done.returncode == 0)
            anchor_summary = json.loads(done.stdout)
            packages, summaries = {}, {}
            for name, kind, *_ in cases:
                packages[name] = src.directory/(name+'.json')
                summaries[name] = op('capture', '--root', src.root, '--area', 'AREAS/'+name, '--output', packages[name])
                check(name+' private archive captures exact existing typed payload and original catalog', summaries[name]['data_type'] == kind and packages[name].stat().st_mode & 0o7777 == 0o600 and snapshot(library/name) == original[name] and bytes(json.loads(packages[name].read_text())['catalog'][1]['attributes'][ATTR]) == original[name][1][ATTR])
                check(name+' standalone materialized verify returns original summary without repair', op('verify', '--input', packages[name], '--sha256', summaries[name]['sha256']) == summaries[name] and snapshot(library/name) == original[name])
            package, digest = packages['CHAR'], summaries['CHAR']['sha256']
            op('restore', '--root', dst.root, '--input', package, '--sha256', digest, success=False)
            check('live target root lease blocks restore before effects', not (dst.root/'AREAS').exists())
            dst.stop()
            op('restore', '--root', dst.root, '--input', package, '--sha256', digest, success=False)
            check('missing independent library is never silently created', not (dst.root/'AREAS').exists())
            # Existing product DTAQ restore reconstructs the private library dependency.
            # This is an actual restore circuit with synthetic data, not a SAVLIB claim.
            done = subprocess.run([str(b/'l400-dtaq-backup'), 'restore', '--root', str(dst.root), '--input', str(anchor), '--sha256', anchor_summary['sha256'], '--restore-library'], env=src.env, capture_output=True, text=True, timeout=25)
            report['commands'].append({'kind': 'DTAQ independent library dependency restore', 'exit': done.returncode, 'stdout': done.stdout, 'stderr': done.stderr})
            target_lib = dst.root/'AREAS'; libattrs = attrs(library)
            check('actual DTAQ restore creates exact private library with only its captured queue', done.returncode == 0 and attrs(target_lib) == libattrs and {p.name for p in target_lib.iterdir()} == {'ANCHOR'})
            op('restore', '--root', dst.root, '--input', package, '--sha256', '0'*64, success=False)
            check('wrong SHA refuses before any area publication', not (target_lib/'CHAR').exists())
            bad = src.directory/'noncanonical.json'; bad.write_bytes(package.read_bytes() + b'\n'); bad.chmod(0o600)
            op('verify', '--input', bad, '--sha256', hashlib.sha256(bad.read_bytes()).hexdigest(), success=False)
            check('noncanonical JSON rejects even with matching outer SHA', not (target_lib/'CHAR').exists())
            mutations = [('format', lambda m: m.update(format=99)), ('platform', lambda m: m.update(platform='foreign')), ('unknown', lambda m: m.update(unapproved=True)), ('mode', lambda m: m['catalog'][1].update(mode=0o755)), ('carrier', lambda m: m['catalog'][1].update(content='0'*64)), ('payload', lambda m: m['catalog'][1]['attributes'].update({ATTR: list(b'invalid')})), ('foreignattrs', lambda m: m['catalog'][0]['attributes'].update({'user.foreign': list(b'no')})), ('aliasids', lambda m: m['catalog'][1]['attributes'].update({'user.l400.id': m['catalog'][0]['attributes']['user.l400.id']})), ('auth', lambda m: m['catalog'][1]['attributes'].update({'user.l400.auth.manifest': list(b'corrupt')})), ('libraryauth', lambda m: m['catalog'][0]['attributes'].update({'user.l400.auth.manifest': list(b'corrupt')}))]
            for label, change in mutations:
                bad, badsha = variant(package, label, change)
                op('verify', '--input', bad, '--sha256', badsha, success=False)
                op('restore', '--root', dst.root, '--input', bad, '--sha256', badsha, success=False)
                check('self-consistent '+label+' archive refuses without value disclosure or target effects', not (target_lib/'CHAR').exists())
            saved = attrs(target_lib); os.setxattr(target_lib, 'user.l400.text', b'divergent synthetic library')
            try:
                op('restore', '--root', dst.root, '--input', package, '--sha256', digest, success=False)
                check('existing library mismatch is not adopted or repaired', os.getxattr(target_lib, 'user.l400.text') == b'divergent synthetic library' and not (target_lib/'CHAR').exists())
            finally: reset(target_lib, saved)
            alias = target_lib/'ALIAS'; alias.write_bytes(b'UNIQUE'); os.setxattr(alias, 'user.l400.id', original['CHAR'][1]['user.l400.id'])
            op('restore', '--root', dst.root, '--input', package, '--sha256', digest, success=False)
            check('area ID elsewhere in catalog refuses without changing that object', alias.read_bytes() == b'UNIQUE' and not (target_lib/'CHAR').exists())
            alias.unlink()  # this fixture's own injected alias only
            pending = dst.root/'.catalog-pending/synthetic'; pending.write_bytes(b'pending')
            op('restore', '--root', dst.root, '--input', package, '--sha256', digest, success=False)
            check('pending target catalog refuses without repair', pending.read_bytes() == b'pending' and not (target_lib/'CHAR').exists()); pending.unlink()
            source_pending = src.root/'.catalog-pending/synthetic'; source_pending.write_bytes(b'pending')
            blocked = src.directory/'pending.json'; op('capture', '--root', src.root, '--area', 'AREAS/CHAR', '--output', blocked, success=False)
            check('pending source refuses without output or repair', not blocked.exists() and source_pending.read_bytes() == b'pending'); source_pending.unlink()
            for name, *_ in cases:
                check(name+' restores exact payload identity dates grants and empty private carrier', op('restore', '--root', dst.root, '--input', packages[name], '--sha256', summaries[name]['sha256']) == summaries[name] and snapshot(target_lib/name) == original[name])
            check('area component preserves independently restored queue and imports no uncaptured area', {p.name for p in target_lib.iterdir()} == {'ANCHOR', 'CHAR', 'FLAG', 'AMOUNT'} and (library/'UNSAVED').exists() and attrs(target_lib) == libattrs)
            target_file = target_lib/'CHAR'; inode = target_file.stat().st_ino
            op('restore', '--root', dst.root, '--input', package, '--sha256', digest, success=False)
            check('existing target retry refuses without inode or payload replacement', target_file.stat().st_ino == inode and snapshot(target_file) == original['CHAR'])
            op('capture', '--root', src.root, '--area', 'AREAS/CHAR', '--output', package, success=False)
            check('capture never overwrites an existing archive', hashlib.sha256(package.read_bytes()).hexdigest() == digest)
            dst.start()
            check('independent DTAQ bytes survive subsequent area restores', row(dst.call('RCVDTAQ', 'DTAQ(AREAS/ANCHOR)', 'RCVFMT(*HEX)'))['DATA_HEX'] == '00ff80')
            for name, kind, _, value in cases:
                view = row(dst.call('RTVDTAARA', 'DTAARA(AREAS/'+name+')'))
                check(name+' authenticated typed read and integrity use the restored generation', view['TYPE'] == kind and view['VALUE'] == value and bool(dst.call('CHKOBJINT', 'OBJ(AREAS/'+name+')', 'OBJTYPE(*DTAARA)')['tables']))
            check('actual C buffer/result API reads all three types exactly with canary', 'RESTORED_TYPED_C_OK' in dst.call('CALL', 'PGM(QGPL/AREAC)')['message'])
            output = dst.call('CALL', 'PGM(QGPL/AREACL)')['message']
            check('actual CL typed CHAR/LGL/DEC projection preserves exact large decimal and text', 'ORIGINAL' in output and '-9007199254740992.03' in output)
            for name, value in [('CHAR', 'UPDATED'), ('FLAG', '0'), ('AMOUNT', '42.10')]: dst.call('CHGDTAARA', 'DTAARA(AREAS/'+name+')', f'VALUE({value})')
            dst.stop(); dst.start()
            check('real private daemon restart retains updated values without replaying backup', [row(dst.call('RTVDTAARA', 'DTAARA(AREAS/'+n+')'))['VALUE'] for n in ['CHAR', 'FLAG', 'AMOUNT']] == ['UPDATED ', '0', '42.10'])
            check('source objects and all archives remain exact after restored edits', all(snapshot(library/n) == original[n] and hashlib.sha256(packages[n].read_bytes()).hexdigest() == summaries[n]['sha256'] for n, *_ in cases))
            report['result'] = 'PASS'
    except BaseException as error:
        report['error'] = repr(error)
        raise
    finally:
        if src is not None: report['source_operations'] = src.calls; report['source_log'] = src.runtime_log
        if dst is not None: report['target_operations'] = dst.calls; report['target_log'] = dst.runtime_log
        a.evidence.parent.mkdir(parents=True, exist_ok=True)
        a.evidence.write_text(json.dumps(report, indent=2) + '\n')


if __name__ == '__main__': main()
