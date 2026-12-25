#!/usr/bin/env python3
"""Own-UID cold message checkpoint binds live MSGF definitions and restored catalog."""
import argparse
import copy
import hashlib
import json
import os
from pathlib import Path
import subprocess
from local_runtime_fixture import PrivateRuntime


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def private_write(path, data):
    fd = os.open(path, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600)
    with os.fdopen(fd, 'wb') as stream:
        stream.write(data)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--bin-dir', type=Path, required=True)
    parser.add_argument('--evidence', type=Path, required=True)
    args = parser.parse_args()
    if args.evidence.exists():
        parser.error('Preserve existing evidence')
    b = args.bin_dir.resolve()
    report = {'result': 'FAIL', 'scope': 'Synthetic private same-UID actual CLI/C/CL/runtime MSGF1/2/3, live definition capture/standalone verification/fresh message restore against independently restored exact catalog/retry/restart. Retired receipts intentionally carry no source; no all-MSGF export, automatic catalog restoration, whole-system/PG coordination, remapping, foreignUID/full/ARM64/installedISO/Oracle acceptance.', 'checks': [], 'operations': [], 'binaries_sha256': {n: digest(b/n) for n in ['l400-runtime', 'l400-message-backup', 'l400cmd', 'c400c', 'clc', 'libl400.a']}}
    rt = None

    def check(label, ok):
        report['checks'].append({'label': label, 'status': 'PASS' if ok else 'FAIL'})
        print(('PASS ' if ok else 'FAIL ') + label, flush=True)
        if not ok:
            raise AssertionError(label)

    def rows(response):
        t = response['tables'][0]
        return [dict(zip(t['columns'], values)) for values in t['rows']]

    try:
        with PrivateRuntime(b) as rt:
            def cli(operation, *fields, success=True):
                cmd = [str(b/'l400-message-backup'), operation, *map(str, fields)]
                p = subprocess.run(cmd, env=dict(rt.env, L400_ROOT='/not-selected', L400_USER_PROFILE='FORGED'), capture_output=True, text=True, timeout=20)
                report['operations'].append({'argv': cmd, 'exit': p.returncode, 'stdout': p.stdout, 'stderr': p.stderr})
                if (p.returncode == 0) != success:
                    raise AssertionError(report['operations'][-1])
                return json.loads(p.stdout) if success else p

            def capture(path, success=True):
                return cli('capture', '--root', rt.root, '--output', path, success=success)

            def restore(path, sha, success=True):
                return cli('restore', '--root', rt.root, '--input', path, '--sha256', sha, success=success)

            call = rt.call
            call('CRTMSGQ', 'MSGQ(QGPL/BACKQ)')
            for n in ['LEGACY', 'VARIABLE', 'CURRENT', 'UNUSED', 'ONLYOLD']:
                call('CRTMSGF', f'MSGF(QGPL/{n})')
            for n in ['CURRENT', 'ONLYOLD']:
                call('ADDMSGD', f'MSGF(QGPL/{n})', 'MSGID(APP0001)', 'MSGTYPE(*DIAG)', "MSG('Current {1}')", 'PARMS(1)', 'SEV(40)')
            rt.stop()
            raw1 = b'{ "version":1, "definitions":[{"id":"APP0001","kind":"*INFO","text":"Legacy body"}] }'
            raw2 = b'{"version":2,"definitions":[{"id":"APP0001","kind":"*INQ","text":"Variable {1}","parameters":1}]}'
            os.setxattr(rt.root/'QGPL/LEGACY', 'user.l400.message_file', raw1)
            os.setxattr(rt.root/'QGPL/VARIABLE', 'user.l400.message_file', raw2)
            rt.start()
            def send(n, key, arg=None):
                return rows(call('SNDPGMMSG', 'TOMSGQ(QGPL/BACKQ)', f'MSGF(QGPL/{n})', 'MSGID(APP0001)', f'KEY({key})', *([f"ARG1('{arg}')"] if arg is not None else [])))[0]['NUMBER']
            numbers = [send('LEGACY', 'legacy'), send('VARIABLE', 'variable', 'José'), send('CURRENT', 'current', '東京')]
            old = send('ONLYOLD', 'removed', 'retired')
            call('L400ACKMSG', 'MSGQ(QGPL/BACKQ)', f'MSGKEY({old})', 'KEY(ack)')
            call('L400DLTMSG', 'MSGQ(QGPL/BACKQ)', f'MSGKEY({old})', 'KEY(remove)')
            rt.compile_member('BACKCL', "PGM\nSNDPGMMSG TOMSGQ(QGPL/BACKQ) MSGF(QGPL/VARIABLE) MSGID(APP0001) ARG1(CL) KEY(cl-defined)\nENDPGM\n")
            call('CALL', 'PGM(QGPL/BACKCL)')
            code = '#include <string.h>\nextern unsigned int l400_command_buffer(const unsigned char *,unsigned int);\nint main(void){const char *s="SNDPGMMSG TOMSGQ(QGPL/BACKQ) MSGF(QGPL/CURRENT) MSGID(APP0001) ARG1(C) KEY(c-defined)";return l400_command_buffer((const unsigned char*)s,(unsigned int)strlen(s))?10:0;}\n'
            rt.compile_member('BACKC', code, 'C'); call('CALL', 'PGM(QGPL/BACKC)')
            check('actual CLI/C/CL sends retain live definition provenance and UTF8 values', len(json.loads((rt.root/'.messages/state.json').read_text())['inquiries']) == 5)
            output = rt.directory/'messages.json'
            check('live root still blocks capture before publication', capture(output, False).returncode != 0 and not output.exists())
            rt.stop()
            (rt.root/'QGPL/ONLYOLD').rename(rt.directory/'retired-only-msgf')
            state = (rt.root/'.messages/state.json').read_bytes()
            originals = {n: {k: os.getxattr(rt.root/f'QGPL/{n}', k) for k in os.listxattr(rt.root/f'QGPL/{n}')} for n in ['LEGACY', 'VARIABLE', 'CURRENT']}
            saved = capture(output); sha = digest(output); package = json.loads(output.read_text())
            check('format2 reports complete live definition scope and three MSGFs', saved['archive_format'] == 2 and saved['definition_files'] == 3 and saved['definition_coverage'] == 'complete-live')
            check('retired-only and unreferenced files are not invented as live dependencies', {c['path'] for c in package['catalog'] if c['attributes'].get('user.l400.objtype') == list(b'*MSGF')} == {'QGPL/LEGACY', 'QGPL/VARIABLE', 'QGPL/CURRENT'})
            for n, attrs in originals.items():
                c = next(c for c in package['catalog'] if c['path'] == f'QGPL/{n}')
                check('exact raw metadata/version/whitespace captured: ' + n, c['attributes'] == {k: list(v) for k, v in attrs.items()} and c['content'] == hashlib.sha256(b'').hexdigest())
            check('capture leaves state9 and all source MSGFs unchanged', state == (rt.root/'.messages/state.json').read_bytes() and all(os.getxattr(rt.root/f'QGPL/{n}', 'user.l400.message_file') == a['user.l400.message_file'] for n, a in originals.items()))
            check('summary contains no message template or expanded payload', 'Current' not in json.dumps(saved) and '東京' not in json.dumps(saved))
            check('standalone verify agrees with exact package summary', cli('verify', '--input', output, '--sha256', sha) == saved)
            check('wrong reviewed hash is rejected', cli('verify', '--input', output, '--sha256', '0'*64, success=False).returncode != 0)
            for case in ['omit', 'duplicate', 'payload', 'template', 'severity', 'carrier', 'type', 'format']:
                changed = copy.deepcopy(package); entries = changed['catalog']; index = next(i for i, c in enumerate(entries) if c['path'] == 'QGPL/CURRENT'); entry = entries[index]
                if case == 'omit': entries.pop(index)
                elif case == 'duplicate': duplicate = copy.deepcopy(entry); duplicate['path'] = 'QGPL/DUP'; entries.append(duplicate)
                elif case == 'payload': entry['attributes']['user.l400.message_file'] = list(b'broken')
                elif case in ['template', 'severity']:
                    payload = json.loads(bytes(entry['attributes']['user.l400.message_file']))
                    payload['definitions'][0]['text' if case == 'template' else 'severity'] = 'Changed {1}' if case == 'template' else 41
                    entry['attributes']['user.l400.message_file'] = list(json.dumps(payload).encode())
                elif case == 'carrier': entry['content'] = hashlib.sha256(b'bad').hexdigest()
                elif case == 'type': entry['attributes']['user.l400.objtype'] = list(b'*MSGQ')
                else: changed['format'] = 3
                bad = rt.directory/f'bad-{case}.json'; private_write(bad, json.dumps(changed).encode())
                check('reviewed digest cannot hide package inconsistency: ' + case, cli('verify', '--input', bad, '--sha256', digest(bad), success=False).returncode != 0)
            current = rt.root/'QGPL/CURRENT'; raw = originals['CURRENT']['user.l400.message_file']
            os.setxattr(current, 'user.l400.message_file', raw.replace(b'Current', b'Changed'))
            blocked = rt.directory/'blocked.json'
            check('definition drift blocks capture without repair or output', capture(blocked, False).returncode != 0 and not blocked.exists() and os.getxattr(current, 'user.l400.message_file') == raw.replace(b'Current', b'Changed'))
            os.setxattr(current, 'user.l400.message_file', raw)
            alias = rt.directory/'hardlink'; os.link(current, alias)
            check('hardlinked MSGF carrier blocks capture', capture(blocked, False).returncode != 0 and not blocked.exists()); alias.unlink()
            original_component = rt.directory/'preserved-messages'; (rt.root/'.messages').rename(original_component)
            missing = rt.directory/'preserved-current'; current.rename(missing)
            check('fresh restore rejects missing referenced MSGF without creating component', restore(output, sha, False).returncode != 0 and not (rt.root/'.messages').exists())
            missing.rename(current)
            os.setxattr(current, 'user.l400.message_file', raw.replace(b'Current', b'Changed'))
            check('fresh restore rejects altered definition and preserves source', restore(output, sha, False).returncode != 0 and not (rt.root/'.messages').exists() and os.getxattr(current, 'user.l400.message_file') != raw)
            os.setxattr(current, 'user.l400.message_file', raw)
            os.setxattr(current, 'user.l400.id', b'f'*32)
            check('replacement MSGF ID cannot adopt old provenance', restore(output, sha, False).returncode != 0 and not (rt.root/'.messages').exists())
            os.setxattr(current, 'user.l400.id', originals['CURRENT']['user.l400.id'])
            check('exact independently restored catalog admits fresh component', restore(output, sha) == saved and (rt.root/'.messages/state.json').read_bytes() == state)
            check('quarantined original message bytes remain intact', (original_component/'state.json').read_bytes() == state)
            rt.start()
            for n, key, arg, number in [('LEGACY', 'legacy', None, numbers[0]), ('VARIABLE', 'variable', 'José', numbers[1]), ('CURRENT', 'current', '東京', numbers[2])]:
                check('after restore definition retry returns original number: ' + n, send(n, key, arg) == number)
            call('CALL', 'PGM(QGPL/BACKCL)'); call('CALL', 'PGM(QGPL/BACKC)')
            check('compiled C/CL retry preserves five live records without replay', len(json.loads((rt.root/'.messages/state.json').read_text())['inquiries']) == 5)
            new = send('CURRENT', 'after-restore', 'new')
            check('new submission resumes saved allocator', int(new) == json.loads(state)['next_number'])
            rt.stop(); rt.start()
            check('actual restart retains definition-backed text and severity', rows(call('DSPMSG', 'MSGQ(QGPL/BACKQ)', f'MSGKEY({new})'))[0]['TEXT'] == 'Current new' and rows(call('DSPMSG', 'MSGQ(QGPL/BACKQ)', f'MSGKEY({new})'))[0]['SEV'] == '40')
            rt.stop()
            legacy = copy.deepcopy(package); legacy['format'] = 1; legacy['catalog'] = [c for c in legacy['catalog'] if c['attributes'].get('user.l400.objtype') != list(b'*MSGF')]
            path = rt.directory/'legacy.json'; private_write(path, json.dumps(legacy).encode())
            old_summary = cli('verify', '--input', path, '--sha256', digest(path))
            check('legacy format1 remains readable and explicitly untracked', old_summary['archive_format'] == 1 and old_summary['definition_files'] == 0 and old_summary['definition_coverage'] == 'legacy-untracked')
            check('all three raw MSGF formats remain unmodified after full circuit', all(os.getxattr(rt.root/f'QGPL/{n}', 'user.l400.message_file') == a['user.l400.message_file'] for n, a in originals.items()))
            report['result'] = 'PASS'
    finally:
        if rt:
            report['commands'] = rt.calls; report['runtime_log'] = rt.runtime_log
        args.evidence.parent.mkdir(parents=True, exist_ok=True)
        args.evidence.write_text(json.dumps(report, indent=2)+'\n')


if __name__ == '__main__':
    main()
