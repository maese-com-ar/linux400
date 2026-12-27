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
    def test_full_layout_grows_database_and_catalog_on_new_installations(self):
        script = (SCRIPT.parent / 'install_linux400.sh').read_text()
        fn = script[script.index('full_root_mib()'):script.index('partition_disk()')]
        for gib, root in [(8, 6), (16, 6), (17, 6), (18, 7), (48, 22), (1024, 510)]:
            with self.subTest(gib=gib):
                result = subprocess.run(['/bin/sh', '-eu', '-c', fn + '\nfull_root_mib "$1"',
                                         'fixture', str(gib * 1024**3 + 1023**2)],
                                        check=True, capture_output=True, text=True, timeout=5)
                self.assertEqual(int(result.stdout), root * 1024)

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
        self.assertIn('Waimanu Linux Installation Manager', result.stderr)
        self.assertIn('Synthetic test fixture', result.stderr)
        self.assertIn('Enter the target disk', result.stderr)

    def test_invalid_selection_then_retry_does_not_contaminate_disk(self):
        result = self.select('/dev/not-a-disk\n\n/dev/TESTONLY\n')
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(result.stdout, 'RESULT:/dev/TESTONLY\n')
        self.assertIn('Invalid disk', result.stderr)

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
            self.assertIn('Selected target: /dev/TESTONLY', result.stdout)
            self.assertIn('Type INSTALL to proceed with formatting:', result.stdout)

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
