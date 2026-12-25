"""Read-only profile of the signed, canonical Linux/400 v1 staging format."""
import hashlib
import io
import os
from pathlib import Path
import re
import stat
import struct
import tarfile
import tempfile
import tomllib

import l400_ptf_signature as signature
from l400_system_image import require

LOADER = '/opt/l400/bin/l400-loader'
HOOKS = '/opt/l400/hooks/l400-ebpf'
KERNEL_PAIR = {LOADER, HOOKS}
TOOLS = {'/opt/l400/bin/' + name: 0o755 for name in (
    'os400-tui', 'l400-runtime', 'l400cmd', 'l400-session', 'sbmjob', 'l400-dds',
    'c400c', 'cob400c', 'clc', 'l400-order-entry-demo', 'l400-order-close-demo')}
LIMIT = min(signature.MAX_ARCHIVE, 64 * 1024 * 1024)
LIMITS = {"package.tar.gz": LIMIT, "signature": 64, "public.pem": 8192}
VALIDATOR = Path('/opt/l400/bin/l400-ptf-create')


def targets(profile):
    require(profile in ('full', 'degraded', 'dev'), 'Perfil de instalación inválido.')
    return TOOLS | ({LOADER: 0o755, HOOKS: 0o644} if profile == 'full' else {})


def sha(raw):
    return hashlib.sha256(raw).hexdigest()


def check_hash(value):
    require(isinstance(value, str) and re.fullmatch('[a-f0-9]{64}', value), 'Huella SHA-256 incorrecta.')
    return value


def version(text):
    require(isinstance(text, str) and re.fullmatch(r'(?:0|[1-9][0-9]{0,5})(?:\.(?:0|[1-9][0-9]{0,5})){2}', text),
            'Se requiere una versión mayor.menor.parche.')
    return tuple(map(int, text.split('.')))


def check_upgrade(origin, target):
    before, after = version(origin), version(target)
    require(before[:2] == after[:2] and after > before,
            'Se admiten parches crecientes sin migraciones de datos ni cambios de ABI.')


def check_id(value):
    require(isinstance(value, str) and re.fullmatch(r'[A-Z][A-Z0-9_]{0,31}', value), 'Identificador PTF inválido.')
    return value


def regular(path, limit=LIMIT, mode=None):
    with signature.regular_input(path, limit) as stream:
        info = os.fstat(stream.fileno())
        if mode is not None:
            require(info.st_uid == os.geteuid() and info.st_gid == os.getegid()
                    and stat.S_IMODE(info.st_mode) == mode, 'Propietario o permisos inesperados.')
        data = stream.read(limit + 1)
        require(len(data) == info.st_size, 'El archivo cambió de tamaño.')
        return data


def read_elf(data, bpf=False):
    require(len(data) >= 64 and data[:7] == b'\x7fELF\x02\x01\x01', 'Se requiere un ELF de 64 bits little endian.')
    kind, machine, abi, entry, offset = struct.unpack_from('<HHIQQ', data, 16)
    require(abi == 1, 'Versión ELF no admitida.')
    if bpf:
        require((kind, machine) == (1, 247), 'Objeto eBPF incorrecto.')
        return machine
    require(kind in (2, 3) and machine in (62, 183) and entry > 0, 'Ejecutable nativo incorrecto.')
    size, count = struct.unpack_from('<HH', data, 54)
    require(size == 56 and 0 < count <= 256 and offset + count * size <= len(data),
            'Tabla de segmentos inválida.')
    executable = False
    for index in range(count):
        segment, flags, start, address, _, length = struct.unpack_from('<IIQQQQ', data, offset + index * size)
        require(start + length <= len(data), 'Segmento truncado.')
        if segment == 1 and flags & 1 and address <= entry < address + length:
            executable = True
        if segment == 3:
            musl = {62: b'/lib/ld-musl-x86_64.so.1\0', 183: b'/lib/ld-musl-aarch64.so.1\0'}
            require(data[start:start + length] == musl[machine], 'Intérprete ELF incompatible.')
    require(executable, 'Punto de entrada no ejecutable.')
    return machine


def authorize(inputs, trust, validator=VALIDATOR):
    """Authenticate the exact bytes before any tar parsing or durable effect."""
    require(set(inputs) == {'package.tar.gz', 'signature', 'public.pem'}
            and 0 < len(inputs['package.tar.gz']) <= LIMIT and len(inputs['signature']) == 64
            and 0 < len(inputs['public.pem']) <= 8192, 'Conjunto de firma incompleto.')
    with tempfile.TemporaryDirectory(prefix='l400-verify-') as directory:
        root = Path(directory)
        for name, data in inputs.items():
            (root / name).write_bytes(data)
        archive = root / 'package.tar.gz'
        message = root / 'message'
        message.write_bytes(signature.DOMAIN + inputs['package.tar.gz'])
        digest = sha(inputs['package.tar.gz'])
        key, fingerprint = signature.load_key(root / 'public.pem', False)
        if isinstance(trust, Path):  # The distribution station has its own offline policy.
            signature.check_policy(trust, fingerprint)
        else:
            policy = 'L400-PTF-TRUST-V1\n' + ''.join(f'{value} {key}\n' for key, value in sorted(trust.items()))
            signature.authorize(policy.encode('ascii'), fingerprint)
        signature.authenticate(validator, archive, message, digest, root / 'signature', key)
        return fingerprint


def review(inputs, trust, profile, machine, validator=VALIDATOR):
    fingerprint = authorize(inputs, trust, validator)
    destinations = targets(profile)
    with tarfile.open(fileobj=io.BytesIO(inputs['package.tar.gz']), mode='r:gz') as tar:
        def member(name, mode, limit):
            item = tar.next()
            require(item and item.isreg() and item.name == name and item.mode == mode and 0 < item.size <= limit,
                    'Miembro, modo o tamaño PTF inesperado.')
            with tar.extractfile(item) as stream:
                data = stream.read(item.size + 1)
            require(len(data) == item.size, 'Miembro PTF truncado.')
            return data

        manifest = tomllib.loads(member('manifest.toml', 0o644, 65536).decode('utf-8'))
        member('checksum.sha256', 0o644, 65536)
        package = manifest['package']
        check_upgrade(package['origin_version'], package['version'])
        files = {}
        remaining = LIMIT
        for name, path in manifest['files'].items():
            require(path in destinations and name == Path(path).name and path not in files,
                    'El paquete contiene un destino no autorizado.')
            data = member('files/' + name, destinations[path], remaining)
            remaining -= len(data)
            require(read_elf(data, path == HOOKS) == (247 if path == HOOKS else machine),
                    'El destino requiere otra arquitectura.')
            files[path] = data
        require(files and tar.next() is None, 'Inventario de archivos incorrecto.')
        require(not KERNEL_PAIR.intersection(files) or KERNEL_PAIR.issubset(files),
                'El loader y la política eBPF se mantienen juntos.')
        return dict(id=check_id(package['id']), origin=package['origin_version'], target=package['version'],
                    signer=fingerprint, package={name: sha(value) for name, value in inputs.items()},
                    after={name: sha(value) for name, value in files.items()}), files


def from_volume(root):
    return {name: regular(root / name, limit) for name, limit in LIMITS.items()}
