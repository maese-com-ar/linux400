"""Isolated service operations. Never change host routes, keys or processes."""
from contextlib import ExitStack
import io
import json
from pathlib import Path
import socket
import struct
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import Mock, patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / 'runtime'))
try:
    import l400_network as net
    import l400_operations as ops
finally:
    sys.path.pop(0)


A, B, C, D = [f'00000000-0000-4000-8000-{i:012}' for i in range(4)]
MAC = '52:54:00:42:42:11'
GOOD = dict(address='192.0.2.10/24', gateway='192.0.2.1', dns='192.0.2.2', mac=MAC)
NEW = GOOD | dict(address='192.0.2.12/24', gateway='', dns='')


class Network(unittest.TestCase):
    def setUp(self):
        stack = ExitStack()
        self.addCleanup(stack.close)
        root = Path(stack.enter_context(tempfile.TemporaryDirectory()))
        for module, name, value in [
            (net, 'STATE', root / 'state'), (net, 'BOOT', root / 'boot'), (net, 'RESOLVER', root / 'resolver'),
            (ops, 'RUN', root), (ops, 'EVENTS', root / 'events'), (ops.access, 'CONFIG', root),
            (ops, 'check_directory', Mock()), (ops, 'stop', Mock()),
            (net, 'read_config', lambda p, **kw: p.read_text()), (ops, 'read_config', lambda p, **kw: p.read_text()),
            (ops.access, 'interfaces', Mock(return_value={'eth0': MAC})),
            (ops.access, 'run', Mock(side_effect=AssertionError('host process not permitted'))),
            (net, 'installed', Mock(return_value=None)),
        ]:
            stack.enter_context(patch.object(module, name, value))
        net.BOOT.write_text(A)
        self.child = Mock(pid=9)
        self.child.poll.return_value = None
        self.channel = ops.Operations(self.child, self.child, None)
        self.addCleanup(self.channel.close)

    def test_select_and_validate(self):
        self.assertEqual(net.select('ETH0', GOOD['address'], GOOD['gateway'], GOOD['dns']), GOOD)
        self.assertEqual(net.select('eth0', NEW['address'], '*NONE', '*NONE'), NEW)
        for bad in [dict(dns='127.0.0.1'), dict(dns='224.1.2.3'), dict(address='192.0.2.0/24'),
                    dict(address='x'), dict(gateway='192.0.3.1'), dict(extra='1'), dict(mac='MAC')]:
            with self.subTest(bad=bad), self.assertRaises(ValueError):
                net.profile(GOOD | bad)
        with self.assertRaises(ValueError):
            net.select('lo', GOOD['address'], '*NONE', '*NONE')

    def test_trial_survives_service_restart_and_is_accepted_only_on_good_boot(self):
        first = net.change(net.initial(), A, 'SETNET', '0', GOOD)
        self.assertEqual(net.transition(first, A), first)
        self.assertIsNone(net.effective(first, A))
        with self.assertRaises(ValueError):
            net.change(first, A, 'ACCEPTNET', '1', ready=True)
        trial = net.transition(net.read(), B)
        self.assertEqual(net.effective(trial, B), GOOD)
        self.assertEqual(net.transition(trial, B), trial)
        for op, rev, ready in [('CANCELNET', '2', True), ('ACCEPTNET', '1', True), ('ACCEPTNET', '2', False)]:
            with self.assertRaises(ValueError):
                net.change(trial, B, op, rev, ready=ready)
        active = net.change(trial, B, 'ACCEPTNET', '2', ready=True)
        self.assertEqual(net.effective(active, B), GOOD)
        self.assertEqual(net.transition(net.read(), C), active)
        self.assertEqual(active['revision'], 3)
        self.assertEqual(net.STATE.stat().st_mode & 0o777, 0o600)

    def test_unconfirmed_ipl_rolls_back_to_prior_configuration(self):
        net.change(net.initial(), A, 'SETNET', '0', GOOD)
        current = net.change(net.transition(net.read(), B), B, 'ACCEPTNET', '2', ready=True)
        pending = net.change(current, B, 'SETNET', '3', NEW)
        self.assertEqual(net.effective(pending, B), GOOD)
        trial = net.transition(pending, C)
        self.assertEqual(net.effective(trial, C), NEW)
        restored = net.transition(net.read(), D)
        self.assertIsNone(restored['trial'])
        self.assertIsNone(restored['pending'])
        self.assertEqual(net.effective(restored, D), GOOD)
        self.assertEqual(restored['revision'], 6)

    def test_cancel_stale_or_invalid_revision(self):
        pending = net.change(net.initial(), A, 'SETNET', '0', GOOD)
        self.assertIsNone(net.change(pending, A, 'CANCELNET', '1')['pending'])
        with self.assertRaises(ValueError):
            net.change(pending, A, 'CANCELNET', '1')
        for data in [dict(version=True), dict(revision=False), dict(trial=A), dict(scheduled=A),
                     dict(revision=-1), dict(scheduled='bad', pending=GOOD), dict(extra='x')]:
            with self.assertRaises(ValueError):
                net.validate(net.initial() | data)

    def test_only_manage_own_resolver(self):
        net.resolver('')
        self.assertFalse(net.RESOLVER.exists())
        net.resolver(GOOD['dns'])
        self.assertEqual(net.RESOLVER.read_text(), net.MARKER+'nameserver 192.0.2.2\n')
        self.assertEqual(net.RESOLVER.stat().st_mode & 0o777, 0o644)
        net.resolver('')
        self.assertEqual(net.RESOLVER.read_text(), net.MARKER)
        net.RESOLVER.write_text('unmanaged')
        with self.assertRaises(ValueError):
            net.resolver(GOOD['dns'])
        net.resolver('')
        self.assertEqual(net.RESOLVER.read_text(), 'unmanaged')
        net.RESOLVER.unlink()
        net.RESOLVER.symlink_to(net.BOOT)
        with self.assertRaises(ValueError):
            net.resolver(GOOD['dns'])
        self.assertEqual(net.BOOT.read_text(), A)

    def test_support_uses_the_current_ipl_and_never_includes_network_or_secret_fields(self):
        self.channel.start()
        level = ops.RUN / 'ptf-level'
        level.write_text(f'L400PTF1 {A} 0.2.0 0.2.1\n')
        ops.record('SSH_EXIT', 'FAILED')
        rows = dict(self.channel.execute('SUPPORT', {}, True))
        self.assertEqual(rows['CONFIRMED_PTF'], '0.2.1')
        self.assertIn('SSH_EXIT FAILED', rows['LAST_ALERT_UTC'])
        self.assertFalse(set(rows) & {'ADDRESS', 'GATEWAY', 'DNS', 'REVISION', 'INTERFACES'})
        self.assertNotIn(A, str(rows))
        level.write_text(f'L400PTF1 {B} 0.2.0 0.2.1\n')
        self.assertNotIn('CONFIRMED_PTF', dict(self.channel.support()))
        ops.EVENTS.write_text('private data')
        self.assertNotIn('private data', str(self.channel.support()))

    def test_status_history_and_listener_lifecycle(self):
        self.channel.start()
        self.assertEqual(self.channel.endpoint.stat().st_mode & 0o777, 0o600)
        self.assertEqual(dict(self.channel.status(False))['POSTGRESQL'], 'ACTIVE')
        self.assertNotIn('REVISION', dict(self.channel.status(False)))
        self.assertEqual(dict(self.channel.status(True))['REVISION'], '0')
        with self.assertRaises(ValueError):
            self.channel.execute('STARTSSH', {}, True)
        (ops.access.CONFIG / ops.access.ACCESS).write_text(json.dumps(GOOD))
        listener = Mock()
        listener.wait.side_effect = subprocess.TimeoutExpired('listener', .5)
        listener.poll.return_value = None
        net.installed.return_value = listener
        self.channel.execute('STARTSSH', {}, True)
        self.assertEqual(dict(self.channel.status(True))['SSH'], 'ACTIVE')
        self.channel.execute('ENDSSH', {}, True)
        self.assertEqual(dict(self.channel.status(True))['SSH'], 'STOPPED')
        ops.stop.assert_called_once_with(listener, ops.signal.SIGTERM)
        self.assertEqual(self.channel.execute('EVENTS', {}, True)[0][1], 'ENDSSH COMPLETED')

    def test_unreadable_network_does_not_disable_console_or_database(self):
        net.STATE.write_text('incomplete')
        self.channel.start()
        self.assertIn('UNAVAILABLE', dict(self.channel.status(True))['NETWORK'])
        self.assertEqual(dict(self.channel.status(False))['RUNTIME'], 'ACTIVE')
        with self.assertRaises(ValueError):
            self.channel.execute('SETNET', {}, True)
        net.installed.assert_not_called()

    def test_abort_before_mutation_if_history_unwritable(self):
        self.channel.start()
        self.channel.ssh = self.child
        ops.EVENTS.write_text('not operator history')
        with self.assertRaises(ValueError):
            self.channel.execute('ENDSSH', {}, True)
        ops.stop.assert_not_called()

    def test_event_retention_bounded_and_checked(self):
        ops.EVENTS.write_text(json.dumps([['2026-01-01T00:00:00Z', 'IPL', 'COMPLETED']] * 64))
        ops.record('ENDSSH', 'REQUESTED')
        self.assertEqual(len(ops.events()), 64)
        self.assertEqual(ops.events()[-1][1:], ['ENDSSH', 'REQUESTED'])
        self.assertEqual(ops.EVENTS.stat().st_mode & 0o777, 0o600)
        with self.assertRaises(ValueError):
            ops.record('UNKNOWN', 'FAILED')


