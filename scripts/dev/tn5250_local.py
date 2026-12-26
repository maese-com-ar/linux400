#!/usr/bin/env python3
"""Run one local TN5250 client with an unprivileged development job on Linux."""
import argparse
from contextlib import contextmanager
import json
import os
from pathlib import Path
import socket
import stat
import subprocess
import sys
import tempfile
import termios

sys.path.insert(0, str(Path(__file__).resolve().parent))
from tn5250_protocol import Device, Field, MODELS, Panel, ProtocolError, require


def local_socket(endpoint):
    # Never attach a development device to an installed or shared runtime.
    uid = os.getuid()
    if uid < 1000 or uid != os.geteuid() or os.getgid() != os.getegid() or os.path.lexists('/etc/l400/installed'):
        raise PermissionError('Use an unprivileged Linux/400 development account')
    private = endpoint.parent.stat()
    target = endpoint.lstat()
    if (endpoint != endpoint.resolve(strict=True) or private.st_uid != uid
            or private.st_mode & 0o077 or not stat.S_ISSOCK(target.st_mode) or target.st_uid != uid):
        raise PermissionError('Select a private development socket owned by this user')


def verify_peer(channel, child):
    """Match the connecting socket, including both ports, to the client we launched."""
    client, source = channel.getpeername()
    host, dest = channel.getsockname()
    require(client == host == '127.0.0.1' and child.poll() is None)
    proc = Path('/proc') / str(child.pid)
    connections = [entry.split() for entry in (proc/'net/tcp').read_text().splitlines()[1:]]
    peers = [entry[9] for entry in connections
             if entry[1:4] == [f'0100007F:{source:04X}', f'0100007F:{dest:04X}', '01']
             and entry[7] == str(os.getuid()) and entry[9].isdigit() and entry[9] != '0']
    require(len(peers) == 1)
    for fd in (proc/'fd').iterdir():
        try:
            if os.readlink(fd) == f'socket:[{peers[0]}]' and child.poll() is None:
                return
        except FileNotFoundError:
            continue
    raise ProtocolError('The connecting socket does not belong to the launched client')


def stop(child):
    try:
        child.wait(timeout=2)
    except subprocess.TimeoutExpired:
        child.terminate()
        try:
            child.wait(timeout=2)
        except subprocess.TimeoutExpired:
            child.kill()
            child.wait()


@contextmanager
def display(binary, size, home, tty, environment):
    with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as listener:
        listener.bind(('127.0.0.1', 0))
        listener.listen(1)
        listener.settimeout(10)
        address = f'127.0.0.1:{listener.getsockname()[1]}'
        with subprocess.Popen([binary, 'env.TERM='+MODELS[size].decode('ascii'), 'map=37', address],
                              stdin=tty, stdout=tty, stderr=tty, cwd=home, env=environment) as client:
            try:
                connection, _ = listener.accept()
                listener.close()
                with connection:
                    verify_peer(connection, client)
                    device = Device(connection)
                    device.negotiate(size)
                    yield device
            finally:
                stop(client)


def serve(device, executable, endpoint, size, environment):
    env = dict(environment, L400_REQUIRE_RUNTIME='1', L400_RUNTIME_SOCKET=str(endpoint))
    with subprocess.Popen([executable, str(size[0])], stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                          env=env, cwd=env['HOME']) as job:
        try:
            while True:
                frame = job.stdout.readline(65536)
                if not frame:
                    if job.wait(timeout=5) != 0:
                        raise ProtocolError('The Linux/400 terminal stopped unexpectedly')
                    return
                require(len(frame) < 65536 and frame.endswith(b'\n'))
                data = json.loads(frame)
                panel = Panel(size, data['lines'], [Field(*values) for values in data['fields']])
                action = device.exchange(panel)
                job.stdin.write(json.dumps(action).encode('ascii')+b'\n')
                job.stdin.flush()
        finally:
            job.stdin.close()
            stop(job)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--socket', type=Path, required=True)
    parser.add_argument('--client', required=True, type=Path, help='Path to the trusted tn5250 executable')
    parser.add_argument('--terminal', required=True, type=Path, help='Path to the Linux/400 block_terminal example')
    parser.add_argument('--wide', action='store_true')
    args = parser.parse_args()
    local_socket(args.socket)
    terminal = args.terminal.resolve(strict=True)
    client = args.client.resolve(strict=True)
    size = (132, 27) if args.wide else (80, 24)
    tty = sys.stdin.fileno()
    if (not os.isatty(tty) or os.get_terminal_size(tty).columns < size[0]
            or os.get_terminal_size(tty).lines < size[1]+1):
        parser.error(f'Use an interactive terminal with at least {size[0]} columns and {size[1]+1} rows')
    settings = termios.tcgetattr(tty)
    try:
        with tempfile.TemporaryDirectory(prefix='l400-device-') as home:
            env = dict(HOME=home, PATH=os.defpath, LC_ALL='C', TERM=os.environ.get('TERM', 'xterm'))
            with display(client, size, home, tty, env) as device:
                serve(device, terminal, args.socket, size, env)
    finally:
        termios.tcsetattr(tty, termios.TCSANOW, settings)


if __name__ == '__main__':
    try:
        main()
    except (OSError, EOFError, ProtocolError, subprocess.TimeoutExpired) as error:
        sys.exit(f'Terminal closed. {error}')
