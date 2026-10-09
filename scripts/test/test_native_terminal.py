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
            deadline = time.monotonic()+5
            while time.monotonic() < deadline and not stage_visible(serial.decode('utf8', errors='replace'), 'sign-on'):
                if select.select([master], [], [], .1)[0]:
                    serial += os.read(master, 65536)
                if len(serial)>1024*1024:
                    raise RuntimeError('PTY evidence exceeds bound')
                if process.poll() is not None:
                    break
            size = struct.unpack('HHHH', fcntl.ioctl(slave, termios.TIOCGWINSZ, b'\0'*8))[:2]
            text = serial.decode('utf8', errors='replace')
            result = {'binary_sha256':hashlib.sha256(binary.read_bytes()).hexdigest(),
                      'initial_size':[0,0], 'observed_size':size,
                      'actual_sign_on':stage_visible(text,'sign-on'),
                      'screen':visible_text(text), 'scope':'actual TUI zero-size PTY; no authentication/ISO/install/full claim'}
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
    assert result['actual_sign_on'] and result['observed_size']==(24,80), result
    print('PASS real TUI Sign On on originally zero-size controlling PTY')
