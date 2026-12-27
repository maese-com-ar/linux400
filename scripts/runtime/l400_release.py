"""Read a distribution label without changing the numeric maintenance level."""
import os
from pathlib import Path
import re
import stat
import sys


def _line(path):
    flags = os.O_RDONLY | os.O_CLOEXEC | os.O_NOFOLLOW | os.O_NONBLOCK
    with os.fdopen(os.open(path, flags), 'rb') as stream:
        info = os.fstat(stream.fileno())
        if (not stat.S_ISREG(info.st_mode) or info.st_nlink != 1
                or info.st_uid != os.geteuid() or info.st_mode & 0o7022
                or not 1 < info.st_size <= 64):
            raise ValueError('Invalid release metadata')
        data = stream.read(65)
        if len(data) != info.st_size or not data.endswith(b'\n'):
            raise ValueError('Incomplete release metadata')
        return data[:-1].decode('ascii')


def label(directory, *, expected=None):
    base = _line(directory / 'base-version')
    number = r'(?:0|[1-9][0-9]{0,5})'
    if (not re.fullmatch(rf'{number}\.{number}\.{number}', base)
            or expected is not None and base != expected):
        raise ValueError('Invalid maintenance level')
    try:
        release = _line(directory / 'release-version')
    except FileNotFoundError:
        # Old media carried only the maintenance level.
        if expected is None:
            return base
        raise
    if not re.fullmatch(re.escape(base) + r'(?:-(?:alpha|alfa|beta|rc)\.[1-9][0-9]*)?', release):
        raise ValueError('Distribution label differs from the maintenance level')
    return release


if __name__ == '__main__':
    print(label(Path(sys.argv[1])))
