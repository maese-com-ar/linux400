#!/usr/bin/python3 -I
"""Physical rescue console for offline maintenance of an installed system."""
from contextlib import contextmanager
import fcntl
import json
import os
from pathlib import Path
import subprocess
import sys
import tarfile

if __name__ == '__main__':
    sys.path.insert(0, str(Path(__file__).resolve().parent))
import l400_maintenance as maintenance
import l400_recovery as recovery
from l400_ptf_payload import from_volume
from l400_system_image import require


@contextmanager
def offline(disk, writable):
    recovery.rescue_only()
    metadata = recovery.inventory(disk)
    rootfs = Path(str(disk) + ('p2' if disk.name[-1].isdigit() else '2'))
    with recovery.mounted(rootfs, writable=writable) as root, maintenance.opened(root) as session:
        require(session.profile == metadata['profile'], 'The system profile changed.')
        yield session


def read_package(disk, device):
    recovery.rescue_only()
    require(recovery.inspect_device(device) != disk
            and recovery.run('blkid', '-s', 'LABEL', '-o', 'value', device) == 'L400PTF',
            'Use a separate ext4 volume labeled L400PTF.')
    with recovery.mounted(device) as root:
        return from_volume(root)


def show(session):
    report = session.report()
    print('Profile', report['profile'], 'Confirmed version', report['version'])
    for entry in session.state['active']:
        print('Active', entry['id'], entry['origin'], '→', entry['target'], 'Signer', entry['signer'])
    for key, description in (('loaded', 'Loaded'), ('scheduled', 'Scheduled'),
                             ('transition', 'Pending IPL'), ('trust', 'Keys'), ('audit', 'Recent events')):
        if report[key]:
            print(description, json.dumps(report[key], ensure_ascii=True, sort_keys=True))


def console():
    recovery.rescue_only()
    require(os.isatty(0) and os.isatty(1), 'Console access required.')
    print('Signed maintenance requires a clean shutdown and a verified system backup.')
    print('DSPPTF displays status. LODPTF loads a patch. APYPTF applies it. RMVPTF removes the latest level.')
    print('CANCEL rolls back a pending transition. TRUST and REVOKE manage trusted fingerprints.')
    print(recovery.run('lsblk', '-po', 'NAME,SIZE,TYPE,FSTYPE,LABEL,MOUNTPOINT'))
    action = input('Operation (Enter to return): ').strip().upper()
    if not action:
        return
    require(action in {'DSPPTF', 'TRUST', 'REVOKE', 'LODPTF', 'APYPTF', 'RMVPTF', 'CANCEL'},
            'Select a listed operation.')
    disk = Path(input('System disk: ').strip())
    recovery.inspect_device(disk, whole=True)
    package = None
    if action == 'LODPTF':
        package = read_package(disk, Path(input('L400PTF maintenance volume: ').strip()))
    with offline(disk, action != 'DSPPTF') as session:
        show(session)
        if action == 'DSPPTF':
            return
        confirmation = f'{action} {disk}'
        if action in ('TRUST', 'REVOKE'):
            print('Verify the SHA-256 digest of the DER-encoded Ed25519 public key through an independent channel.')
            fingerprint = input('Signer fingerprint: ').strip().lower()
            confirmation += ' ' + fingerprint
        if action in ('APYPTF', 'RMVPTF'):
            identifier = input('PTF identifier: ').strip().upper()
            timing = input('NOW or IPL: ').strip().upper()
            require(timing in ('NOW', 'IPL'), 'Invalid application time.')
            confirmation += f' {identifier} {timing}'
        require(input(f'Type {confirmation} to confirm: ') == confirmation, 'Operation canceled.')
        if action in ('TRUST', 'REVOKE'):
            session.signer(fingerprint, action == 'REVOKE')
        elif action == 'LODPTF':
            session.load(package)
        elif action == 'CANCEL':
            session.cancel()
        else:
            session.change(action, identifier, timing == 'IPL')
            print('The new level remains pending until service checks pass at the next IPL.')
        show(session)


if __name__ == '__main__':
    os.umask(0o077)
    try:
        with (recovery.RUN / 'recovery.lock').open('a') as lock:
            fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
            console()
    except (ValueError, TypeError, KeyError, EOFError, OSError, RuntimeError, subprocess.SubprocessError,
            tarfile.TarError) as error:
        print('Maintenance incomplete.', error, file=sys.stderr)
        raise SystemExit(1)
