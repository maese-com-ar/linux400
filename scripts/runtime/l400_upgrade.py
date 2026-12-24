"""Migrate a verified SAVSYS onto an independent spare from trusted rescue media.

The version-seven database is migrated by the new service during its first
private startup. At no time is an old runtime started over newer data.
"""
from contextlib import contextmanager
import hashlib
import json
import os
from pathlib import Path
import shutil
import stat
import subprocess
import tempfile

import l400_maintenance as maintenance
import l400_recovery as rescue
import l400_upgrade_catalog as commands
from l400_ptf_payload import HOOKS, check_hash, read_elf, regular, sha
from l400_system_image import canonical, require, sync_directory

BASE = '0.2.0'
HISTORY = Path(maintenance.DIRECTORY) / 'upgrade.json'
PROFILE = Path('opt/l400/profile')
TREES = ('opt/l400', 'lib/l400')
ADDITIONS = ('usr/include/l400_service_v1.h',)
TOOLS = (*ADDITIONS, 'usr/include/l400_runtime.h', 'usr/include/l400-runtime.cpy',
         'usr/share/gnucobol/copy/l400-runtime.cpy',
         'usr/local/sbin/l400-runtime-installed', 'usr/local/sbin/install-linux400',
         *(f'usr/local/bin/{name}' for name in (
             'l400-live-demo', 'l400-session', 'l400-console-autologin', 'l400-installer',
             'l400-support-report', 'l400-upgrade-check', 'l400-migrate')))
RECOVER = 'Mantenga desconectado el destino. Restaure SAVSYS en otro disco vacío.'


def trusted(path):
    item = path.lstat()
    require(stat.S_ISREG(item.st_mode) and item.st_uid == os.geteuid()
            and not item.st_mode & 0o7022 and item.st_nlink == 1,
            'Archivo de distribución inseguro.')
    return item


def file_digest(path):
    trusted(path)
    with path.open('rb') as source:
        return hashlib.file_digest(source, 'sha256').hexdigest()


def directory(root, relative):
    path = root / relative
    require(path.resolve(strict=True) == path, 'Enlace en la ruta de instalación.')
    maintenance.directory(path)
    return path


def manifest(root):
    """Inventory only the application, never user profiles or mutable data."""
    items = {}
    for tree in TREES:
        directory(root, tree)
        for path in sorted((root / tree).rglob('*')):
            relative = str(path.relative_to(root))
            if '__pycache__' in path.parts:
                continue
            if path.is_symlink():
                link = os.readlink(path)
                require(path.parent == root / 'opt/l400/bin' and link == '/opt/l400/bin/l400cmd',
                        'Enlace ajeno a la distribución.')
                items[relative] = link
            elif path.is_dir():
                maintenance.directory(path)
            else:
                items[relative] = [stat.S_IMODE(trusted(path).st_mode), file_digest(path)]
    for relative in TOOLS:
        path = root / relative
        directory(root, Path(relative).parent)
        items[relative] = [stat.S_IMODE(trusted(path).st_mode), file_digest(path)]
    require(all(p in items for p in ('opt/l400/bin/l400-runtime', 'opt/l400/bin/l400-bootstrap',
                                     'opt/l400/bin/os400-tui', 'opt/l400/rpg/bin/rpg400c',
                                     'lib/l400/libl400.a')), 'Distribución incompleta.')
    return sha(canonical(items))


def toolchain(root):
    tools = json.loads(regular(root / 'opt/l400/live-demo-toolchain.json', 65536, 0o600))
    fragment = json.loads(regular(root / 'opt/l400/rpg-toolchain.candidate.json', 65536, 0o644))
    require(set(fragment) == {'rpg'} and set(tools) == {'c', 'cl', 'cobol', 'library_directory'},
            'Configuración de compiladores incompatible.')
    return (json.dumps(tools | fragment, sort_keys=True) + '\n').encode()


