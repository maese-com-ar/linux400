"""No changes to the host's accounts, hardware clock, interfaces or sshd."""
import base64
import importlib.util
import os
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

MODULE = Path(__file__).resolve().parents[1] / 'runtime/l400_installed_access.py'
spec = importlib.util.spec_from_file_location('access', MODULE)
access = importlib.util.module_from_spec(spec)
spec.loader.exec_module(access)


class InstalledAccess(unittest.TestCase):
    def test_existing_accounts_and_groups_are_unavailable_even_as_application_groups(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            (root / 'etc').mkdir()
            (root / 'etc/group').write_text('wheel:x:10:\nl400users:x:40:\n')
            (root / 'etc/passwd').write_text('postgres:x:70:70:pg:/data:/bin/sh\n')
            entries = ['qsecofr', 'root', 'postgres', 'wheel', 'person1', 'wheel',
                       'postgres', 'person1', 'sales', 'sales', 'person1', 'person2', 'sales', '']
            with (patch('builtins.input', side_effect=entries), patch('builtins.print'),
                  patch.object(access, 'run') as run, patch.object(access, 'local_hash', return_value='hash'),
                  patch.object(access, 'ask_key', side_effect=['first', None])):
                (root / 'home').mkdir()
                self.assertEqual(access.enroll(root), {'person1': 'first'})
            calls = [call.args[4:] for call in run.call_args_list]
            for name in ['person1', 'person2']:
                self.assertIn(('adduser', '-D', '-H', '-s', access.SHELL, name), calls)
                self.assertIn(('addgroup', name, 'l400users'), calls)
                self.assertIn(('addgroup', name, 'sales'), calls)
                self.assertNotIn('hash', str(calls))
            self.assertEqual(calls.count(('addgroup', 'sales')), 1)
            for name in ('wheel', 'postgres', 'root', 'qsecofr'):
                self.assertNotIn(name, str(calls))

    def test_empty_installer_keeps_network_and_clock_untouched(self):
        with patch('builtins.input', return_value=''), patch.object(access.time, 'clock_settime') as clock:
            access.configure_clock()
            clock.assert_not_called()
        with patch.object(os.path, 'lexists', return_value=False), patch.object(access, 'prepare_listener') as prepare:
            self.assertIsNone(access.start())
            prepare.assert_not_called()

    def test_clock_requires_valid_date_and_explicit_acknowledgement(self):
        with (patch('builtins.input', side_effect=['2027-02-29 10:00:00', '2026-12-24 08:59:59', '',
                                                  '2026-12-24 09:00:00', 'UTC']), patch('builtins.print'),
              patch.object(access.time, 'clock_settime') as update, patch.object(access, 'run') as write):
            access.configure_clock()
            update.assert_called_once_with(access.time.CLOCK_REALTIME,
                access.datetime(2026, 12, 24, 9, tzinfo=access.UTC).timestamp())
            write.assert_called_once_with('/sbin/hwclock', '--systohc', '--utc')

    def test_only_ed25519_blob_is_kept(self):
        key = 'ssh-ed25519 ' + base64.b64encode(b'\0\0\0\x0bssh-ed25519\0\0\0\x20' + bytes(range(32))).decode()
        self.assertEqual(access.logical_key(key + ' user command="ignored"'), key)
        for invalid in ['ssh-rsa AAAA', 'command="bad" ' + key, key[:-1], key.replace('AAAAC', 'AAAAX'),
                        'ssh-ed25519 ' + '*' * 68]:
            with self.subTest(invalid=invalid), self.assertRaises(ValueError):
                access.logical_key(invalid)

    def test_static_address_and_gateway_are_checked(self):
        self.assertEqual(str(access.network('192.0.2.10/24', '192.0.2.1').ip), '192.0.2.10')
        for address, gateway in [
            ('0.0.0.0/0', ''), ('127.0.0.1/8', ''), ('192.0.2.255/24', ''), ('192.0.2.10', ''),
            ('192.0.2.10/24', '192.0.2.10'), ('192.0.2.10/24', '198.51.100.1'), ('224.0.0.9/24', ''),
        ]:
            with self.subTest(address=address, gateway=gateway), self.assertRaises(ValueError):
                access.network(address, gateway)

    def test_sshd_uses_only_the_bound_interface_and_restricted_login_shell(self):
        options = access.ssh_command('192.0.2.10', ['one', 'two'])
        for required in ['PermitRootLogin no', 'DisableForwarding yes', 'AuthenticationMethods publickey',
                         'PasswordAuthentication no', 'PermitUserEnvironment no', 'ListenAddress 192.0.2.10',
                         'AllowUsers one two', 'ForceCommand /usr/local/bin/l400-session', 'AllowGroups l400users']:
            self.assertIn(required, options)
        for bad in ['root', 'qsecofr', '*', 'one two', '-o', 'ALL', 'a\n', 'utént', '1x', '../user']:
            with self.subTest(bad=bad), self.assertRaises(ValueError):
                access.ssh_command('192.0.2.10', [bad])


if __name__ == '__main__':
    unittest.main()
