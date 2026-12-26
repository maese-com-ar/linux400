"""Small TN5250 display subset for the private Linux/400 development terminal.

One request and one response at a time. All positions on the wire are
one-based. The only text imported from a client is modified field data.
"""
from dataclasses import dataclass
from time import monotonic

MODELS = {(80, 24): b'IBM-3179-2', (132, 27): b'IBM-3477-FC'}
HEADER = bytes.fromhex('12a0 0000 04000003')
ESCAPE = 0xff
SBA = 0x11
AIDS = {
    0xf1: 'Enter', 0xf3: 'F1', 0xf4: 'PageUp', 0xf5: 'PageDown', 0xbd: 'Clear',
    **{0x30+i: f'F{i}' for i in range(1, 13)},
    **{0xb0+i: f'F{i+12}' for i in range(1, 13)},
}
MAX_INPUT = 4096


class ProtocolError(ValueError):
    pass


def require(condition):
    if not condition:
        raise ProtocolError('Unsupported or malformed terminal data')


class Device:
    """Apply timeouts to a whole challenge or record, including partial reads."""

    def __init__(self, channel):
        self.channel = channel

    def read(self, length, deadline):
        value = bytearray()
        while len(value) < length:
            remaining = deadline - monotonic()
            if remaining <= 0:
                raise TimeoutError('Incomplete terminal response')
            self.channel.settimeout(remaining)
            data = self.channel.recv(length-len(value))
            if not data:
                raise EOFError('Terminal disconnected')
            value.extend(data)
        return bytes(value)

    def negotiate(self, size):
        require(size in MODELS)
        deadline = monotonic() + 10
        for question, answer in (
                (b'\xff\xfd\x18', b'\xff\xfb\x18'),
                (b'\xff\xfa\x18\x01\xff\xf0', b'\xff\xfa\x18\x00'+MODELS[size]+b'\xff\xf0'),
                (b'\xff\xfd\x19\xff\xfb\x19', b'\xff\xfb\x19\xff\xfd\x19'),
                (b'\xff\xfd\x00\xff\xfb\x00', b'\xff\xfb\x00\xff\xfd\x00')):
            self.channel.settimeout(10)
            self.channel.sendall(question)
            require(self.read(len(answer), deadline) == answer)

    def receive(self):
        # A terminal may remain idle between requests. Once the first
        # byte arrives a peer has five seconds to finish the frame.
        deadline = monotonic() + 900
        record = bytearray()
        while len(record) <= MAX_INPUT:
            value = self.read(1, deadline)[0]
            if not record:
                deadline = monotonic() + 5
            if value == ESCAPE:
                code = self.read(1, deadline)[0]
                if code == 0xef:
                    require(13 <= len(record) <= MAX_INPUT
                            and int.from_bytes(record[:2], 'big') == len(record)
                            and record[2:10] == HEADER)
                    return bytes(record[10:])
                require(code == ESCAPE)
            record.append(value)
        raise ProtocolError('Oversized terminal record')

    def exchange(self, panel):
        self.channel.settimeout(10)
        self.channel.sendall(panel.record())
        return panel.edits(self.receive())


@dataclass(frozen=True)
class Field:
    row: int
    col: int
    width: int
    cursor: int | None = None


class Panel:
    def __init__(self, size, lines, fields):
        require(size in MODELS)
        width, height = size
        require(len(lines) == height and all(type(s) is str and len(s) == width
                                            and s.isascii() and s.isprintable() for s in lines))
        self.size = size
        self.lines = tuple(lines)
        self.fields = {}
        self.cursor = None
        for f in fields:
            require(all(type(v) is int for v in (f.row, f.col, f.width))
                    and 1 <= f.row <= height and 2 <= f.col < width
                    and 1 <= f.width <= width-f.col and f.row not in self.fields)
            line = lines[f.row-1]
            require(line[f.col-2] == line[f.col-1+f.width] == ' ')
            if f.cursor is not None:
                require(self.cursor is None and type(f.cursor) is int and 0 <= f.cursor < f.width)
                self.cursor = f.row, f.col+f.cursor
            self.fields[f.row] = f

    def record(self):
        body = bytearray(b'\x04\x40' if self.size == (80, 24) else b'\x04\x20\x00')
        body.extend(b'\x04\x11\x00\x08')  # Write to display
        for row, line in enumerate(self.lines, 1):
            field = self.fields.get(row)
            if not field and not line.strip():
                continue
            body.extend((SBA, row, 1))
            if field is None:
                body.extend(line.rstrip().encode('cp037'))
                continue
            # The start attribute and final protected attribute occupy
            # cells. The prefix, suffix and other rows cannot be edited.
            body.extend(line[:field.col-2].encode('cp037'))
            body.extend((0x1d, 0x40, 0x00, 0x24, 0, field.width))
            end = field.col-1+field.width
            value = line[field.col-1:end].rstrip().encode('cp037')
            body.extend(value)
            body.extend((SBA, row, end+1, 0x20))
            body.extend(line[end+1:].rstrip().encode('cp037'))
        if self.cursor:
            body.extend((0x13, *self.cursor))
        body.extend(b'\x04\x52\x00\x08')  # Read modified fields
        raw = (len(body)+10).to_bytes(2, 'big') + HEADER + body
        return raw.replace(b'\xff', b'\xff\xff') + b'\xff\xef'

    def edits(self, payload):
        width, height = self.size
        require(3 <= len(payload) <= MAX_INPUT-10)
        row, col, aid = payload[:3]
        require(1 <= row <= height and 1 <= col <= width and aid in AIDS)
        index = 3
        edited = {}
        while index < len(payload):
            require(payload[index] == SBA and index+3 <= len(payload))
            line, start = payload[index+1:index+3]
            field = self.fields.get(line)
            require(field is not None and field.col == start and line not in edited)
            index += 3
            end = payload.find(bytes([SBA]), index)
            if end == -1:
                end = len(payload)
            require(end-index <= field.width)
            # Nulls in an erased tail are empty cells. Never join two
            # words by removing a control character inside a value.
            value = payload[index:end].rstrip(b'\0').decode('cp037')
            require(value.isascii() and (not value or value.isprintable()))
            edited[line] = value
            index = end
        focus = self.fields.get(row)
        if focus is None or not focus.col <= col < focus.col+focus.width:
            focus = None
        return {'key': AIDS[aid], 'changes': [[r, v] for r, v in edited.items()],
                'focus': row if focus else None}
