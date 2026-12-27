"""Inside an isolated diskless client VM only. Exercise the installed OpenSSH TUI."""
from contextlib import ExitStack, contextmanager
import codecs
import errno
import fcntl
import json
import os
from pathlib import Path
import pty
import re
import select
import struct
import subprocess
import termios
import time

from test_ci_iso_boot import ScreenBuffer, visible_text

BASE = Path('/run/probe')
TARGET = '192.0.2.10'
SSH = ['/usr/bin/ssh', '-F', '/dev/null', '-o', 'BatchMode=yes', '-o', 'IdentitiesOnly=yes',
       '-o', 'StrictHostKeyChecking=yes', '-o', 'GlobalKnownHostsFile=/dev/null',
       '-o', f'UserKnownHostsFile={BASE}/known_hosts', '-o', 'ConnectTimeout=8']


def invoice_debug_value(lines):
    """Match the complete RPG variable, type and value on one display row."""
    return any(line.split() == ['WORK.NET', 'PACKED(24,2)', '37.50'] for line in lines)


def command(name, key):
    return [*SSH, '-i', str(BASE / key), '-l', name, TARGET]


class Screen:
    def __init__(self, proc, master):
        self.proc = proc
        self.master = master
        self.decoder = codecs.getincrementaldecoder('utf8')(errors='replace')
        self.state = ScreenBuffer()
        self.received_ns = None

    def see(self, label, predicate, timeout=20):
        end = time.monotonic() + timeout
        received = 0
        while time.monotonic() < end:
            if not select.select([self.master], [], [], .2)[0]:
                if self.proc.poll() is not None:
                    break
                continue
            try:
                data = os.read(self.master, 65536)
            except OSError as error:
                if error.errno != errno.EIO:
                    raise
                break
            received += len(data)
            if not data or received > 1024 * 1024:
                break
            self.received_ns = time.monotonic_ns()
            screen = visible_text(self.decoder.decode(data), self.state)
            if predicate(screen):
                return screen
        raise RuntimeError(f'{label} failed ({received} bytes, exit={self.proc.poll()}): '
                           f'{self.state.text().strip()[-1800:]}')

    def send(self, data):
        os.write(self.master, data)

    def timings(self):
        """Time the read which completes a visible state, before decoding its text."""
        samples = {"echo": [], "navigation": []}

        def measure(action, predicate, kind):
            start = time.monotonic_ns()
            self.send(action)
            self.see(kind, predicate, timeout=10)
            samples[kind].append(self.received_ns - start)

        for i in range(10):
            key = f"Z{i}Z"
            measure(key.encode(), lambda s: key in s, "echo")
            measure(b"\x7f"*3, lambda s: key not in s, "echo")
            measure(b"\x1bOP", lambda s: "F12=Return" in s and "Help" in s, "navigation")
            measure(b"\x1b[24~", lambda s: "Waimanu Linux Main Menu" in s and "F12=Return" not in s, "navigation")
        return samples

    def execute(self, request, expected):
        self.send(request.encode('ascii') + b'\r')
        output = self.see(request, lambda s: 'Command Entry' in s and 'CMD: ' + request in s and expected in s)
        self.send(b'\x1b[24~')
        self.see('return from request', lambda s: 'Waimanu Linux Main Menu' in s)
        return output


@contextmanager
def session(name, width, height):
    master, slave = pty.openpty()
    try:
        fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack('HHHH', height, width, 0, 0))
        proc = subprocess.Popen([*SSH, '-tt', '-i', str(BASE / name), '-l', name, TARGET],
                                stdin=slave, stdout=slave, stderr=slave, env=dict(os.environ, TERM='xterm'))
        try:
            screen = Screen(proc, master)
            yield screen
        finally:
            if proc.poll() is None:
                proc.kill()
            proc.wait(timeout=5)
    finally:
        os.close(master)
        os.close(slave)


