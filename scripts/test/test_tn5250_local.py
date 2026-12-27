#!/usr/bin/env python3
"""Exercise Linux/400 with a trusted local tn5250 binary and a fresh private runtime."""
import argparse
from contextlib import contextmanager, suppress
import hashlib
import json
import os
from pathlib import Path
import pty
import re
import signal
import subprocess
import sys
import termios

from command_schema import stale_command_schema
from local_runtime_fixture import PrivateRuntime
from runtime_evidence import new_report, write_report
from terminal_client import Screen

ROOT = Path(__file__).resolve().parents[2]
LAUNCHER = ROOT / 'scripts/dev/tn5250_local.py'
MAIN = 'Waimanu Linux Main Menu'
F1, F4, F10, F11, F12 = b'\x1bOP', b'\x1bOS', b'\x1b[21~', b'\x1b[23~', b'\x1b[24~'


def digest(path):
    with path.open('rb') as data:
        return hashlib.file_digest(data, 'sha256').hexdigest()


@contextmanager
def device(rt, terminal, client, wide):
    master, slave = pty.openpty()
    command = [sys.executable, '-IB', LAUNCHER, '--socket', rt.endpoint, '--client', client, '--terminal', terminal]
    columns, rows = (132, 27) if wide else (80, 24)
    if wide:
        command.append('--wide')
    try:
        termios.tcsetwinsize(slave, (rows+1, columns))
        with subprocess.Popen(command, stdin=slave, stdout=slave, stderr=slave, start_new_session=True,
                              env=dict(PATH=os.defpath, HOME=str(rt.directory), TERM='xterm')) as child:
            try:
                screen = Screen(child, master)
                profile = rt.session.info['profile']
                identity = re.compile(re.escape(profile)+r'/QGPL ([0-9a-f]{8}) .* DEV\s*$')

                def started(text):
                    lines = text.splitlines()
                    return MAIN in text and len(lines) >= rows and identity.search(lines[rows-1])
                text = screen.see('authenticated main menu', started)
                yield screen, started(text).group(1)
            finally:
                if child.poll() is None:
                    with suppress(ProcessLookupError):
                        os.killpg(child.pid, signal.SIGTERM)
                    try:
                        child.wait(timeout=5)
                    except subprocess.TimeoutExpired:
                        with suppress(ProcessLookupError):
                            os.killpg(child.pid, signal.SIGKILL)
                        child.wait(timeout=5)
    finally:
        os.close(master)
        os.close(slave)


def press(screen, keys, *labels):
    screen.send(keys)
    return screen.see(str(labels), lambda s: all(label in s for label in labels))