def source_check(session, media):
    root = session.root
    require(session.profile in ('degraded', 'full')
            and regular(root / PROFILE, 128, 0o644) == regular(media / PROFILE, 128, 0o644)
            and session.current == session.state['base'] == BASE
            and all(regular(base / 'opt/l400/base-version', 32, 0o644).decode().strip() == BASE
                    for base in (root, media)), 'Nivel o perfil de distribución incorrecto.')
    require(not any(session.state[k] for k in ('active', 'loaded', 'scheduled', 'transition'))
            and not os.path.lexists(root / HISTORY), 'Se requiere el nivel inicial sin PTF pendientes o activos.')
    session.verify()
    directory(root, 'etc/l400')
    require(regular(root / 'etc/l400/toolchain.json', 65536, 0o600) == toolchain(root),
            'Los compiladores tienen configuración local. Revise la instalación.')
    for name in session.allowed:
        data = regular(media / name[1:], mode=session.allowed[name])
        require(read_elf(data, name == HOOKS) == (247 if name == HOOKS else session.state['machine']),
                'Arquitectura de la distribución incorrecta.')
    for path in TOOLS:
        directory(root, Path(path).parent)
        if path in ADDITIONS:
            require(not os.path.lexists(root / path), 'La cabecera nueva ya existe en el destino.')
        else:
            trusted(root / path)
    for tree in TREES:
        directory(root, tree)


@contextmanager
def catalog(root, metadata):
    if metadata['profile'] != 'full':
        yield directory(root, 'l400')
        return
    import l400_installed_storage as zfs
    device, partition = zfs.target_disk(root)
    pool, guid, saved = zfs.read_record(root / zfs.POOL_RECORD)
    require(partition == saved and guid == metadata['pool_guid'], 'El catálogo no pertenece a este disco.')
    zfs.run('zpool', 'import', '-N', '-d', device, '-o', 'cachefile=none', guid)
    try:
        zfs.mount_catalog(root, pool, guid, device)
    except BaseException:
        if zfs.run('zpool', 'get', '-Hpo', 'value', 'guid', pool) == guid:
            zfs.run('zpool', 'export', pool)
        raise
    try:
        yield root / 'l400'
    finally:
        zfs.export(root)


def stage_software(media, stage):
    digest = manifest(media)
    for relative in TREES:
        shutil.copytree(media / relative, stage / relative, symlinks=True,
                        ignore=shutil.ignore_patterns('__pycache__'))
    for relative in TOOLS:
        destination = stage / relative
        destination.parent.mkdir(parents=True, mode=0o700, exist_ok=True)
        shutil.copy2(media / relative, destination)
    require(manifest(stage) == digest, 'Falló la verificación de archivos antes de actualizar.')
    return digest


def receipt(root, state):
    maintenance.atomic(root / HISTORY, canonical(dict(state=state, sha256=sha(canonical(state)))))


def install(session, media, spare_catalog, metadata, pin, template):
    root = session.root
    source_check(session, media)
    plan = commands.prepare(spare_catalog / 'QSYS', template / 'QSYS')
    old = sha(canonical(session.state))
    size = sum(p.lstat().st_size for tree in TREES for p in (media / tree).rglob('*'))
    require(shutil.disk_usage(root).free > size + 256 * 1024**2,
            'Falta espacio para preparar la distribución. El original permanece intacto.')
    state = dict(version=1, phase='STAGING', previous=old, source=check_hash(pin),
                 before=commands.PREVIOUS[0], after=commands.CURRENT[0], profile=session.profile,
                 postgres=metadata['postgres_id'], disk=metadata['disk_guid'])
    with tempfile.TemporaryDirectory(dir=session.home, prefix='upgrade-') as temp:
        stage = Path(temp)
        state['software'] = stage_software(media, stage)
        state['commands'] = sorted(plan.after)
        config = toolchain(stage)
        # The boot supervisor requires the exact marker. The only way back
        # after a partial replacement is a new restore on an unused spare.
        marker = root / 'etc/l400/installed'
        trusted(marker)
        require(regular(marker, 128) == b'installed-pg19\n',
                'El sistema de destino no está listo para actualizar.')
        maintenance.atomic(marker, b'upgrade-incomplete\n', 0o644)
        receipt(root, state)
        for name in TREES:
            path = root / name
            path.rename(stage / ('former-' + name.split('/')[0]))
            (stage / name).rename(path)
            sync_directory(path.parent)
        for name in TOOLS:
            path = root / name
            if name in ADDITIONS:
                # Keep exclusive creation even if the path appeared after preflight.
                os.link(stage / name, path, follow_symlinks=False)
                (stage / name).unlink()
            else:
                (stage / name).replace(path)
            sync_directory(path.parent)
        maintenance.atomic(root / 'etc/l400/toolchain.json', config)
        plan.apply()
        session.state['files'] = {name: sha(session.binary(name)) for name in session.allowed}
        session.record('UPDSYS', f'CMD{commands.CURRENT[0]}')
        session.verify()
        require(manifest(root) == state['software'], 'No coincide el software instalado.')
    os.sync()
    state['phase'] = 'PENDING'
    receipt(root, state)
    maintenance.atomic(marker, b'installed-pg19\n', 0o644)


