"""Opt-in acceptance of a local Linux/400 image in a disposable Compose project."""
from contextlib import ExitStack, contextmanager
import os
from pathlib import Path
import pty
import secrets
import select
import socket
import subprocess
import tempfile
import time
import unittest

ROOT = Path(__file__).resolve().parents[2]


@contextmanager
def terminal(command, columns, rows):
    import termios
    master, slave = pty.openpty()
    try:
        termios.tcsetwinsize(slave, (rows, columns))
        with subprocess.Popen(command, stdout=slave, stderr=slave, stdin=slave,
                              env=dict(os.environ, TERM='xterm-256color')) as proc:
            def expect(signal):
                deadline = time.monotonic() + 25
                data = b''
                while proc.poll() is None and time.monotonic() < deadline:
                    if select.select([master], [], [], .5)[0]:
                        data += os.read(master, 32768)
                        if signal in data:
                            return
                raise AssertionError(f'Missing terminal signal {signal!r}')
            try:
                expect(b'Linux/400 Main Menu')
                yield master, expect
            finally:
                proc.terminate()
                try:
                    proc.wait(5)
                except subprocess.TimeoutExpired:
                    proc.kill()
    finally:
        os.close(master)
        os.close(slave)


@unittest.skipUnless(os.environ.get('L400_CONTAINER_TEST_IMAGE'), 'Set L400_CONTAINER_TEST_IMAGE to a local image')
class ContainerSSH(unittest.TestCase):
    def test_multiuser_restart_and_replacement(self):
        with tempfile.TemporaryDirectory() as work, ExitStack() as cleanup:
            directory = Path(work)
            keys = directory / 'keys'
            keys.mkdir()
            for user in ['alice', 'bob']:
                subprocess.run(['ssh-keygen', '-q', '-t', 'ed25519', '-N', '', '-f', directory / user], check=True)
                (directory / (user + '.pub')).rename(keys / (user + '.pub'))
            with socket.socket() as probe:
                probe.bind(('127.0.0.1', 0))
                port = str(probe.getsockname()[1])
            name = 'linux400-test-' + secrets.token_hex(10)
            env = dict(os.environ, L400_IMAGE=os.environ['L400_CONTAINER_TEST_IMAGE'],
                       L400_PUBLIC_KEYS=str(keys), L400_SSH_PORT=port)

            def compose(*args):
                return subprocess.check_output(['docker', 'compose', '--env-file', '/dev/null',
                                                '-f', ROOT / 'compose.yaml', '-p', name, *args],
                                               env=env, text=True, timeout=210)

            def guest(*args):
                return compose('exec', '-T', 'linux400', *args)

            def sql(statement):
                return guest('/usr/libexec/postgresql19/psql', '-h', '/run/l400/pg',
                             '-U', 'postgres', '-d', 'linux400', '-XAt', '-v', 'ON_ERROR_STOP=1',
                             '-c', statement).strip()

            def ssh(user, key):
                return ['ssh', '-F', '/dev/null', '-p', port, '-o', 'BatchMode=yes', '-o',
                        'IdentitiesOnly=yes', '-o', 'StrictHostKeyChecking=yes',
                        '-o', f'UserKnownHostsFile={directory}/known_hosts',
                        '-i', str(directory / key), '-tt', user + '@127.0.0.1']

            def exercise():
                with terminal(ssh('alice', 'alice'), 80, 24) as (fd, expect), \
                        terminal(ssh('bob', 'bob'), 132, 27):
                    os.write(fd, b'WRKACTJOB\r')
                    expect(b'3=Hold')
                for user in ['alice', 'bob', 'qsecofr']:
                    result = subprocess.run([*ssh(user, 'alice'), 'id'], capture_output=True, timeout=15)
                    self.assertEqual(result.returncode, 1 if user == 'alice' else 255)
                    self.assertNotIn(b'uid=', result.stdout)

            start = ['up', '-d', '--pull', 'never', '--wait', '--wait-timeout', '120']
            cleanup.callback(compose, 'down', '--volumes')
            compose(*start)
            host = guest('cat', '/etc/l400/ssh_host_ed25519_key.pub')
            (directory / 'known_hosts').write_text(f'[127.0.0.1]:{port} {host}')
            exercise()
            guest('env', 'L400_RUNTIME_SOCKET=/run/l400/runtime.sock', '/opt/l400/bin/l400cmd',
                  'CRTLIB', 'LIB(PERSIST)')
            sql('CREATE TABLE public.restart_proof(k int PRIMARY KEY); INSERT INTO public.restart_proof VALUES (400)')
            compose('stop')
            compose(*start, '--no-recreate')
            compose(*start, '--force-recreate')
            self.assertEqual(guest('cat', '/etc/l400/ssh_host_ed25519_key.pub'), host)
            self.assertEqual(sql('SELECT k FROM public.restart_proof'), '400')
            guest('test', '-d', '/l400/PERSIST')
            exercise()


if __name__ == '__main__':
    unittest.main()
