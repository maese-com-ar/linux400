"""Conservative, offline transition of the shared QSYS command definitions.

Only the private spare restored by l400_upgrade may be changed. An interrupted
copy is never considered resumable. Start from the original SAVSYS instead.
"""
from dataclasses import dataclass
import hashlib
import json
import os
from pathlib import Path
import re
import stat

from l400_system_image import require, sync_directory

# Frozen, public command definitions from the previous 0.2.0 installation.
# No account names, clock values, grants or object IDs enter this digest.
PREVIOUS = (103, 173, '7254f89f1e5b37c4ed9f70632654e3ef86fbb2d8f3f3704398acabeadb332add')
RC18 = (116, 190, '5749388b59445ff2957ee76c1e536827bf5e803e92c5eadef15c3334149867af')
CURRENT = (128, 199, 'bf1acc1216a2186af813eee612e793b48660d379742a3dba3faa11d922f57973')
COMMAND = 'user.l400.cmd.'
DEFINITIONS = {COMMAND + field for field in ('authority', 'params', 'schema', 'status', 'text')}


def fingerprint(definitions):
    data = json.dumps(definitions, sort_keys=True, separators=(',', ':')).encode()
    return hashlib.sha256(data).hexdigest()


def check_parent(directory):
    info = directory.lstat()
    require(directory.is_absolute() and directory.resolve(strict=True) == directory
            and stat.S_ISDIR(info.st_mode) and info.st_uid == os.geteuid()
            and not info.st_mode & 0o022
            and os.getxattr(directory, 'user.l400.objtype') == b'*LIB',
            'Se requiere la biblioteca QSYS original.')


def read_entry(path):
    info = path.lstat()
    require(stat.S_ISREG(info.st_mode) and not info.st_mode & 0o7022
            and info.st_uid == os.geteuid() and info.st_nlink == 1 and info.st_size == 0,
            'Objeto QSYS ocupado, enlazado o modificado.')
    attrs = {key: os.getxattr(path, key, follow_symlinks=False) for key in os.listxattr(path)}
    require(attrs.get('user.l400.objtype') == b'*CMD' and attrs.get('user.l400.objattr') == b'CMD'
            and re.fullmatch(b'[0-9a-f]{32}', attrs.get('user.l400.id', b''))
            and all(attrs.get('user.l400.' + key) for key in ('owner', 'owner_uid', 'auth', 'auth.manifest'))
            and {k for k in attrs if k.startswith(COMMAND)} == DEFINITIONS,
            'Faltan identidad, permisos o definición del comando.')
    return attrs


def definitions(entries):
    return {name: {key: attrs[key].decode() for key in DEFINITIONS}
            for name, attrs in entries.items()}


def validate(entries, expected):
    schema, count, digest = expected
    require(len(entries) == count
            and all(a[COMMAND + 'schema'] == str(schema).encode() for a in entries.values())
            and fingerprint(definitions(entries)) == digest,
            'Los comandos del sistema no coinciden con la versión declarada.')


@dataclass(frozen=True)
class Transition:
    qsys: Path
    before: dict
    after: dict
    source_schema: int

    def apply(self):
        check_parent(self.qsys)
        # Keep a descriptor on the same regular inode for the entire edit.
        for name, attrs in self.after.items():
            path = self.qsys / name
            old = self.before.get(name)
            flags = os.O_WRONLY | os.O_NOFOLLOW | os.O_NONBLOCK
            if old is None:
                flags |= os.O_CREAT | os.O_EXCL
            else:
                require(read_entry(path) == old, 'Cambió el catálogo después de la revisión.')
            fd = os.open(path, flags, 0o600)
            try:
                require(os.path.samestat(os.fstat(fd), path.lstat()), 'Cambió el objeto durante la migración.')
                for key, value in attrs.items():
                    if old is None or key in DEFINITIONS:
                        os.setxattr(fd, key, value, os.XATTR_CREATE if old is None else os.XATTR_REPLACE)
                os.fsync(fd)
            finally:
                os.close(fd)
            expected = attrs if old is None else old | {k: attrs[k] for k in DEFINITIONS}
            require(read_entry(path) == expected, 'Cambió la identidad o autoridad de un comando.')
        sync_directory(self.qsys)
        validate({n: read_entry(self.qsys / n) for n in self.after}, CURRENT)


def prepare(qsys, template):
    check_parent(qsys)
    check_parent(template)
    require(not qsys.samefile(template), 'El origen y el destino deben ser independientes.')
    after = {}
    for path in sorted(template.iterdir()):
        if os.getxattr(path, 'user.l400.objtype', follow_symlinks=False) == b'*CMD':
            require(re.fullmatch(r'[A-Z][A-Z0-9_]{0,62}', path.name), 'Nombre de comando incorrecto.')
            after[path.name] = read_entry(path)
    validate(after, CURRENT)
    before = {n: read_entry(qsys / n) for n in after if os.path.lexists(qsys / n)}
    schemas = {attrs[COMMAND + 'schema'] for attrs in before.values()}
    source = next((level for level in (PREVIOUS, RC18)
                   if schemas == {str(level[0]).encode()}), None)
    require(source is not None, 'Invalid or mixed source command levels.')
    validate(before, source)
    ids = {before.get(n, a)['user.l400.id'] for n, a in after.items()}
    require(len(ids) == len(after), 'Identidad de comando repetida.')
    return Transition(qsys, before, after, source[0])
