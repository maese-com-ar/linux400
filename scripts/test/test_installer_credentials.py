"""Exercise the installer on a PTY without touching disks or accounts."""
import os
from pathlib import Path
import pty
import select
import subprocess
import termios
import unittest

SOURCE = (Path(__file__).resolve().parents[1] / 'runtime/install_linux400.sh').read_text()
# Only the credential reader, never the writer or partitioner.
READER = SOURCE[SOURCE.index('read_admin_password()'):SOURCE.index('install_admin_password()')]
# Substitute the hash helper on hosts without the distribution BusyBox.
HARNESS = '''
error() { echo "$1" >&2; }
fixture() {
    test "$*" = "mkpasswd -m sha512 -P 0" || exit 2
    IFS= read -r input && test "$input" = "ExamplePassword42" || exit 3
    printf '%s\\n' '$6$fixture$test'
}
''' + READER.replace('/bin/busybox', 'fixture') + '''
read_admin_password
[ "$l400_admin_hash" = '$6$fixture$test' ]
[ -z "${l400_first:-}${l400_second:-}" ]
'''


class InstallerCredentials(unittest.TestCase):
    def read_pair(self, first, second):
        master, slave = pty.openpty()
        self.addCleanup(os.close, master)
        self.addCleanup(os.close, slave)
        initial = termios.tcgetattr(slave)
        output = b''
        with subprocess.Popen(['sh', '-eu', '-c', HARNESS],
                              stdin=slave, stdout=slave, stderr=slave) as proc:
            try:
                for prompt, answer in [(b'New QSECOFR password: ', first),
                                       (b'Confirm QSECOFR password: ', second)]:
                    while prompt not in output:
                        self.assertTrue(select.select([master], [], [], 5)[0])
                        output += os.read(master, 4096)
                    self.assertFalse(termios.tcgetattr(slave)[3] & termios.ECHO)
                    os.write(master, answer + b'\n')
                code = proc.wait(timeout=5)
                while select.select([master], [], [], 0)[0]:
                    output += os.read(master, 4096)
            finally:
                if proc.poll() is None:
                    proc.kill()
        self.assertEqual(initial, termios.tcgetattr(slave))
        for secret in [first, second]:
            self.assertNotIn(secret, output)
        return code

    def test_validated_pair_is_hashed_without_echo(self):
        self.assertEqual(self.read_pair(b'ExamplePassword42', b'ExamplePassword42'), 0)

    def test_mismatch_and_short_input_rejected(self):
        self.assertNotEqual(self.read_pair(b'ExamplePassword42', b'ExamplePassword43'), 0)
        self.assertNotEqual(self.read_pair(b'short123', b'short123'), 0)

    def test_unattended_input_rejected_before_format(self):
        result = subprocess.run(['sh', '-eu', '-c', HARNESS], input=b'no-tty\n', capture_output=True)
        self.assertNotEqual(result.returncode, 0)
        body = SOURCE.split('\nmain() {', 1)[1]
        self.assertLess(body.index('read_admin_password'), body.index('resolve_parts'))
        self.assertLess(body.index('install_admin_password'), body.index('install_boot_assets'))


if __name__ == '__main__':
    unittest.main()