def exercise(rt, terminal, client, wide, report):
    row = dict(columns=132 if wide else 80, rows=27 if wide else 24, checks=[])
    report['sessions'].append(row)
    checks = row['checks']
    library = f"TN{row['columns']}"
    with device(rt, terminal, client, wide) as (screen, job):
        row['job'] = job
        press(screen, b'WRKACTJOB\r', 'Work with Active Jobs', '3=Hold')
        press(screen, F12, MAIN)
        checks.append('Active job view and return')
        basic = press(screen, b'SBMJOB' + F4, '(SBMJOB)', 'F10=Additional', 'F11=Keywords')
        if 'TIMEZONE' in basic:
            raise AssertionError('Additional field on basic prompt')
        press(screen, F10, 'F10=Basic')
        press(screen, F11, 'F11=Labels', 'TIMEZONE')
        press(screen, F12, MAIN, '===> SBMJOB')
        screen.send(F12)
        screen.see('clear selection', lambda s: MAIN in s and 'SBMJOB' not in s)
        checks.append('Additional parameters, keyword labels, cancellation and clear')
        press(screen, b'CRTLIB' + F4, 'Create library (CRTLIB)')
        press(screen, b'\r', 'CPF0001', 'LIB')
        press(screen, F1, 'CPF0001', 'Cause:', 'Recovery:', 'F12=Return')
        press(screen, F12, 'Create library (CRTLIB)', 'CPF0001')
        checks.append('Required input, help and return')
        press(screen, library.encode()+b'\tDemo\r', 'Library created', library)
        if not (rt.root/library).is_dir():
            raise AssertionError('Missing catalog publication')
        press(screen, F12, MAIN)
        press(screen, b'\x1b[20~', '===> CRTLIB LIB('+library+')', 'TEXT(Demo)')
        screen.send(F12)
        screen.see('clear recalled command', lambda s: MAIN in s and 'CRTLIB' not in s)
        checks.append('Two modified fields, catalog publication and full command recall')
        view = press(screen, b'WRKLIB\r', 'Work with Libraries', 'Opt', library, 'Bottom')
        lines = view.splitlines()
        first, = [i+1 for i, line in enumerate(lines) if line.strip().startswith('Opt ') and 'Library' in line]
        selected, = [i for i, line in enumerate(lines) if line.strip() == library]
        if selected < first:
            raise AssertionError('Library outside the subfile')
        press(screen, b'\t'*(selected-first)+b'5\r', 'Display Object Detail', library, '*LIB')
        press(screen, F12, 'Work with Libraries', library)
        press(screen, F12, MAIN)
        checks.append('Tab to a visible library and open option 5 for that object')
        for keys in [f"WRKLIB LIB('{library}*')\r".encode(), b'\x1b[15~']:
            required = library
            if keys.startswith(b'\x1b'):
                required += 'MORE'
                rt.call('CRTLIB', f'LIB({required})')
            view = press(screen, keys, 'Work with Libraries', 'Opt', required, 'Bottom')
            if any(line.strip() in ('QSYS', 'QGPL') for line in view.splitlines()):
                raise AssertionError('WRKLIB displayed a row outside the requested selection')
        press(screen, F12, MAIN)
        checks.append('Explicit library selection on entry and refresh')
        with stale_command_schema(rt.root/'QSYS/CRTLIB', b'0'):
            press(screen, b'CRTLIB LIB(REFUSED)\r', 'CPF2204', 'CRTLIB')
            if (rt.root/'REFUSED').exists():
                raise AssertionError('A changed command reached the catalog')
        press(screen, F12, MAIN)
        checks.append('Changed authority boundary rechecked on the live job')
        key = 'T'+job.upper()[:6]
        screen.execute(f'CRTDTAARA DTAARA(QTEMP/TN) TYPE(*CHAR) LEN(8) VALUE({key})', 'CPF0000')
        screen.execute('RTVDTAARA DTAARA(QTEMP/TN)', key)
        with device(rt, terminal, client, not wide) as (peer, other):
            row['peer_job'] = other
            if other == job or key in peer.execute('RTVDTAARA DTAARA(QTEMP/TN)', 'CPF0001'):
                raise AssertionError('A second terminal inherited private data')
            # Simulate loss of a client before SIGNOFF. Never reconnect its job.
            children = Path(f'/proc/{peer.proc.pid}/task/{peer.proc.pid}/children').read_text().split()
            clients = [int(p) for p in children if Path(f'/proc/{p}/exe').resolve() == client]
            if len(clients) != 1:
                raise AssertionError('Expected exactly one private display process')
            os.kill(clients[0], signal.SIGTERM)
            if peer.proc.wait(timeout=12) == 0:
                raise AssertionError('Lost client reported a clean signoff')
        screen.execute('RTVDTAARA DTAARA(QTEMP/TN)', key)
        checks.append('Second job isolated, client lost, original job unchanged')
        screen.send(b'SIGNOFF\r')
        if screen.proc.wait(timeout=12) != 0:
            raise AssertionError('Signoff failed')
        checks.append('Orderly signoff')
    with device(rt, terminal, client, wide) as (screen, reopened):
        row['reopened_job'] = reopened
        if reopened in (job, other) or key in screen.execute('RTVDTAARA DTAARA(QTEMP/TN)', 'CPF0001'):
            raise AssertionError('Reopened terminal reused earlier job state')
        screen.send(b'\x1bOR')
        if screen.proc.wait(timeout=12) != 0:
            raise AssertionError('F3 signoff failed')
        checks.append('Reopen with a new job and F3 signoff')


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--bin-dir', type=Path, required=True)
    parser.add_argument('--client', type=Path, required=True)
    parser.add_argument('--evidence', type=new_report, required=True)
    args = parser.parse_args()
    if os.getuid() < 1000 or os.getuid() != os.geteuid() or os.path.lexists('/etc/l400/installed'):
        parser.error('Run as an ordinary development account')
    client = args.client.resolve(strict=True)
    bins = args.bin_dir.resolve(strict=True)
    terminal = bins / 'examples/block_terminal'
    inputs = (client, terminal, bins/'l400-bootstrap', bins/'l400-runtime', LAUNCHER,
              LAUNCHER.with_name('tn5250_protocol.py'), Path(__file__))
    version = subprocess.run([client, '-version'], check=True, stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
                             text=True, timeout=10).stdout.splitlines()[0]
    report = dict(scope='Local client with private development jobs only', status='failed', client=version,
                  sha256={path.name: digest(path) for path in inputs}, sessions=[])
    try:
        with PrivateRuntime(bins, require_command_catalog=True) as rt:
            for wide in (False, True):
                exercise(rt, terminal, client, wide, report)
        if report['sha256'] != {path.name: digest(path) for path in inputs}:
            raise AssertionError('Inputs changed during client exercise')
        if len({entry[k] for entry in report['sessions'] for k in ('job','peer_job','reopened_job')}) != 6:
            raise AssertionError('Terminal jobs were not distinct')
        report['status'] = 'passed'
    finally:
        write_report(args.evidence, report)
    print(json.dumps(dict(client=version, checks=sum(len(entry['checks']) for entry in report['sessions']))))


if __name__ == '__main__':
    main()
