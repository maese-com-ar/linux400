"""Bounded, encrypted image of one quiesced Linux/400 GPT disk.

The rescue UI owns device and mount selection. This module also works on
ordinary files, which lets the corruption tests exercise the exact codec.
"""
from contextlib import contextmanager
from concurrent.futures import ThreadPoolExecutor
import hashlib
import json
import os
import re
import stat
import struct
import subprocess
import tempfile
import zlib

try:
    from compression import zstd
except ImportError:
    zstd = None  # Legacy development hosts can still read and write v1.

AGE = ('/usr/bin/age',)
ENV = {'PATH': '/usr/bin:/bin', 'HOME': '/', 'LANG': 'C'}
BLOCK = 4 * 1024**2
ZERO = bytes(BLOCK)
V1 = b'L400SAVSYS\x00\x01'
V2 = b'L400SAVSYS\x00\x02'
MAGIC = V2 if zstd else V1
SIZE = struct.Struct('>I')
FIELDS = {'disk_bytes', 'disk_guid', 'sector_bytes', 'profile', 'postgres_id', 'pool_guid'}
MAX_SIZE = 16 * 1024**4


def require(condition, reason):
    if not condition:
        raise ValueError(reason)


def validate(metadata):
    require(isinstance(metadata, dict) and set(metadata) == FIELDS, 'Invalid system inventory.')
    size, sector = metadata['disk_bytes'], metadata['sector_bytes']
    require(type(size) is int and type(sector) is int and sector in (512, 4096)
            and BLOCK * 3 <= size <= MAX_SIZE and size % sector == 0, 'Unsupported disk geometry.')
    require(re.fullmatch('[0-9a-f]{8}(?:-[0-9a-f]{4}){3}-[0-9a-f]{12}', metadata['disk_guid']),
            'Invalid GPT identifier.')
    profile, guid = metadata['profile'], metadata['pool_guid']
    require((profile == 'full' and re.fullmatch('[1-9][0-9]{0,19}', guid) and int(guid) < 2**64)
            or (profile in ('degraded', 'dev') and guid is None), 'Incompatible profile and catalog.')
    require(re.fullmatch('[1-9][0-9]{0,19}', metadata['postgres_id']) and int(metadata['postgres_id']) < 2**64,
            'Missing PostgreSQL identifier.')
    return metadata


def canonical(value):
    return json.dumps(value, sort_keys=True, separators=(',', ':'), allow_nan=False).encode('ascii')


def read_exact(stream, size):
    data = stream.read(size)
    require(len(data) == size, 'Truncated backup or device.')
    return data


def spans(size):
    # Keep both partition tables out of the bulk copy until all checks pass.
    for offset in range(0, size, BLOCK):
        yield offset, min(BLOCK, size - offset)


def encode(raw, version):
    if raw == ZERO[:len(raw)]:
        return b''
    return zstd.compress(raw, level=1) if version == V2 else zlib.compress(raw, level=1)


def decode(payload, version, length):
    if not payload:
        return ZERO[:length]
    error = 'Invalid block size or boundary.'
    if version == V2:
        try:
            # One independent frame. Bound the history window as well as the
            # output, even before authenticating the final image checksum.
            info = zstd.get_frame_info(payload)
            require(info.decompressed_size == length and not info.dictionary_id, error)
            decoder = zstd.ZstdDecompressor(options={zstd.DecompressionParameter.window_log_max: 22})
            raw = decoder.decompress(payload, length + 1)
        except zstd.ZstdError as exc:
            raise ValueError(error) from exc
    else:
        decoder = zlib.decompressobj()
        try:
            raw = decoder.decompress(payload, length + 1)
        except zlib.error as exc:
            raise ValueError(error) from exc
    require(decoder.eof and not decoder.unused_data and len(raw) == length, error)
    return raw


def write_image(source, stream, metadata, version=MAGIC):
    require(version == V1 or (version == V2 and zstd is not None), 'Compression unavailable.')
    header = canonical(validate(metadata))
    stream.write(version + SIZE.pack(len(header)) + header)
    checksum = hashlib.sha256(header)
    source.seek(0)

    def blocks():
        for _, length in spans(metadata['disk_bytes']):
            raw = read_exact(source, length)
            checksum.update(raw)
            yield raw

    def emit(payload):
        stream.write(SIZE.pack(len(payload)))
        stream.write(payload)

    if version == V2:
        # Python 3.14. Keep two blocks queued, preserve disk order and apply
        # backpressure from the encryption pipe to the reader.
        with ThreadPoolExecutor(max_workers=2) as pool:
            for payload in pool.map(lambda data: encode(data, V2), blocks(), buffersize=2):
                emit(payload)
    else:
        for raw in blocks():
            emit(encode(raw, V1))
    require(not source.read(1), 'Device size changed.')
    stream.write(checksum.digest())


def inspect_image(stream, geometry=None, consume=None):
    version = read_exact(stream, len(MAGIC))
    require(version in (V1, V2), 'Unknown system image format.')
    require(version != V2 or zstd is not None, 'Use rescue media with Zstandard support for this v2 backup.')
    length, = SIZE.unpack(read_exact(stream, SIZE.size))
    require(1 <= length <= 4096, 'Invalid inventory size.')
    header = read_exact(stream, length)
    metadata = validate(json.loads(header))
    require(header == canonical(metadata), 'Noncanonical inventory.')
    if geometry:
        require(geometry == (metadata['disk_bytes'], metadata['sector_bytes']),
                'Disk size and sector size must match the original.')
    checksum = hashlib.sha256(header)
    for offset, length in spans(metadata['disk_bytes']):
        size, = SIZE.unpack(read_exact(stream, SIZE.size))
        require(size <= length + 65536, 'Compressed block too large.')
        raw = decode(read_exact(stream, size), version, length)
        checksum.update(raw)
        if consume:
            consume(offset, raw)
    require(read_exact(stream, 32) == checksum.digest() and not stream.read(1),
            'Content does not match the inventory.')
    return metadata, checksum.digest()


