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
            'Inicie el medio de rescate sin servicios activos.')


def inspect_device(device, whole=False):
    require(DEVICE.fullmatch(str(device)) and device.resolve(strict=True) == device
            and stat.S_ISBLK(device.lstat().st_mode), 'Se requiere el dispositivo real de la lista.')
    kind = run('lsblk', '-dno', 'TYPE', device)
    require(kind == 'disk' or (kind == 'part' and not whole), 'Tipo de dispositivo no admitido.')
    require(not run('lsblk', '-nro', 'MOUNTPOINTS', device), 'Hay un sistema de archivos montado o swap activo.')
    for entry in run('lsblk', '-nro', 'KNAME', device).splitlines():
        require(not any((Path('/sys/class/block') / entry / 'holders').iterdir()), 'Dispositivo en uso.')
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
            require(root.is_mount() and root.stat().st_dev == device.stat().st_rdev, 'Montaje inesperado.')
            yield root
        finally:
            run('umount', root)
    finally:
        if not root.is_mount():
            root.rmdir()


def installed_file(root, name):
    path = root / name
    require(path.resolve(strict=True) == path, 'Se detectó un enlace en la instalación.')
    info = path.lstat()
    require(stat.S_ISREG(info.st_mode) and info.st_uid == 0 and not info.st_mode & 0o022
            and info.st_nlink == 1 and info.st_size < 4096, 'Archivo de instalación no confiable.')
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
            'Se requiere un disco GPT completo creado por el instalador Linux/400.')
    with mounted(Path(parts[1]['node'])) as root:
        marker = installed_file(root, 'etc/l400/installed')
        label = installed_file(root, 'opt/l400/profile')
        profile = label.removeprefix('artifact_profile=')
        require(marker == 'installed-pg19' and label.startswith('artifact_profile=') and
                (profile == 'full') == (len(parts) == 3), 'Perfil de instalación incorrecto.')
        identifier = installed_file(root, 'etc/l400/postgres.id')
        data = root / 'var/lib/l400/pg19'
        require(data.resolve(strict=True) == data and not os.path.lexists(data / 'postmaster.pid'),
                'PostgreSQL no se detuvo correctamente.')
        control = run('/usr/libexec/postgresql19/pg_controldata', data)
        require(re.findall(r'^Database system identifier:\s*([0-9]+)$', control, re.M) == [identifier]
                and re.findall(r'^Database cluster state:\s*([^\n]+)$', control, re.M) == ['shut down'],
                'Verifique el cierre de PostgreSQL y la identidad del clúster.')
        guid = None
        if profile == 'full':
            import l400_installed_storage as storage
            pool, guid, partition = storage.parse_record(installed_file(root, 'etc/l400/catalog.zfs') + '\n')
            require(partition == parts[2]['uuid'].lower(), 'Partición del catálogo incorrecta.')
            labels = run('zdb', '-l', parts[2]['node'])
            for field, expected in [('name', repr(pool)), ('pool_guid', guid), ('state', '1')]:
                require(set(re.findall(r'^    ' + field + r': (\S+)$', labels, re.M)) == {expected},
                        'No se comprobó la exportación del pool de la instalación.')
        else:
            require(not os.path.lexists(root / 'etc/l400/catalog.zfs') and (root / 'l400/QSYS').is_dir(),
                    'Catálogo local incompleto.')
    return image.validate(dict(disk_bytes=size, sector_bytes=sector, disk_guid=table['id'].lower(),
                               profile=profile, postgres_id=identifier, pool_guid=guid))


@contextmanager
def vault(device, system, write):
    require(inspect_device(device) != system and run('blkid', '-s', 'LABEL', '-o', 'value', device) == 'L400SAVE',
            'Use un volumen ext4 independiente con etiqueta L400SAVE.')
    with mounted(device, writable=write) as root:
        yield root / SLOT