def migrate(disk, medium, pin, identity, confirm):
    rescue.rescue_only()
    media = Path('/')
    profile = regular(media / PROFILE, 128, 0o644).decode().strip().removeprefix('artifact_profile=')

    def approved(items, destination):
        require(items['profile'] == profile and profile in ('full', 'degraded'),
                'Use el medio de actualización del mismo perfil.')
        return confirm and confirm(items, destination)

    metadata = rescue.recover(disk, medium, pin, identity, approved)
    partition = Path(str(disk) + ('p' if disk.name[-1].isdigit() else '') + '2')
    try:
        with tempfile.TemporaryDirectory(dir=rescue.RUN) as temp:
            template = Path(temp)
            subprocess.run(['/opt/l400/bin/l400-bootstrap', '--root', template, '--quiet'],
                           stdin=subprocess.DEVNULL, check=True, timeout=120,
                           env=dict(rescue.ENV, L400_ZFS_CREATE_DATASETS='0', L400_ROOT=str(template)))
            with rescue.mounted(partition, True) as root, maintenance.opened(root) as session, \
                    catalog(root, metadata) as spare_catalog:
                install(session, media, spare_catalog, metadata, pin, template)
        require(rescue.inventory(disk) == metadata, 'Cambió la identidad de la instalación.')
    except Exception as exc:
        raise ValueError(f'{exc} {RECOVER}') from exc
    return metadata


def current(root):
    path = root / HISTORY
    if not os.path.lexists(path):
        return None
    raw = regular(path, 65536, 0o600)
    state = json.loads(raw)['state']
    require(raw == canonical(dict(state=state, sha256=sha(canonical(state))))
            and set(state) == {'version', 'phase', 'before', 'after', 'disk', 'postgres', 'profile',
                               'previous', 'source', 'software', 'commands'}
            and state['version'] == 1 and state['before'] == commands.PREVIOUS[0]
            and state['after'] == commands.CURRENT[0] and state['phase'] in ('PENDING', 'TRYING', 'CONFIRMED')
            and state['profile'] in ('full', 'degraded')
            and len(state['commands']) == commands.CURRENT[1]
            and state['commands'] == sorted(set(state['commands']))
            and all(name.isascii() and name.isalnum() and name.isupper() for name in state['commands']),
            RECOVER)
    for key in ('previous', 'source', 'software'):
        check_hash(state[key])
    return state


def catalog_level(query):
    return query('linux400', 'SELECT version FROM l400_catalog.version WHERE singleton')


def start(root, postgres, query):
    state = current(root)
    if not state:
        return None
    require(state['postgres'] == postgres
            and regular(root / PROFILE, 128, 0o644) == f"artifact_profile={state['profile']}\n".encode(), RECOVER)
    if state['phase'] == 'CONFIRMED':
        require(catalog_level(query) == '8', RECOVER)
        return None
    require(state['phase'] == 'PENDING' and catalog_level(query) == '7'
            and manifest(root) == state['software']
            and regular(root / 'etc/l400/toolchain.json', 65536, 0o600) == toolchain(root), RECOVER)
    qsys = directory(root, 'l400/QSYS')
    commands.check_parent(qsys)
    commands.validate({n: commands.read_entry(qsys / n) for n in state['commands']}, commands.CURRENT)
    # Never retry an interrupted first start on a partly migrated database.
    state['phase'] = 'TRYING'
    receipt(root, state)
    return state


def finish(root, state, query):
    if not state:
        return
    require(current(root) == state and state['phase'] == 'TRYING' and catalog_level(query) == '8'
            and query('linux400', 'SELECT count(*) FROM l400_catalog.list_objects') == '0', RECOVER)
    with maintenance.opened(root) as session:
        session.verify()
        session.record('UPDSYS_CONFIRMED', f'CMD{commands.CURRENT[0]}')
    state['phase'] = 'CONFIRMED'
    receipt(root, state)
    print(f"Linux/400 UPDSYS CMD {state['before']} -> {state['after']} PG 7 -> 8 IPL verificado", flush=True)
