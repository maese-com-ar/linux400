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
        require(session.profile == metadata['profile'], 'El perfil del sistema cambió.')
        yield session


def read_package(disk, device):
    recovery.rescue_only()
    require(recovery.inspect_device(device) != disk
            and recovery.run('blkid', '-s', 'LABEL', '-o', 'value', device) == 'L400PTF',
            'Use un volumen ext4 separado con etiqueta L400PTF.')
    with recovery.mounted(device) as root:
        return from_volume(root)


def show(session):
    report = session.report()
    print('Perfil', report['profile'], 'Versión confirmada', report['version'])
    for entry in session.state['active']:
        print('Activa', entry['id'], entry['origin'], '→', entry['target'], 'Firmante', entry['signer'])
    for key, description in (('loaded', 'Cargada'), ('scheduled', 'Programada'),
                             ('transition', 'Pendiente de IPL'), ('trust', 'Claves'), ('audit', 'Eventos recientes')):
        if report[key]:
            print(description, json.dumps(report[key], ensure_ascii=True, sort_keys=True))


def console():
    recovery.rescue_only()
    require(os.isatty(0) and os.isatty(1), 'Se requiere la consola.')
    print('Mantenimiento firmado. Requiere apagado limpio y una copia verificada del sistema.')
    print('DSPPTF consulta. LODPTF carga. APYPTF aplica. RMVPTF retira el último nivel.')
    print('CANCEL revierte una transición pendiente. TRUST y REVOKE administran huellas de confianza.')
    print(recovery.run('lsblk', '-po', 'NAME,SIZE,TYPE,FSTYPE,LABEL,MOUNTPOINT'))
    action = input('Operación (Enter para volver): ').strip().upper()
    if not action:
        return
    require(action in {'DSPPTF', 'TRUST', 'REVOKE', 'LODPTF', 'APYPTF', 'RMVPTF', 'CANCEL'},
            'Elija una operación de la lista.')
    disk = Path(input('Disco del sistema: ').strip())
    recovery.inspect_device(disk, whole=True)
    package = None
    if action == 'LODPTF':
        package = read_package(disk, Path(input('Volumen de mantenimiento L400PTF: ').strip()))
    with offline(disk, action != 'DSPPTF') as session:
        show(session)
        if action == 'DSPPTF':
            return
        confirmation = f'{action} {disk}'
        if action in ('TRUST', 'REVOKE'):
            print('Verifique por un canal independiente el SHA-256 de la clave pública Ed25519 en DER.')
            fingerprint = input('Huella del firmante: ').strip().lower()
            confirmation += ' ' + fingerprint
        if action in ('APYPTF', 'RMVPTF'):
            identifier = input('Identificador PTF: ').strip().upper()
            timing = input('AHORA o IPL: ').strip().upper()
            require(timing in ('AHORA', 'IPL'), 'Momento de aplicación incorrecto.')
            confirmation += f' {identifier} {timing}'
        require(input(f'Confirme con {confirmation}: ') == confirmation, 'Operación cancelada.')
        if action in ('TRUST', 'REVOKE'):
            session.signer(fingerprint, action == 'REVOKE')
        elif action == 'LODPTF':
            session.load(package)
        elif action == 'CANCEL':
            session.cancel()
        else:
            session.change(action, identifier, timing == 'IPL')
            print('El nuevo nivel queda pendiente hasta la comprobación de servicios en el próximo IPL.')
        show(session)


if __name__ == '__main__':
    os.umask(0o077)
    try:
        with (recovery.RUN / 'recovery.lock').open('a') as lock:
            fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
            console()
    except (ValueError, TypeError, KeyError, EOFError, OSError, RuntimeError, subprocess.SubprocessError,
            tarfile.TarError) as error:
        print('Mantenimiento sin completar.', error, file=sys.stderr)
        raise SystemExit(1)