@contextmanager
def exclusive(disk, write):
    inspect_device(disk, whole=True)
    fd = os.open(disk, (os.O_RDWR if write else os.O_RDONLY) | os.O_NOFOLLOW | os.O_EXCL)
    with os.fdopen(fd, 'r+b' if write else 'rb') as stream:
        info = os.fstat(fd)
        require(stat.S_ISBLK(info.st_mode) and info.st_rdev == disk.lstat().st_rdev,
                'El disco seleccionado cambió.')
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
            require(confirm and confirm(metadata, disk), 'Restauración cancelada.')
            with exclusive(disk, True) as target:
                restore(target)
            run('blockdev', '--rereadpt', disk)
            require(inventory(disk) == metadata, 'El control final de identidad falló. No inicie este disco.')
        return metadata


def console():
    rescue_only()
    require(os.isatty(0) and os.isatty(1), 'Se requiere la consola.')
    print('Recuperación de Linux/400 desde un volumen ext4 con etiqueta L400SAVE.')
    print('SAVSYS guarda el disco completo tras el apagado. Requiere la clave pública de age-keygen.')
    print('VERIFICAR verifica la copia cifrada. RSTSYS exige un disco vacío del mismo tamaño y sector.')
    print('La copia conserva los perfiles, las claves del equipo y los identificadores de disco.')
    print('Para restaurar, desconecte el original. No conecte ambas instalaciones al mismo tiempo.')
    print(run('lsblk', '-po', 'NAME,SIZE,TYPE,FSTYPE,LABEL,MOUNTPOINT'))
    import l400_upgrade_catalog as commands
    print(f'UPDSYS restaura en un disco vacío y migra CMD {commands.PREVIOUS[0]} o {commands.RC18[0]} '
          f'a {commands.CURRENT[0]} y catálogo SQL 7 u 8 a 8.')
    print('Conserve el disco anterior desconectado. Para volver atrás use ese disco o restaure la copia previa.')
    action = input('SAVSYS / VERIFICAR / RSTSYS / UPDSYS (Enter para cancelar): ').strip().upper()
    if not action:
        return
    require(action in ('SAVSYS', 'VERIFICAR', 'RSTSYS', 'UPDSYS'), 'Seleccione una operación de la lista.')
    medium = Path(input('Volumen de copias: ').strip())
    disk = None if action == 'VERIFICAR' else Path(input('Disco del sistema: ').strip())
    if action == 'SAVSYS':
        recipient = input('Clave pública age1pq1: ').strip()
        expected = f'SAVSYS {disk} {medium}'
        require(input(f'Confirme con {expected}: ') == expected, 'Copia cancelada.')
        metadata, pin = save(disk, medium, recipient)
        print('Conserve esta huella SHA-256 por separado:', pin)
    else:
        pin = input('Huella SHA-256 de la copia: ').strip().lower()
        with warnings.catch_warnings():
            warnings.simplefilter('error', getpass.GetPassWarning)
            identity = getpass.getpass('Clave privada de recuperación: ').strip()

        def confirmed(items, target):
            print('Origen verificado', json.dumps(items, sort_keys=True))
            expected = f'{action} {target}'
            return input(f'Confirme con {expected}: ') == expected

        if action == 'UPDSYS':
            import l400_upgrade
            metadata = l400_upgrade.migrate(disk, medium, pin, identity, confirmed)
            print('Actualización preparada. Confirme la migración en el primer IPL antes de trabajar.')
        else:
            metadata = recover(disk, medium, pin, identity, confirmed)
    print(action, 'completado.', json.dumps(metadata, sort_keys=True))


if __name__ == '__main__':
    os.umask(0o077)
    try:
        with (RUN / 'recovery.lock').open('a') as lock:
            fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
            console()
    except (ValueError, TypeError, KeyError, EOFError, OSError, RuntimeError, subprocess.SubprocessError,
            getpass.GetPassWarning, zlib.error) as error:
        print('Recuperación sin completar.', error, file=sys.stderr)
        raise SystemExit(1)
