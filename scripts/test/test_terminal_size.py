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


if __name__ == '__main__':
    unittest.main()
