"""Exercise the shipped session's window-size handling against a real PTY."""
import fcntl
from pathlib import Path
import pty
import struct
import subprocess
import termios
import unittest


class TerminalSize(unittest.TestCase):
    def test_only_zero_dimensions_receive_default(self):
        source = (Path(__file__).resolve().parents[1] / 'runtime/l400-session.sh').read_text()
        function = source.split('ensure_terminal_size() {', 1)[1].split('\n}', 1)[0]
        for initial, expected in [((0, 0), (24, 80)), ((0, 132), (24, 80)),
                                  ((27, 0), (24, 80)), ((27, 132), (27, 132)),
                                  ((24, 80), (24, 80))]:
            with self.subTest(initial=initial):
                master, slave = pty.openpty()
                try:
                    fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack('HHHH', *initial, 0, 0))
                    subprocess.run(['sh', '-eu', '-c', function], stdin=slave,
                                   stdout=slave, stderr=slave, check=True, timeout=5)
                    actual = struct.unpack('HHHH', fcntl.ioctl(slave, termios.TIOCGWINSZ, b'\0'*8))[:2]
                    self.assertEqual(actual, expected)
                finally:
                    import os
                    os.close(master)
                    os.close(slave)

    def test_unavailable_size_still_initializes_actual_pty(self):
        import os
        import shutil
        import tempfile
        source = (Path(__file__).resolve().parents[1] / 'runtime/l400-session.sh').read_text()
        function = source.split('ensure_terminal_size() {', 1)[1].split('\n}', 1)[0]
        master, slave = pty.openpty()
        try:
            with tempfile.TemporaryDirectory() as folder:
                wrapper = Path(folder) / 'stty'
                wrapper.write_text('#!/bin/sh\nif [ "$1" = size ]; then exit 1; fi\nexec '+shutil.which('stty')+' "$@"\n')
                wrapper.chmod(0o700)
                env = dict(os.environ, PATH=folder+':'+os.environ['PATH'])
                subprocess.run(['sh','-eu','-c',function],stdin=slave,stdout=slave,stderr=slave,
                               env=env,check=True,timeout=5)
                size=struct.unpack('HHHH',fcntl.ioctl(slave,termios.TIOCGWINSZ,b'\0'*8))[:2]
                self.assertEqual(size,(24,80))
        finally:
            os.close(master)
            os.close(slave)


if __name__ == '__main__':
    unittest.main()
