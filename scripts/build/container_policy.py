"""Keep rescue programs out of all image layers, including numeric-owner inputs."""
from pathlib import Path, PurePosixPath
import re
import sys
import tarfile


def rescue(name):
    return PurePosixPath(name).name in ('age', 'age-keygen', 'age-inspect', 'age-plugin-batchpass')


def inspect_layer(source, destination=None):
    for member in source:
        path = PurePosixPath(member.name)
        if path.is_absolute() or '..' in path.parts:
            raise ValueError('Unsafe layer path')
        if rescue(member.name):
            if destination and member.isfile():
                continue
            raise ValueError(f'Rescue program in container: {member.name}')
        if member.islnk() and rescue(member.linkname):
            raise ValueError('Hardlink to a recovery program')
        data = source.extractfile(member) if member.isfile() else None
        if str(path) in ('lib/apk/db/installed', 'usr/lib/apk/db/installed', 'etc/apk/world'):
            if not data or member.size > 32 * 1024**2:
                raise ValueError('Invalid package database')
            import io
            raw = data.read()
            if re.search(rb'(?m)^(?:P:|o:)?age(?:[=<>~@]|$)', raw):
                raise ValueError('Obsolete age APK found, rebuild the ISO staging tree')
            data = io.BytesIO(raw)
        if destination:
            destination.addfile(member, data)


def filter_archive(source, destination):
    with tarfile.open(source, 'r:') as src, tarfile.open(destination, 'x:') as dst:
        inspect_layer(src, dst)


if __name__ == '__main__':
    filter_archive(Path(sys.argv[1]), Path(sys.argv[2]))
