#!/usr/bin/env python3
"""Install Waimanu Linux release metadata and the original distribution logo."""
from pathlib import Path
import argparse
import os
import sys
import tempfile

SOURCE = Path(__file__).resolve().parents[2]
# The builder runs Python with -I; explicitly admit this checkout's helper
# directory rather than relying on the current directory or PYTHONPATH.
sys.path.insert(0, str(SOURCE / 'scripts/build'))
from release_version import versions

LOGO = SOURCE / 'branding/waimanu-linux.png'
HOME = 'https://github.com/maese-com-ar/linux400-releases'


def write(root, name, data):
    target = root / name
    # Do not follow a staged distribution's symlink into the build host.
    if not target.parent.resolve().is_relative_to(root):
        raise ValueError(f'Invalid destination: {target}')
    target.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.NamedTemporaryFile(dir=target.parent, delete=False) as stream:
        staged = Path(stream.name)
        try:
            stream.write(data)
            stream.flush()
            os.fchmod(stream.fileno(), 0o644)
            os.replace(staged, target)
        finally:
            staged.unlink(missing_ok=True)


def stage(root):
    root = root.resolve(strict=True)
    if root == Path('/') or not root.is_dir():
        raise ValueError('Use a separate distribution staging root')
    _, version = versions(SOURCE)
    metadata = (
        'NAME="Waimanu Linux"\n'
        f'PRETTY_NAME="Waimanu Linux {version}"\n'
        'ID=waimanu\n'
        'ID_LIKE=alpine\n'
        f'VERSION="{version}"\n'
        f'VERSION_ID="{version}"\n'
        f'HOME_URL="{HOME}"\n'
        'LOGO=waimanu-linux\n'
    ).encode('ascii')
    write(root, 'usr/lib/os-release', metadata)
    # Keep the two standard os-release locations identical and regular.
    write(root, 'etc/os-release', metadata)
    write(root, 'usr/share/pixmaps/waimanu-linux.png', LOGO.read_bytes())


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('root', type=Path)
    stage(parser.parse_args().root)
