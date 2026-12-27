#!/usr/bin/python3 -I
"""Guided, offline whole-system recovery from trusted rescue media."""
from contextlib import contextmanager
import fcntl
import getpass
import json
import os
from pathlib import Path
import re
import stat
import subprocess
import sys
import tempfile
import warnings
import zlib

if __name__ == '__main__':
    sys.path.insert(0, str(Path(__file__).resolve().parent))
import l400_system_image as image
from l400_system_image import require

ENV = dict(PATH='/usr/sbin:/usr/bin:/sbin:/bin', LC_ALL='C', HOME='/')
SLOT = 'linux400.savsys.age'
DEVICE = re.compile(r'/dev/(?:(?:vd|sd|xvd)[a-z]{1,2}[0-9]{0,3}|nvme[0-9]+n[0-9]+(?:p[0-9]+)?)')
RUN = Path('/run/l400')


def run(*command):
    return subprocess.check_output(command, stdin=subprocess.DEVNULL, env=ENV, timeout=90, text=True).strip()


def rescue_only():
    require(os.geteuid() == 0 and (RUN / 'boot-mode').read_text().strip() == 'rescue'
            and 'l400.rescue=1' in Path('/proc/cmdline').read_text().split()
            and not os.path.lexists('/etc/l400/installed') and not os.path.lexists(RUN / 'runtime.sock'),
            'Boot the rescue medium with all services stopped.')


def inspect_device(device, whole=False):
    require(DEVICE.fullmatch(str(device)) and device.resolve(strict=True) == device
            and stat.S_ISBLK(device.lstat().st_mode), 'Select the actual device from the list.')
    kind = run('lsblk', '-dno', 'TYPE', device)
    require(kind == 'disk' or (kind == 'part' and not whole), 'Unsupported device type.')
    require(not run('lsblk', '-nro', 'MOUNTPOINTS', device), 'A file system is mounted or swap is active.')
    for entry in run('lsblk', '-nro', 'KNAME', device).splitlines():
        require(not any((Path('/sys/class/block') / entry / 'holders').iterdir()), 'Device in use.')
    if kind == 'part':
        return Path('/dev') / run('lsblk', '-dno', 'PKNAME', device)
    return device


def geometry(device):
    return (int(run('blockdev', '--getsize64', device)), int(run('blockdev', '--getss', device)))


@contextmanager
def mounted(device, writable=False):
    options = ('rw' if writable else 'ro,noload') + ',noexec,nosuid,nodev'
    # A busy mount must never be traversed by recursive temporary cleanup.
    root = Path(tempfile.mkdtemp(dir=RUN))
    try:
        run('mount', '-t', 'ext4', '-o', options, device, root)
        try:
            require(root.is_mount() and root.stat().st_dev == device.stat().st_rdev, 'Unexpected mount.')
            yield root
        finally:
            run('umount', root)
    finally:
        if not root.is_mount():
            root.rmdir()


def installed_file(root, name):
    path = root / name
    require(path.resolve(strict=True) == path, 'Link detected in the installation.')
    info = path.lstat()
    require(stat.S_ISREG(info.st_mode) and info.st_uid == 0 and not info.st_mode & 0o022
            and info.st_nlink == 1 and info.st_size < 4096, 'Untrusted installation file.')
    return path.read_text().strip()


def inventory(disk):
    inspect_device(disk, whole=True)
    size, sector = geometry(disk)
    table = json.loads(run('sfdisk', '--json', disk))['partitiontable']
    parts = table['partitions']
    prefix = str(disk) + ('p' if disk.name[-1].isdigit() else '')
    require(table['label'] == 'gpt' and table['device'] == str(disk) and table['sectorsize'] == sector
            and len(parts) in (2, 3) and [p['node'] for p in parts] == [
                prefix + str(i + 1) for i in range(len(parts))]
            and [p['name'] for p in parts] == ['LINUX400-EFI', 'LINUX400-ROOT', 'LINUX400-CATALOG'][:len(parts)],
            'A complete GPT disk created by the Linux/400 installer is required.')
    with mounted(Path(parts[1]['node'])) as root:
        marker = installed_file(root, 'etc/l400/installed')
        label = installed_file(root, 'opt/l400/profile')
        profile = label.removeprefix('artifact_profile=')
        require(marker == 'installed-pg19' and label.startswith('artifact_profile=') and
                (profile == 'full') == (len(parts) == 3), 'Incorrect installation profile.')
        identifier = installed_file(root, 'etc/l400/postgres.id')
        data = root / 'var/lib/l400/pg19'
        require(data.resolve(strict=True) == data and not os.path.lexists(data / 'postmaster.pid'),
                'PostgreSQL did not shut down cleanly.')
        control = run('/usr/libexec/postgresql19/pg_controldata', data)
        require(re.findall(r'^Database system identifier:\s*([0-9]+)$', control, re.M) == [identifier]
                and re.findall(r'^Database cluster state:\s*([^\n]+)$', control, re.M) == ['shut down'],
                'Check the PostgreSQL shutdown and cluster identity.')
        guid = None
        if profile == 'full':
            import l400_installed_storage as storage
            pool, guid, partition = storage.parse_record(installed_file(root, 'etc/l400/catalog.zfs') + '\n')
            require(partition == parts[2]['uuid'].lower(), 'Incorrect catalog partition.')
            labels = run('zdb', '-l', parts[2]['node'])
            for field, expected in [('name', repr(pool)), ('pool_guid', guid), ('state', '1')]:
                require(set(re.findall(r'^    ' + field + r': (\S+)$', labels, re.M)) == {expected},
                        'Could not verify that the installation pool was exported.')
        else:
            require(not os.path.lexists(root / 'etc/l400/catalog.zfs') and (root / 'l400/QSYS').is_dir(),
                    'Incomplete local catalog.')
    return image.validate(dict(disk_bytes=size, sector_bytes=sector, disk_guid=table['id'].lower(),
                               profile=profile, postgres_id=identifier, pool_guid=guid))


