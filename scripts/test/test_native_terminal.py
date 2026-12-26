#!/usr/bin/env python3
"""Observe the real TUI executable on a new zero-size controlling PTY."""
import argparse
import fcntl
import hashlib
import json
import os
from pathlib import Path
import pty
import select
import struct
import subprocess
import tempfile
import termios
import time
from test_ci_iso_boot import stage_visible, visible_text


def observe(binary, evidence):
    master, slave = pty.openpty()
    process = None
    serial = b''
    fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack('HHHH', 0, 0, 0, 0))
    with tempfile.TemporaryDirectory(prefix='l400-terminal-') as folder:
        env = dict(os.environ)
        for key in ['L400_RUNTIME_SOCKET', 'L400_RUNTIME_FD', 'L400_TUI_ACTIVE']:
            env.pop(key, None)
        env.update(TERM='vt100', L400_ROOT=folder+'/root', L400_RUN_DIR=folder+'/run', L400_SPOOL_DIR=folder+'/spool')
        def controlling_terminal():
            os.setsid()
            fcntl.ioctl(0, termios.TIOCSCTTY, 0)
        try:
            process = subprocess.Popen([str(binary.resolve())], stdin=slave, stdout=slave,
                stderr=slave, env=env, preexec_fn=controlling_terminal)

            def capture(condition):
                nonlocal serial
                deadline = time.monotonic() + 5
                while True:
                    text = serial.decode('utf8', errors='replace')
                    if (condition(text) or time.monotonic() >= deadline
                            or process.poll() is not None):
                        return text
                    if select.select([master], [], [], .1)[0]:
                        serial += os.read(master, 65536)
                    if len(serial) > 1024 * 1024:
                        raise RuntimeError('PTY evidence exceeds bound')

            def split_key(suffix, condition):
                # Reproduce ESC arriving separately from its suffix over serial.
                if process.poll() is None:
                    os.write(master, b'\x1b')
                    time.sleep(.023)
                    os.write(master, suffix)
                return visible_text(capture(lambda data: condition(visible_text(data))))

            def program_edited(screen):
                return any('Program/procedure' in line and '*NONEZ4' in line
                           for line in screen.splitlines())

            def help_visible(screen):
                return (screen.strip().startswith('Help\n')
                        and 'Use your assigned user profile' in screen
                        and 'F12=Return' in screen and '*NONEZ4' not in screen)

            def form_restored(screen):
                return (screen.strip().startswith('Waimanu Linux Sign On\n') and program_edited(screen)
                        and 'F12=Return' not in screen)

            text = capture(lambda screen: stage_visible(screen, 'sign-on'))
            size = struct.unpack('HHHH', fcntl.ioctl(slave, termios.TIOCGWINSZ, b'\0'*8))[:2]
            # Down then Tab must reach Program/procedure. No authentication.
            moved = split_key(b'[B\tZ4', program_edited)
            help_screen = split_key(b'OP', help_visible)
            returned = split_key(b'[24~', form_restored)
            escaped = False
            if process.poll() is None:
                os.write(master, b'\x1b')
                try:
                    escaped = process.wait(timeout=5) == 0
                except subprocess.TimeoutExpired:
                    pass
            result = {
                'binary_sha256': hashlib.sha256(binary.read_bytes()).hexdigest(),
                'initial_size': [0, 0], 'observed_size': size,
                'actual_sign_on': stage_visible(text, 'sign-on'),
                'split_down': program_edited(moved), 'split_f1': help_visible(help_screen),
                'split_f12': form_restored(returned), 'escape_exits': escaped,
                'screen': visible_text(text), 'moved': moved, 'help': help_screen,
                'returned': returned,
                'scope': 'TUI and keyboard on a zero-size PTY. No authentication or installation.',
            }
            evidence.parent.mkdir(parents=True, exist_ok=True)
            evidence.write_text(json.dumps(result,indent=2)+'\n')
            return result
        finally:
            if process is not None and process.poll() is None:
                process.terminate()
                process.wait(timeout=5)
            os.close(master)
            os.close(slave)


if __name__ == '__main__':
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--binary',type=Path,default=Path('target/debug/os400-tui'))
    parser.add_argument('--evidence',type=Path,required=True)
    args=parser.parse_args()
    result=observe(args.binary,args.evidence)
    if result['observed_size'] != (24, 80) or not all(
            result[k] for k in ('actual_sign_on', 'split_down', 'split_f1', 'split_f12', 'escape_exits')):
        raise SystemExit(f'Native PTY check failed. See {args.evidence}')
    print('PASS real TUI Sign On, split Down/F1/F12 and Escape on zero-size PTY')
