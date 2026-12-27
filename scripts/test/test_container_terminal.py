"""Container admission tests with no local accounts, daemon or mounted state."""
import base64
import importlib.util
import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch

MODULE = Path(__file__).resolve().parents[1] / 'runtime/l400_container_terminal.py'
spec = importlib.util.spec_from_file_location('terminal', MODULE)
terminal = importlib.util.module_from_spec(spec)
spec.loader.exec_module(terminal)


def public_key(n):
    blob = b'\0\0\0\x0bssh-ed25519\0\0\0\x20' + bytes([n]) * 32
    return 'ssh-ed25519 ' + base64.b64encode(blob).decode()


class DebuggerTests(unittest.TestCase):
    def test_invoice_value_requires_one_exact_typed_cell(self):
        from terminal_client import invoice_debug_value

        row = '  WORK.NET            PACKED(24,2)     37.50'
        self.assertTrue(invoice_debug_value(['', row.ljust(80)]))
        for records in [['X' + row.lstrip()], [row + '0'], [row.replace('NET', 'NET2')],
                        [row.replace('PACKED', 'ZONED')], ['WORK.NET', 'PACKED(24,2) 37.50']]:
            self.assertFalse(invoice_debug_value(records))

    def test_denied_debugger_rejects_qualified_name_even_without_a_value(self):
        from test_container_ssh import NET_VARIABLE

        for text in ['  WORK.NET   ', 'Work.Net=Unit*Count', 'WORK.NET']:
            self.assertIsNotNone(NET_VARIABLE.search(text))
        self.assertIsNone(NET_VARIABLE.search('WORK.NETWORK OTHERWORK.NET'))


class TerminalTests(unittest.TestCase):
    def setUp(self):
        folder = TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.path = Path(folder.name)

    def test_operator_order_and_comment_removal(self):
        for n, user in enumerate(('zoe', 'amy')):
            (self.path / (user + '.pub')).write_text(public_key(n) + ' private comment\n')
        keys = terminal.load_keys(self.path)
        self.assertEqual(list(keys), ['amy', 'zoe'])
        self.assertEqual(keys['amy'], public_key(1))
        self.assertEqual(keys['zoe'], public_key(0))

    def test_never_allow_admin_blank_duplicate_or_untrusted_key_material(self):
        with self.assertRaises(ValueError):
            terminal.load_keys(self.path)
        key = public_key(0)
        (self.path / 'alice.pub').write_text(key)
        for name, value in [('root.pub', public_key(1)), ('qsecofr.pub', public_key(1)),
                            ('test.pub', key), ('test.pub', key + '\n' + public_key(1)),
                            ('test.pub', 'command="sh" ' + public_key(1)), ('test.pub', 'bad'),
                            ('test.pub', key + ' ' * 4096), ('private', 'secret')]:
            with self.subTest(name=name):
                file = self.path / name
                file.write_text(value)
                with self.assertRaises(ValueError):
                    terminal.load_keys(self.path)
                file.unlink()
        (self.path / 'alias.pub').symlink_to('alice.pub')
        with self.assertRaises(OSError):
            terminal.load_keys(self.path)

    def test_all_empty_or_exact_same_instances(self):
        volumes = [self.path / name for name in ('config', 'catalog', 'state')]
        for volume in volumes:
            volume.mkdir()
        def check():
            return terminal.check_volumes(volumes, ['alice'], '0.3.0')
        self.assertTrue(check())
        def stamp(volume, version='0.3.0', users=None, instance='abc'):
            (volume / terminal.IDENTITY).write_text(json.dumps(dict(
                version=version, users=users or ['alice'], instance=instance)))
        with patch.object(terminal.db, 'read_config', lambda f: f.read_text()):
            stamp(volumes[0])
            with self.assertRaises(FileNotFoundError):
                check()
            for volume in volumes:
                stamp(volume)
            self.assertFalse(check())
            stamp(volumes[1], instance='xyz')
            with self.assertRaises(RuntimeError):
                check()
            for kwargs in (dict(version='0.2.0'), dict(users=['bob'])):
                for volume in volumes:
                    stamp(volume, **kwargs)
                with self.assertRaises(RuntimeError):
                    check()

    def test_forced_terminal_only(self):
        args = terminal.access.ssh_command('0.0.0.0', ['alice'])
        for required in ['AuthenticationMethods publickey', 'PermitRootLogin no',
                         'PasswordAuthentication no', 'DisableForwarding yes',
                         'ForceCommand /usr/local/bin/l400-session', 'AllowUsers alice']:
            self.assertIn(required, args)