def sync_directory(directory):
    fd = os.open(directory, os.O_DIRECTORY | os.O_NOFOLLOW | os.O_RDONLY)
    try:
        os.fsync(fd)
    finally:
        os.close(fd)


def save(source, metadata, destination, recipient):
    validate(metadata)
    require(re.fullmatch(r'age1pq1[a-z0-9]{1000,3990}', recipient), 'An age1pq1 public key is required.')
    info = destination.parent.lstat()
    require(stat.S_ISDIR(info.st_mode) and info.st_uid == os.geteuid() and not info.st_mode & 0o022
            and destination.parent.resolve(strict=True) == destination.parent and not os.path.lexists(destination),
            'Untrusted directory or backup already present.')
    with tempfile.NamedTemporaryFile(dir=destination.parent, prefix='.saving-') as output:
        with subprocess.Popen([*AGE, '--encrypt', '--recipient', recipient], stdin=subprocess.PIPE,
                              stdout=output, env=ENV, start_new_session=True) as process:
            with process.stdin as stream:
                write_image(source, stream, metadata)
            require(process.wait(timeout=90) == 0, 'Could not encrypt the backup.')
        os.fsync(output.fileno())
        output.seek(0)
        digest = hashlib.file_digest(output, 'sha256').hexdigest()
        os.link(output.name, destination)
        sync_directory(destination.parent)
    sync_directory(destination.parent)
    return digest


def decrypt(archive, identity, geometry, consume):
    # A short anonymous pipe keeps the private key off disk, argv and environ.
    require(re.fullmatch(r'AGE-SECRET-KEY-PQ-1[A-Z0-9]{40,256}', identity),
            'An age recovery identity is required.')
    archive.seek(0)
    reader, writer = os.pipe()
    try:
        with os.fdopen(writer, 'wb') as stream:
            stream.write(identity.encode('ascii') + b'\n')
        child = subprocess.Popen([*AGE, '--decrypt', '--identity', f'/proc/self/fd/{reader}'],
                                 pass_fds=(reader,), stdin=archive, stdout=subprocess.PIPE, env=ENV,
                                 start_new_session=True)
    finally:
        os.close(reader)
    with child:
        with child.stdout as data:
            result = inspect_image(data, geometry, consume)
        require(child.wait(timeout=90) == 0, 'Could not authenticate the entire backup.')
    return result


def snapshot_info(stream):
    info = os.fstat(stream.fileno())
    require(stat.S_ISREG(info.st_mode) and info.st_nlink == 1 and info.st_uid == os.geteuid()
            and not info.st_mode & 0o077 and 0 < info.st_size < MAX_SIZE * 2,
            'The backup must be a private regular file.')
    return (info.st_dev, info.st_ino, info.st_size, info.st_mtime_ns, info.st_ctime_ns)


@contextmanager
def verified(archive, pin, identity, geometry=None):
    """Keep the same inode throughout preflight and restore on read-only media."""
    require(re.fullmatch('[a-f0-9]{64}', pin), 'Enter the SHA-256 digest recorded at backup time.')
    fd = os.open(archive, os.O_RDONLY | os.O_NONBLOCK | os.O_NOFOLLOW)
    with os.fdopen(fd, 'rb') as stream:
        before = snapshot_info(stream)
        require(hashlib.file_digest(stream, 'sha256').hexdigest() == pin, 'The backup digest changed.')
        metadata, checksum = decrypt(stream, identity, geometry, None)
        require(snapshot_info(stream) == before, 'The backup changed during verification.')

        def restore(disk):
            require(geometry is not None, 'Target geometry required.')
            size = geometry[0]
            disk.seek(0)
            for _, length in spans(size):
                require(read_exact(disk, length) == ZERO[:length], 'The target contains data.')
            require(not disk.read(1), 'The target size changed.')
            require(snapshot_info(stream) == before, 'The backup changed before restoration.')
            # Never publish GPT headers before the second authenticated read
            # and a byte-for-byte check of the content written to the target.
            edges = {}

            def write(offset, data):
                if offset == 0 or offset + len(data) >= size - 1024**2:
                    edges[offset] = data
                elif data != ZERO[:len(data)]:
                    disk.seek(offset)
                    require(disk.write(data) == len(data), 'Incomplete write.')

            require(decrypt(stream, identity, geometry, write) == (metadata, checksum)
                    and snapshot_info(stream) == before, 'The backup changed during restoration.')
            disk.flush()
            os.fsync(disk.fileno())
            check = hashlib.sha256(canonical(metadata))
            disk.seek(0)
            for offset, length in spans(size):
                data = read_exact(disk, length)
                if offset in edges:
                    require(data == ZERO[:length], 'The target changed during restoration.')
                    data = edges[offset]
                check.update(data)
            require(check.digest() == checksum, 'Target readback failed.')
            for offset in sorted(edges, reverse=True):
                disk.seek(offset)
                require(disk.write(edges[offset]) == len(edges[offset]), 'Could not complete the GPT.')
                disk.flush()
                os.fsync(disk.fileno())
                disk.seek(offset)
                require(read_exact(disk, len(edges[offset])) == edges[offset], 'GPT mismatch.')
        yield metadata, restore
