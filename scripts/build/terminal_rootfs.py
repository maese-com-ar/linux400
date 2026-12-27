"""Freeze a fresh unprivileged media tree for the SSH image."""
import io
import os
from pathlib import Path
import stat
import sys
import tarfile

sys.path.insert(0, str(Path(__file__).resolve().parent))
from container_policy import rescue


def read_helper(path):
    # The same execute-only helper is preserved in the ISO. Read it from
    # a private stage, restore its mode before archiving anything, and
    # never follow a replacement name or a link into the host.
    fd = os.open(path, os.O_PATH | os.O_NOFOLLOW)
    try:
        info = os.fstat(fd)
        if (not stat.S_ISREG(info.st_mode) or info.st_nlink != 1
                or info.st_uid != os.geteuid() or stat.S_IMODE(info.st_mode) != 0o4111
                or not 0 < info.st_size <= 1024 * 1024):
            raise ValueError('Unexpected staged BusyBox helper')
        pinned = Path(f'/proc/self/fd/{fd}')
        try:
            pinned.chmod(0o500)
            with pinned.open('rb') as stream:
                data = stream.read(info.st_size + 1)
        finally:
            pinned.chmod(0o4111)
        if len(data) != info.st_size or not os.path.samestat(info, path.lstat()):
            raise ValueError('BusyBox helper changed while packing')
        return data
    finally:
        os.close(fd)


def package(root, destination):
    if (root.is_symlink() or root.resolve() == Path('/') or (root / 'bin').is_symlink()
            or not root.is_dir() or destination.resolve().is_relative_to(root.resolve())):
        raise ValueError('Use a separate output and an ordinary distribution stage')
    for name in ('l400', 'var/lib/l400', 'etc/l400', 'root/.ssh', 'etc/ssh'):
        path = root / name
        if path.resolve() != root.resolve() / name or path.is_mount():
            raise ValueError('Indirect or mounted runtime state directory')
        if not path.exists():
            continue
        if name == 'etc/ssh':
            if any(path.glob('ssh_host_*')):
                raise ValueError('SSH host keys in stage')
        elif name in ('etc/l400', 'root/.ssh') or any(path.iterdir()):
            raise ValueError('Private runtime state in stage')
    helper = root / 'bin/bbsuid'
    data = read_helper(helper) if helper.exists() or helper.is_symlink() else None

    def normalize(member):
        path = Path(member.name)
        if path == Path('bin/bbsuid') or rescue(member.name):
            return None
        if not (member.isfile() or member.isdir() or member.issym() or member.islnk()):
            raise ValueError('Unexpected special file in media tree')
        # Match the all-root SquashFS image, including hardlinked tools.
        member.uid = member.gid = 0
        member.uname = member.gname = ''
        return member

    with destination.open('xb') as output, tarfile.open(fileobj=output, mode='w') as archive:
        archive.add(root, arcname='.', filter=normalize)
        if data is not None:
            member = archive.gettarinfo(str(helper), arcname='./bin/bbsuid')
            if not member.isfile() or stat.S_IMODE(member.mode) != 0o4111 or member.size != len(data):
                raise ValueError('Unexpected BusyBox helper in media tree')
            member.uid = member.gid = 0
            member.uname = member.gname = ''
            archive.addfile(member, io.BytesIO(data))


if __name__ == '__main__':
    package(Path(sys.argv[1]), Path(sys.argv[2]))