@contextmanager
def vault(device, system, write):
    require(inspect_device(device) != system and run('blkid', '-s', 'LABEL', '-o', 'value', device) == 'L400SAVE',
            'Use a separate ext4 volume labeled L400SAVE.')
    with mounted(device, writable=write) as root:
        yield root / SLOT


@contextmanager
def exclusive(disk, write):
    inspect_device(disk, whole=True)
    fd = os.open(disk, (os.O_RDWR if write else os.O_RDONLY) | os.O_NOFOLLOW | os.O_EXCL)
    with os.fdopen(fd, 'r+b' if write else 'rb') as stream:
        info = os.fstat(fd)
        require(stat.S_ISBLK(info.st_mode) and info.st_rdev == disk.lstat().st_rdev,
                'The selected disk changed.')
        yield stream


def save(disk, medium, recipient):
    rescue_only()
    metadata = inventory(disk)
    with vault(medium, disk, True) as path, exclusive(disk, False) as source:
        pin = image.save(source, metadata, path, recipient)
    return metadata, pin


def recover(disk, medium, pin, identity, confirm=None):
    rescue_only()
    if disk:
        inspect_device(disk, whole=True)
    with vault(medium, disk, False) as path, image.verified(
            path, pin, identity, geometry(disk) if disk else None) as (metadata, restore):
        if disk:
            require(confirm and confirm(metadata, disk), 'Restore canceled.')
            with exclusive(disk, True) as target:
                restore(target)
            run('blockdev', '--rereadpt', disk)
            require(inventory(disk) == metadata, 'Final identity check failed. Do not boot this disk.')
        return metadata


def console():
    rescue_only()
    require(os.isatty(0) and os.isatty(1), 'Console access required.')
    print('Recover Linux/400 from an ext4 volume labeled L400SAVE.')
    print('SAVSYS saves the entire disk after shutdown. It requires the public key from age-keygen.')
    print('VERIFY checks the encrypted backup. RSTSYS requires an empty disk of the same size and sector size.')
    print('The backup preserves profiles, host keys and disk identifiers.')
    print('Disconnect the original disk before restoring. Never connect both installations at once.')
    print(run('lsblk', '-po', 'NAME,SIZE,TYPE,FSTYPE,LABEL,MOUNTPOINT'))
    import l400_upgrade_catalog as commands
    print(f'UPDSYS restores to an empty disk and upgrades CMD {commands.PREVIOUS[0]} or {commands.RC18[0]} '
          f'to {commands.CURRENT[0]} and SQL catalog 7 or 8 to 8.')
    print('Keep the previous disk disconnected. To roll back, use that disk or restore the previous backup.')
    action = input('SAVSYS / VERIFY / RSTSYS / UPDSYS (Enter to cancel): ').strip().upper()
    if not action:
        return
    require(action in ('SAVSYS', 'VERIFY', 'RSTSYS', 'UPDSYS'), 'Select a listed operation.')
    medium = Path(input('Backup volume: ').strip())
    disk = None if action == 'VERIFY' else Path(input('System disk: ').strip())
    if action == 'SAVSYS':
        recipient = input('Public age1pq1 key: ').strip()
        expected = f'SAVSYS {disk} {medium}'
        require(input(f'Type {expected} to confirm: ') == expected, 'Backup canceled.')
        metadata, pin = save(disk, medium, recipient)
        print('Store this SHA-256 digest separately:', pin)
    else:
        pin = input('Backup SHA-256 digest: ').strip().lower()
        with warnings.catch_warnings():
            warnings.simplefilter('error', getpass.GetPassWarning)
            identity = getpass.getpass('Private recovery key: ').strip()

        def confirmed(items, target):
            print('Verified source', json.dumps(items, sort_keys=True))
            expected = f'{action} {target}'
            return input(f'Type {expected} to confirm: ') == expected

        if action == 'UPDSYS':
            import l400_upgrade
            metadata = l400_upgrade.migrate(disk, medium, pin, identity, confirmed)
            print('Upgrade staged. Confirm migration at the first IPL before starting work.')
        else:
            metadata = recover(disk, medium, pin, identity, confirmed)
    print(action, 'completed.', json.dumps(metadata, sort_keys=True))


if __name__ == '__main__':
    os.umask(0o077)
    try:
        with (RUN / 'recovery.lock').open('a') as lock:
            fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
            console()
    except (ValueError, TypeError, KeyError, EOFError, OSError, RuntimeError, subprocess.SubprocessError,
            getpass.GetPassWarning, zlib.error) as error:
        print('Recovery incomplete.', error, file=sys.stderr)
        raise SystemExit(1)