class Protocol(unittest.TestCase):
    def test_permissions_and_missing_fields(self):
        self.assertEqual(ops.validate(dict(OP='STATUS'), False), 'STATUS')
        for op in ops.COMMANDS - {'STATUS'}:
            with self.assertRaises(ValueError):
                ops.validate(dict(OP=op), False)
        for request in [dict(OP='STATUS', CMD='x'), dict(OP='ENDSSH'), dict(OP='STARTSSH', CONFIRM='yes'),
                        dict(OP='ACCEPTNET', CONFIRM='*YES', REVISION='-1'), dict(OP='other')]:
            with self.assertRaises(ValueError):
                ops.validate(request, True)
        for value in ['false', 0, 1, None]:
            with self.assertRaises(ValueError):
                ops.validate(dict(OP='STATUS'), value)

    def exchange(self, pid=23, uid=0, status=None, raw=b'{"fields":{"OP":"STATUS"},"admin":false}\n'):
        connection = Mock()
        connection.getsockopt.return_value = struct.pack('3i', pid, uid, 0)
        connection.makefile.return_value = io.BytesIO(raw)
        child = Mock(pid=23)
        child.poll.return_value = status
        execute = Mock(return_value=[['RUNTIME', 'ACTIVE']])
        ops.respond(connection, child, execute)
        connection.getsockopt.assert_called_once_with(socket.SOL_SOCKET, socket.SO_PEERCRED, struct.calcsize('3i'))
        return execute, connection

    def test_exact_live_child_only(self):
        for kwargs in [dict(pid=22), dict(uid=1), dict(status=0), dict(raw=b'x'*1024+b'\n'),
                       dict(raw=b'{}'), dict(raw=b'{"op":"status"}\n')]:
            execute, connection = self.exchange(**kwargs)
            execute.assert_not_called()
            connection.sendall.assert_not_called()
        execute, connection = self.exchange()
        execute.assert_called_once_with('STATUS', {'OP': 'STATUS'}, False)
        self.assertEqual(json.loads(connection.sendall.call_args[0][0]), {'ok': True, 'rows': [['RUNTIME', 'ACTIVE']]})


if __name__ == '__main__':
    unittest.main()
