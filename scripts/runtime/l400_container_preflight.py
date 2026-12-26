#!/usr/bin/env python3
"""Reject unsafe container data paths before bootstrap can populate them.

This is a startup barrier, not a replacement for the runtime's own admission.
No existing file's owner or permissions are changed, including mounted data.
"""
import os
from pathlib import Path
import stat
import sys


def validate(path):
    metadata = path.lstat()
    if (not stat.S_ISDIR(metadata.st_mode) or metadata.st_uid != os.geteuid()
            or stat.S_IMODE(metadata.st_mode) & 0o077):
        raise ValueError(f'Private non-symlink directory owned by runtime UID required: {path}')


def prepare_paths(paths, socket_path=None):
    paths = [Path(path) for path in paths]
    if len(paths) != 2 or any(not path.is_absolute() or '..' in path.parts for path in paths):
        raise ValueError('Absolute catalog and run directories without parent traversal required')
    if socket_path is not None:
        socket_path = Path(socket_path)
        if not socket_path.is_absolute() or '..' in socket_path.parts or socket_path.parent != paths[1]:
            raise ValueError('Runtime socket must be a direct child of the validated run directory')
        if socket_path.exists() or socket_path.is_symlink():
            metadata = socket_path.lstat()
            if not stat.S_ISSOCK(metadata.st_mode) or metadata.st_uid != os.geteuid():
                raise ValueError('Existing runtime socket path is occupied by an unsafe entry')
    for path in paths:
        for ancestor in path.parents:
            if ancestor.is_symlink():
                raise ValueError(f'Symlinked container data ancestor is not supported: {ancestor}')
    # Check every EXISTING path before creating any missing path.
    for path in paths:
        if path.exists() or path.is_symlink():
            validate(path)
    for path in paths:
        if not path.exists():
            path.mkdir(mode=0o700, parents=True, exist_ok=False)
        validate(path)


if __name__ == '__main__':
    try:
        if len(sys.argv) != 4:
            raise ValueError('Exactly catalog, run directory and socket path required')
        prepare_paths(sys.argv[1:3], sys.argv[3])
    except (OSError, ValueError) as error:
        raise SystemExit(f'Linux/400 container preflight: {error}')
