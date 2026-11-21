"""Selector protocol with synthetic disks only, never installs or formats."""
from pathlib import Path
import subprocess
import tempfile
import unittest

SCRIPT = Path(__file__).resolve().parents[1] / 'runtime/l400-installer.sh'
source = SCRIPT.read_text()
# Source only definitions, excluding top-level root/TTY guards and final main.
FUNCTIONS = source[source.index('clear_screen()'):source.rindex('\nmain "$@"')]


class InstallerSelectionTests(unittest.TestCase):
    def select(self, input_text):
        fixture = FUNCTIONS + '''
is_block_device() { [ "$1" = /dev/TESTONLY ]; }
list_disks() { printf '/dev/TESTONLY\\t16G\\tSynthetic test fixture\\n'; }
disk="$(prompt_disk)"
printf 'RESULT:%s\\n' "$disk"
'''
        return subprocess.run(['/bin/sh', '-eu', '-c', fixture], input=input_text,
                              capture_output=True, text=True, timeout=5)

    def test_captured_value_is_only_disk_while_ui_is_visible_on_stderr(self):
        result = self.select('/dev/TESTONLY\n')
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(result.stdout, 'RESULT:/dev/TESTONLY\n')
        self.assertIn('Linux/400 Installation Manager', result.stderr)
        self.assertIn('Synthetic test fixture', result.stderr)
        self.assertIn('Ingrese el disco destino', result.stderr)

    def test_invalid_selection_then_retry_does_not_contaminate_disk(self):
        result = self.select('/dev/not-a-disk\n\n/dev/TESTONLY\n')
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(result.stdout, 'RESULT:/dev/TESTONLY\n')
        self.assertIn('Disco invalido', result.stderr)

    def test_real_predicate_does_not_accept_character_device_or_missing_path(self):
        for path in ('/dev/null', '/no-such-linux400-disk'):
            result = subprocess.run(['/bin/sh', '-c', FUNCTIONS + '\nis_block_device "$1"',
                                     'fixture', path], capture_output=True, timeout=5)
            self.assertNotEqual(result.returncode, 0)

    def test_confirmation_word_remains_exact(self):
        for word, expected in [('INSTALL\n', 0), ('install\n', 1), ('YES\n', 1)]:
            result = subprocess.run(['/bin/sh', '-c', FUNCTIONS + '\nconfirm_install /dev/TESTONLY'],
                                    input=word, capture_output=True, text=True, timeout=5)
            self.assertEqual(result.returncode, expected)

    def test_shell_token_runs_only_shell_outside_capture_without_confirmation(self):
        result = self.select('shell\n')
        self.assertEqual(result.returncode, 0)
        self.assertEqual(result.stdout, 'RESULT:shell\n')
        with tempfile.TemporaryDirectory() as temporary:
            shell = Path(temporary) / 'shell-fixture'
            shell.write_text('#!/bin/sh\nprintf SHELL_ONLY\\n\n')
            shell.chmod(0o700)
            fixture = FUNCTIONS + '''
fallback_shell="$1"
prompt_disk() { printf shell; }
confirm_install() { echo FORBIDDEN_CONFIRM >&2; return 99; }
main
'''
            result = subprocess.run(['/bin/sh', '-eu', '-c', fixture, 'fixture', str(shell)],
                                    capture_output=True, text=True, timeout=5)
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertIn('SHELL_ONLY', result.stdout)
            self.assertNotIn('FORBIDDEN_CONFIRM', result.stderr)

    def test_end_of_input_stops_selector_without_confirming(self):
        result = self.select('')
        self.assertNotEqual(result.returncode, 0)
        self.assertNotIn('RESULT:', result.stdout)


if __name__ == '__main__':
    unittest.main()