def main():
    if (not BASE.is_dir() or set(os.listdir('/sys/class/net')) != {'eth0', 'lo'}
            or Path('/etc/l400/installed').exists() or Path('/dev/vda').exists()):
        raise RuntimeError('Expected isolated diskless terminal fixture')
    denied = []
    for label, user, key, args, expected in [
        ('different-key', 'opertwo', 'operone', [], 'Permission denied'),
        ('admin', 'qsecofr', 'operone', [], 'Permission denied'),
        ('no-pty', 'operone', 'operone', [], 'interactive terminal'),
        ('exec', 'operone', 'operone', ['id'], 'product terminal'),
    ]:
        result = subprocess.run([*command(user, key), *args], stdin=subprocess.DEVNULL,
                                capture_output=True, text=True, timeout=18)
        if result.returncode == 0 or expected not in result.stderr or 'uid=' in result.stdout:
            raise AssertionError(f'Unexpected {label} response: {result.stderr[:500]}')
        denied.append(label)
    print('PASS rejected', *denied)
    jobs = {}
    modes = {}
    permitted_marker = None
    granted = 'l400.clientstage=create' in Path('/proc/cmdline').read_text().split()
    with ExitStack() as stack:
        sessions = []
        for name, width, height in [('operone', 80, 24), ('opertwo', 132, 27)]:
            screen = stack.enter_context(session(name, width, height))
            sessions.append(screen)
            marker = name.upper() + '/QGPL '
            text = screen.see('operator main menu', lambda s: 'Waimanu Linux Main Menu' in s and marker in s
                              and len(s.splitlines()) >= height and len(s.splitlines()[height - 1]) == width)
            status = text.splitlines()[height - 1]
            job = re.search(marker + r'([0-9a-fA-F]{8}) ', status)
            if not job or len(status) != width or job.group(1) in jobs.values():
                raise AssertionError(f'Incorrect terminal geometry or job: {status!r}')
            jobs[name] = job.group(1)
            modes[name] = status.split()[-1]
            print(f'PASS {name} {width}x{height} {jobs[name]}')
        remote = {name: screen.timings() for name, screen in zip(jobs, sessions, strict=True)}
        for name, screen in zip(jobs, sessions):
            screen.send(b'GO ORDAPP\r')
            screen.see('order menu', lambda s: 'Work with Orders' in s and 'Enter a new order' in s
                       and 'Install the sample' not in s)
            screen.send(b'\x1b[24~')
            screen.see('back from orders', lambda s: 'Waimanu Linux Main Menu' in s)
            screen.execute(f'CRTDTAARA DTAARA(QTEMP/LOCAL) TYPE(*CHAR) LEN(7) VALUE({name.upper()})',
                           'CPF0000 Data area created')
        for name, screen in zip(jobs, sessions):
            screen.execute('RTVDTAARA DTAARA(QTEMP/LOCAL)', 'CPF0000 ' + name.upper())
            if name == 'operone' and granted:
                output = screen.execute('RTVDTAARA DTAARA(QGPL/RCBOOT)', 'CPF0000 ')
                permitted_marker = re.search(r'CPF0000 ([A-F0-9]{12})\b', output).group(1)
            else:
                screen.execute('RTVDTAARA DTAARA(QGPL/RCBOOT)', 'Data area authority insufficient')
            print('PASS QTEMP isolation and object authority', name)
            screen.send(b'L400OPS\r')
            view = screen.see('operator status', lambda s: 'Command: L400OPS' in s and 'SSH' in s
                              and 'POSTGRESQL' in s and 'CPF0000 L400OPS' in s)
            if any(key in view for key in ('ADDRESS', 'GATEWAY', 'REVISION', 'INTERFACES')):
                raise AssertionError('Privileged network details visible to regular operator')
            screen.send(b'\x1b[24~')
            screen.see('return after status', lambda s: 'Waimanu Linux Main Menu' in s)
            screen.execute('L400OPS OP(ENDSSH) CONFIRM(*YES)', 'Only interactive QSECOFR')
            screen.send(b'WRKUSRPRF\r')
            profiles = screen.see('profile authority', lambda s: 'Work with Installed Profiles' in s and 'CPF22' in s)
            if any(field in profiles for field in ('LOCAL+KEY', 'F6=Create', 'NEWOPER')):
                raise AssertionError('Operator could read protected profile state')
            screen.send(b'\x1b[24~')
            screen.see('return after profiles', lambda s: 'Waimanu Linux Main Menu' in s)
            print('PASS services visible and operator controls denied', name)
            screen.send(b'\x1bOP')
            screen.see('F1', lambda s: 'Help' in s and 'F12=Return' in s)
            screen.send(b'\x1b[24~')
            screen.see('F12', lambda s: 'Waimanu Linux Main Menu' in s and 'F12=Return' not in s)
            screen.send(b'RTVDTAARA\x1bOS')
            screen.see('F4', lambda s: '(RTVDTAARA)' in s and 'Type choices, press Enter.' in s)
            screen.send(b'\x1b[24~')
            screen.see('cancel F4', lambda s: 'Waimanu Linux Main Menu' in s)
            screen.send(b'\x1b[24~')
            screen.see('clear request', lambda s: 'RTVDTAARA' not in s)
            screen.send(b'SESSION\r')
            screen.see('SESSION', lambda s: 'Command Entry' in s and 'CPF0000 Session context' in s
                       and name.upper() + '/QGPL ' + jobs[name] in s)
            screen.send(b'\x1b[24~')
            screen.see('return', lambda s: 'Waimanu Linux Main Menu' in s)
            screen.send(b'SIGNOFF\r')
            if screen.proc.wait(timeout=12) != 0:
                raise AssertionError('Terminal did not close on signoff')
            print('PASS help, return, SESSION, signoff', name)
    print('L400-SSH-OK ' + json.dumps({'jobs': jobs, 'denied': denied, 'dimensions': ['80x24', '132x27'],
                                       'permitted_marker': permitted_marker, 'modes': modes, 'latency_ns': remote}))


if __name__ == '__main__':
    main()
