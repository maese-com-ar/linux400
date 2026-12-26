"""Check the development terminal protocol without a catalog or system login."""
import io
import os
from pathlib import Path
import socket
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / 'dev'))
from tn5250_protocol import Device, Field, HEADER, MAX_INPUT, MODELS, Panel, ProtocolError
from tn5250_local import local_socket, verify_peer


class Input:
    def __init__(self, data):
        self.source = io.BytesIO(data)
        self.sent = bytearray()

    def settimeout(self, seconds):
        assert 0 < seconds <= 900

    def recv(self, size):
        return self.source.read(min(1, size))

    def sendall(self, value):
        self.sent.extend(value)


def packet(payload):
    data = (len(payload)+10).to_bytes(2, 'big') + HEADER + payload
    return data.replace(b'\xff', b'\xff\xff') + b'\xff\xef'


def panel(size=(80, 24)):
    width, height = size
    lines = [' '*width for _ in range(height)]
    lines[0] = ' Linux/400'.ljust(width)
    lines[9] = ' ===> '.ljust(width)
    return Panel(size, lines, [Field(10, 7, 12, 0), Field(14, 15, 4)])


class TerminalRecords(unittest.TestCase):
    def test_fragmented_negotiation_and_single_outstanding_read(self):
        for size, model in MODELS.items():
            type_reply = b'\xff\xfb\x18\xff\xfa\x18\x00'+model+b'\xff\xf0'
            options = bytes.fromhex('fffb19 fffd19 fffb00 fffd00')
            raw = bytes.fromhex('0a 10 f1 11 0a07 e6d9d2c1c3e3d1d6c2')
            peer = Input(type_reply + options + packet(raw) + packet(b'\x01\x01\x3c'))
            device = Device(peer)
            device.negotiate(size)
            self.assertEqual(peer.sent, bytes.fromhex('fffd18 fffa1801fff0 fffd19 fffb19 fffd00 fffb00'))
            screen = panel(size)
            self.assertEqual(device.exchange(screen), {'key': 'Enter', 'changes': [[10, 'WRKACTJOB']], 'focus': 10})
            self.assertEqual(device.exchange(screen), {'key': 'F12', 'changes': [], 'focus': None})
            record = screen.record()
            self.assertEqual(record[2:10], HEADER)
            self.assertTrue(record.endswith(bytes.fromhex('130a07 04520008 ffef')))
            self.assertEqual(int.from_bytes(record[:2], 'big'), len(record[:-2].replace(b'\xff\xff', b'\xff')))
            self.assertIn('Linux/400'.encode('cp037'), record)

    def test_changes_only_the_displayed_addresses_and_keeps_spaces(self):
        edit = panel().edits
        for marker, name in [(0x31, 'F1'), (0x34, 'F4'), (0x3a, 'F10'), (0x3b, 'F11'), (0xbc, 'F24'),
                             (0xf4, 'PageUp'), (0xf5, 'PageDown'), (0xbd, 'Clear')]:
            with self.subTest(name=name):
                values = bytes([14, 16, marker, 17, 10, 7]) + "A b'=".encode('cp037')
                self.assertEqual(edit(values + bytes([17, 14, 15, 0, 0])),
                                 {'key': name, 'changes': [[10, "A b'="], [14, '']], 'focus': 14})

    def test_rejects_protected_modified_twice_misaligned_and_oversized(self):
        prefix = bytes.fromhex('0a07f1')
        valid = bytes.fromhex('110a07 c1')
        for raw in [b'', b'\x01\x01', b'\x00\x01\xf1', b'\x01\x51\xf1',
                    b'\x19\x01\xf1', b'\x01\x01\xf6', b'\x01\x01\x01']:
            with self.assertRaises(ProtocolError):
                panel().edits(raw)
        for payload in [b'\x11', b'\x11\x0a', b'\x11\x01\x01', b'\x11\x0a\x08\xc1',
                        valid+valid, b'\x11\x0a\x07'+b'\xc1'*13, b'\xff', valid+b'\x00\xc1',
                        valid+b'\x1d', valid+b'\x15', valid+'é'.encode('cp037')]:
            with self.assertRaises(ProtocolError):
                panel().edits(prefix+payload)

    def test_rejects_invalid_field_overlaps_and_clipping(self):
        lines = panel().lines
        for fields in [[Field(0, 3, 2)], [Field(1, 4, 2)], [Field(3, 0, 1)],
                       [Field(3, 7, 75)], [Field(3, 7, 1, 1)], [Field(3, 7, 1)]*2,
                       [Field(3, 7, 9, 0), Field(4, 7, 9, 0)]]:
            with self.assertRaises(ProtocolError):
                Panel((80, 24), lines, fields)

    def test_truncated_telnet_and_unnegotiated_operations_are_fatal(self):
        msg = packet(bytes([1, 1, 0xf1]))
        with self.assertRaises(EOFError):
            Device(Input(msg[:-1])).receive()
        for frame in [msg[1:], msg[:2]+b'\x00'+msg[3:], b'\xff\xfa', b'X'*(MAX_INPUT+1),
                      msg[:9]+b'\x04'+msg[10:]]:
            with self.assertRaises(ProtocolError):
                Device(Input(frame)).receive()
        self.assertEqual(Device(Input(packet(b'\xff'*3))).receive(), b'\xff'*3)
        with self.assertRaises(ProtocolError):
            Device(Input(bytes.fromhex('fffc18'))).negotiate((80, 24))
        with patch('tn5250_protocol.monotonic', side_effect=[0, 0.1, 0.2, 5.3]):
            with self.assertRaises(TimeoutError):
                Device(Input(msg)).receive()

    def test_another_process_cannot_take_the_first_connection(self):
        # The user id is deliberately the same. The connecting inode must
        # belong to the process the launcher started.
        with socket.socket() as listener, socket.socket() as peer:
            listener.bind(('127.0.0.1', 0))
            listener.listen(1)
            peer.connect(listener.getsockname())
            connection, _ = listener.accept()
            with connection, subprocess.Popen([sys.executable, '-I', '-c', 'input()'],
                                              stdin=subprocess.PIPE) as child:
                try:
                    with self.assertRaises(ProtocolError):
                        verify_peer(connection, child)
                finally:
                    child.communicate(b'\n', timeout=5)

    @unittest.skipIf(os.getuid() < 1000 or os.path.lexists('/etc/l400/installed'),
                     'The terminal is disabled for privileged and installed users')
    def test_runtime_socket_must_be_private_canonical_and_owned(self):
        with tempfile.TemporaryDirectory() as work, socket.socket(socket.AF_UNIX) as runtime:
            directory = Path(work).resolve()
            endpoint = directory / 'runtime.sock'
            runtime.bind(str(endpoint))
            local_socket(endpoint)
            link = directory / 'other'
            link.symlink_to(endpoint)
            with self.assertRaises(PermissionError):
                local_socket(link)
            directory.chmod(0o750)
            with self.assertRaises(PermissionError):
                local_socket(endpoint)


if __name__ == '__main__':
    unittest.main()
