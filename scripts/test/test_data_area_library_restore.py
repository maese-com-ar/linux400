#!/usr/bin/env python3
"""Recover captured typed areas and absent library, then actual C/CL/edit/restart."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
from command_schema import command_schema
from local_runtime_fixture import PrivateRuntime
from test_data_area_component_backup import attrs, reset, row, snapshot


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--bin-dir', type=Path, required=True)
    parser.add_argument('--evidence', type=Path, required=True)
    args = parser.parse_args()
    if args.evidence.exists(): parser.error('Preserve existing evidence')
    binary = args.bin_dir.resolve()
    report = {'result': 'FAIL', 'scope': 'Original F05/F09: one captured typed area plus missing private library, explicit opt-in, own UID and synthetic data, actual native C/CL/edit/daemon restart. No DTAQ prerequisite, SAVLIB, uncaptured objects, remap, system or coordinated DB/jobs/spool/writer checkpoint, foreignUID, cross-boot migration, full/ARM64/PG/Oracle/ISO or physical powerloss acceptance.', 'checks': [], 'commands': [], 'binaries_sha256': {n: hashlib.sha256((binary/n).read_bytes()).hexdigest() for n in ['l400-runtime', 'l400-bootstrap', 'l400-dtaara-backup', 'l400cmd', 'clc', 'c400c', 'libl400.a']}}
    src = dst = None

    def check(label, ok):
        report['checks'].append({'label': label, 'status': 'PASS' if ok else 'FAIL'})
        print(('PASS ' if ok else 'FAIL ') + label, flush=True)
        if not ok: raise AssertionError(label)

    def op(*argv, success=True):
        done = subprocess.run([str(binary/'l400-dtaara-backup'), *map(str, argv)], env=src.env, capture_output=True, text=True, timeout=25)
        report['commands'].append({'arguments': list(map(str, argv)), 'exit': done.returncode, 'stdout': done.stdout, 'stderr': done.stderr})
        if (done.returncode == 0) != success: raise AssertionError(report['commands'][-1])
        return json.loads(done.stdout) if success else done.stdout + done.stderr

    def restore(root, package, digest, *, success=True, library=True):
        return op('restore', '--root', root, '--input', package, '--sha256', digest, *(['--restore-library'] if library else []), success=success)

    def variant(package, label, change):
        value = json.loads(package.read_text()); change(value)
        for entry in value['catalog']: entry['attributes'] = dict(sorted(entry['attributes'].items()))
        raw = json.dumps(value, separators=(',', ':'), ensure_ascii=False).encode()
        path = src.directory/(label+'.json'); path.write_bytes(raw); path.chmod(0o600)
        return path, hashlib.sha256(raw).hexdigest()

    try:
        with PrivateRuntime(binary) as src, PrivateRuntime(binary) as dst:
            src.call('CRTLIB', 'LIB(AREAS)'); library = src.root/'AREAS'; library.chmod(0o700)
            cases = [('CHAR', '*CHAR', '8', 'ORIGINAL'), ('FLAG', '*LGL', '1', '1'), ('AMOUNT', '*DEC', '18 2', '-9007199254740992.03')]
            for name, kind, length, value in cases:
                src.call('CRTDTAARA', f'DTAARA(AREAS/{name})', f'TYPE({kind})', f'LEN({length})', f'VALUE({value})')
            src.call('CRTDTAARA', 'DTAARA(AREAS/UNSAVED)', 'TYPE(*CHAR)', 'LEN(4)', 'VALUE(KEEP)')
            original = {name: snapshot(library/name) for name, *_ in cases}; libattrs = attrs(library)
            cl = "PGM\nDCL VAR(&C) TYPE(*CHAR) LEN(8)\nDCL VAR(&L) TYPE(*LGL) LEN(1)\nDCL VAR(&D) TYPE(*DEC) LEN(18 2)\nRTVDTAARA DTAARA(AREAS/CHAR) CLVAR(&C)\nRTVDTAARA DTAARA(AREAS/FLAG) CLVAR(&L)\nRTVDTAARA DTAARA(AREAS/AMOUNT) CLVAR(&D)\nSNDPGMMSG MSG(&C)\nSNDPGMMSG MSG(&L)\nSNDPGMMSG MSG(&D)\nENDPGM\n"
            dst.compile_member('AREACL', cl)
            c = r'''#include "L400API"
#include <stdio.h>
#include <string.h>
int main(void){const char *cmd[]={"RTVDTAARA DTAARA(AREAS/CHAR)","RTVDTAARA DTAARA(AREAS/FLAG)","RTVDTAARA DTAARA(AREAS/AMOUNT)"};const char *want[]={"ORIGINAL","1","-9007199254740992.03"};for(unsigned i=0;i<3;i++){unsigned char out[64];memset(out,0xcc,sizeof out);uint32_t n=99;if(l400_command_buffer((const unsigned char*)cmd[i],strlen(cmd[i]))||l400_result_field(0,0,4,out,63,&n)||n!=strlen(want[i])||memcmp(out,want[i],n)||out[63]!=0xcc)return 1;}puts("STANDALONE_TYPED_C_OK");return 0;}
'''
            for member, text in [('L400API', (Path(__file__).resolve().parents[2]/'libl400/include/l400_runtime.h').read_text()), ('AREAC', c)]:
                dst.call('ADDPFM', 'FILE(QGPL/CTXSRC)', f'MBR({member})', 'SRCTYPE(C)')
                rev = dst.call('L400SRC', 'OP(READ)', 'FILE(QGPL/CTXSRC)', f'MBR({member})')['tables'][0]['rows'][0][1]
                text = "'" + text.replace("'", "''") + "'"
                dst.call('L400SRC', 'OP(WRITE)', 'FILE(QGPL/CTXSRC)', f'MBR({member})', f'CONTENT({text})', f'REVISION({rev})')
            dst.call('CRTPGM', 'PGM(QGPL/AREAC)', 'SRCFILE(QGPL/CTXSRC)', 'SRCMBR(AREAC)', 'INCSRCFILE(QGPL/CTXSRC)', 'INCSRCMBR(L400API)')
            check('actual native C and typed CL consumers compiled with explicit current header', os.getxattr(dst.root/'QSYS/RTVDTAARA', 'user.l400.cmd.schema') == command_schema())
            src.stop(); packages = {}; summaries = {}
            for name, kind, *_ in cases:
                packages[name] = src.directory/(name+'.json')
                summaries[name] = op('capture', '--root', src.root, '--area', 'AREAS/'+name, '--output', packages[name])
                check(name+' captures and verifies the exact existing typed value', summaries[name]['data_type'] == kind and op('verify', '--input', packages[name], '--sha256', summaries[name]['sha256']) == summaries[name] and snapshot(library/name) == original[name])
            package = packages['CHAR']; digest = summaries['CHAR']['sha256']; target = dst.root/'AREAS'
            restore(dst.root, package, digest, success=False)
            check('live target root lease blocks opt-in before creating library', not target.exists())
            dst.stop()
            restore(dst.root, package, digest, success=False, library=False)
            check('default restore still requires independently recovered library', not target.exists())
            restore(dst.root, package, '0'*64, success=False)
            check('wrong SHA does not create a library or area', not target.exists())
            for index, mutate in enumerate([
                lambda m: m['catalog'][0].update(mode=0o755),
                lambda m: m['catalog'][0].update(uid=m['catalog'][0]['uid']+1),
                lambda m: m['catalog'][0]['attributes'].update({'user.l400.auth.manifest': list(b'bad')}),
                lambda m: m['catalog'][1]['attributes'].update({'user.l400.data_area': list(b'bad')}),
            ]):
                bad, bad_sha = variant(package, 'bad'+str(index), mutate)
                restore(dst.root, bad, bad_sha, success=False)
                check('self-consistent invalid library or area variant '+str(index)+' refuses without publication', not target.exists())
            manifest = json.loads(package.read_text())
            for index in [0, 1]:
                alias = dst.root/'ALIAS'; alias.write_bytes(b'UNIQUE')
                os.setxattr(alias, 'user.l400.id', bytes(manifest['catalog'][index]['attributes']['user.l400.id']))
                restore(dst.root, package, digest, success=False)
                check(('library' if index == 0 else 'area')+' ID elsewhere refuses and preserves alias', alias.read_bytes() == b'UNIQUE' and not target.exists()); alias.unlink()
            marker = dst.root/'.catalog-pending/synthetic'; marker.write_bytes(b'pending')
            restore(dst.root, package, digest, success=False)
            check('pending recovery refuses without repair or partial library', marker.read_bytes() == b'pending' and not target.exists()); marker.unlink()
            for name, *_ in cases:
                root = src.directory/('independent-'+name); root.mkdir(mode=0o700)
                check(name+' independently recovers exact private library and only its captured area', restore(root, packages[name], summaries[name]['sha256']) == summaries[name] and {p.name for p in (root/'AREAS').iterdir()} == {name} and attrs(root/'AREAS') == libattrs and snapshot(root/'AREAS'/name) == original[name])
            def qsys(m):
                m['area'] = 'QSYS/CHAR'; m['catalog'][0]['path'] = 'QSYS'; m['catalog'][1]['path'] = 'QSYS/CHAR'
            bad, bad_sha = variant(package, 'qsys', qsys)
            check('captured QSYS reference remains structurally verifiable', op('verify', '--input', bad, '--sha256', bad_sha)['area'] == 'QSYS/CHAR')
            root = src.directory/'no-qsys'; root.mkdir(mode=0o700)
            restore(root, bad, bad_sha, success=False)
            check('missing QSYS is never recreated by the optional shell recovery', not (root/'QSYS').exists())
            check('single opted-in publication exposes exact library and CHAR only', restore(dst.root, package, digest) == summaries['CHAR'] and attrs(target) == libattrs and {p.name for p in target.iterdir()} == {'CHAR'} and snapshot(target/'CHAR') == original['CHAR'])
            saved = attrs(target); os.setxattr(target, 'user.l400.text', b'divergent')
            restore(dst.root, packages['FLAG'], summaries['FLAG']['sha256'], success=False)
            check('existing mismatched library is not adopted or repaired by opt-in', os.getxattr(target, 'user.l400.text') == b'divergent' and not (target/'FLAG').exists()); reset(target, saved)
            for name in ['FLAG', 'AMOUNT']:
                check(name+' composes with exact existing library without changing its metadata', restore(dst.root, packages[name], summaries[name]['sha256'], library=name != 'FLAG') == summaries[name] and snapshot(target/name) == original[name] and attrs(target) == libattrs)
            inode = (target/'CHAR').stat().st_ino
            restore(dst.root, package, digest, success=False)
            check('retry cannot replace the existing area inode or payload', (target/'CHAR').stat().st_ino == inode and snapshot(target/'CHAR') == original['CHAR'])
            check('uncaptured source objects and unrelated target programs stay outside recovery', {p.name for p in target.iterdir()} == {'CHAR', 'FLAG', 'AMOUNT'} and (library/'UNSAVED').exists() and (dst.root/'QGPL/AREAC').exists())
            dst.start()
            for name, kind, _, value in cases:
                view = row(dst.call('RTVDTAARA', 'DTAARA(AREAS/'+name+')'))
                check(name+' authenticated read and integrity consume recovered value', view['TYPE'] == kind and view['VALUE'] == value and bool(dst.call('CHKOBJINT', 'OBJ(AREAS/'+name+')', 'OBJTYPE(*DTAARA)')['tables']))
            check('actual C result buffer reads three types exactly with canary', 'STANDALONE_TYPED_C_OK' in dst.call('CALL', 'PGM(QGPL/AREAC)')['message'])
            message = dst.call('CALL', 'PGM(QGPL/AREACL)')['message']
            check('actual CL projection preserves CHAR LGL and DEC greater than 2^53', 'ORIGINAL' in message and '-9007199254740992.03' in message)
            for name, value in [('CHAR', 'UPDATED'), ('FLAG', '0'), ('AMOUNT', '42.10')]: dst.call('CHGDTAARA', 'DTAARA(AREAS/'+name+')', f'VALUE({value})')
            dst.stop(); dst.start()
            check('private daemon restart retains edited values without replaying backup', [row(dst.call('RTVDTAARA', 'DTAARA(AREAS/'+n+')'))['VALUE'] for n in ['CHAR', 'FLAG', 'AMOUNT']] == ['UPDATED ', '0', '42.10'])
            check('original values archives and library attributes remain unchanged', all(snapshot(library/n) == original[n] and hashlib.sha256(packages[n].read_bytes()).hexdigest() == summaries[n]['sha256'] for n, *_ in cases) and attrs(library) == libattrs)
            report['result'] = 'PASS'
    except BaseException as error:
        report['error'] = repr(error); raise
    finally:
        if src is not None: report['source_operations'] = src.calls; report['source_log'] = src.runtime_log
        if dst is not None: report['target_operations'] = dst.calls; report['target_log'] = dst.runtime_log
        args.evidence.parent.mkdir(parents=True, exist_ok=True); args.evidence.write_text(json.dumps(report, indent=2)+'\n')


if __name__ == '__main__': main()
