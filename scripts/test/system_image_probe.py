"""Privileged operations are confined to the three serial-bound QEMU test disks."""
import json
import os
from pathlib import Path
import subprocess
import sys

sys.path.insert(0, '/opt/l400/scripts/runtime')
import l400_recovery as recovery
from l400_system_image import require

SYSTEM, MEDIUM, MEMORY = map(Path, ('/dev/vda', '/dev/vdb', '/dev/vdc'))


def check_fixture(ticket, phase):
    require(Path('/sys/class/dmi/id/product_uuid').read_text().strip() == ticket
            and Path('/run/probe/uuid').read_text().strip() == ticket
            and set(os.listdir('/sys/class/net')) == {'lo'}
            and f'l400.test={ticket}' in Path('/proc/cmdline').read_text().split()
            and phase in ('save', 'restore', 'upgrade'), 'Wrong recovery test environment')
    reference = 'l400.dr=reference' in Path('/proc/cmdline').read_text().split()
    disk, medium = (48, 32) if reference else (16, 6)
    for device, label, size in [(SYSTEM, phase, disk * 1024**3), (MEDIUM, 'savefile', medium * 1024**3),
                                (MEMORY, 'memory', 1024**2)]:
        require(recovery.geometry(device) == (size, 512)
                and (Path('/sys/class/block') / device.name / 'serial').read_text().strip() == label + ticket[:10],
                'Wrong recovery test disk')
        recovery.inspect_device(device, whole=True)
    require(MEMORY.read_bytes().split(b'\0', 1)[0] == ticket.encode(), 'Wrong memory transfer device')


def credentials():
    key = subprocess.check_output(['/usr/bin/age-keygen'], stderr=subprocess.DEVNULL, timeout=20)
    recipient = subprocess.check_output(['/usr/bin/age-keygen', '-y'], input=key, timeout=20).decode().strip()
    return recipient, key.decode().splitlines()[-1]


def execute(phase):
    ticket = Path('/run/probe/uuid').read_text().strip()
    recovery.rescue_only()
    check_fixture(ticket, phase)
    if phase == 'save':
        require(recovery.run('blockdev', '--getro', SYSTEM) == '1'
                and not recovery.run('lsblk', '-dno', 'FSTYPE', MEDIUM), 'Expected a private blank test medium')
        recovery.run('mkfs.ext4', '-q', '-L', 'L400SAVE', MEDIUM)
        recipient, secret = credentials()
        metadata, pin = recovery.save(SYSTEM, MEDIUM, recipient)
        with MEMORY.open('r+b') as transfer:
            transfer.seek(512)
            transfer.write((pin + '\n' + secret + '\n').encode())
            transfer.flush()
            os.fsync(transfer.fileno())
        print('PASS encrypted SAVSYS after a clean database checkpoint')
    else:
        require(recovery.run('blockdev', '--getro', MEDIUM) == '1', 'Backup volume must be read-only')
        with MEMORY.open('rb') as transfer:
            transfer.seek(512)
            pin, secret = [transfer.readline(300).decode().strip() for _ in range(2)]
        wrong = credentials()[1]
        for fingerprint, identity in [(pin, wrong), ('0' * 64, secret)]:
            try:
                recovery.recover(SYSTEM, MEDIUM, fingerprint, identity)
            except ValueError as exc:
                require(str(exc) in ('Copia o dispositivo truncado.', 'La huella de la copia cambió.'),
                        'Unexpected failure during preflight')
            else:
                raise AssertionError('Recovery accepted the wrong identity or digest')
        print('PASS mismatched pin and incorrect identity rejected before any target write')
        if phase == 'upgrade':
            import l400_upgrade
            metadata = l400_upgrade.migrate(SYSTEM, MEDIUM, pin, secret, lambda items, path: path == SYSTEM)
            print('PASS UPDSYS on an independent spare with pending IPL and prior SAVSYS intact')
        else:
            metadata = recovery.recover(SYSTEM, MEDIUM, pin, secret, lambda items, path: path == SYSTEM)
            print('PASS RSTSYS on a blank disk with both partition tables verified')
    print('L400-IMAGE-OK ' + json.dumps(dict(phase=phase, uuid=ticket, metadata=metadata, pin=pin)))


if __name__ == '__main__':
    execute(Path('/run/probe/phase').read_text().strip())
