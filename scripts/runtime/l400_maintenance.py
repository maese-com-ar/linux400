"""Recoverable, offline Linux/400 maintenance. No network or package scripts."""
from contextlib import contextmanager
import fcntl
import json
import os
from pathlib import Path
import shutil
import stat
import tempfile
import time
import uuid

from l400_ptf_payload import (HOOKS, LIMIT, VALIDATOR, check_hash, check_id, check_upgrade,
                              read_elf, regular, review, sha, targets, version)
from l400_system_image import canonical, require, sync_directory

DIRECTORY = 'var/lib/l400/maintenance'
MAX_STATE = 2 * 1024**2


def directory(path, private=False):
    item = path.lstat()
    require(stat.S_ISDIR(item.st_mode) and item.st_uid == os.geteuid()
            and not item.st_mode & (0o077 if private else 0o022), 'Directorio no confiable.')


def atomic(path, data, mode=0o600):
    # Sync both the file and its name. A failed rename never truncates its predecessor.
    with tempfile.NamedTemporaryFile(dir=path.parent, prefix='.l400-', delete=False) as tmp:
        pending = Path(tmp.name)
        try:
            tmp.write(data)
            tmp.flush()
            os.fchmod(tmp.fileno(), mode)
            os.fsync(tmp.fileno())
            tmp.close()
            os.replace(pending, path)
            sync_directory(path.parent)
        finally:
            pending.unlink(missing_ok=True)


def space(path, size):
    require(shutil.disk_usage(path).free > size + 16 * 1024**2,
            'Falta espacio para el cambio y su recuperación. Libere espacio antes de continuar.')


class Maintenance:
    def __init__(self, root, validator=VALIDATOR):
        self.root = root
        self.validator = validator
        require(root.is_absolute() and root.resolve(strict=True) == root, 'Montaje de instalación inválido.')
        for name in ('', 'var', 'var/lib', 'var/lib/l400', 'opt', 'opt/l400', 'opt/l400/bin'):
            directory(root / name)
        marker = regular(root / 'opt/l400/profile', 128, 0o644).decode('ascii')
        self.profile = marker.removeprefix('artifact_profile=').rstrip('\n')
        self.allowed = targets(self.profile)
        require(marker == f'artifact_profile={self.profile}\n', 'Falta el perfil de la instalación.')
        if self.profile == 'full':
            directory(root / 'opt/l400/hooks')
        self.home = root / DIRECTORY
        self.statefile = self.home / 'inventory.json'
        self.store = self.home / 'objects'

    def binary(self, name):
        require(name in self.allowed, 'Destino PTF no permitido.')
        path = self.root / name[1:]
        require(not os.listxattr(path, follow_symlinks=False), 'El ejecutable tiene atributos adicionales.')
        data = regular(path, mode=self.allowed[name])
        return data

    def initialize(self, base):
        version(base)
        files = {}
        machine = read_elf(self.binary('/opt/l400/bin/l400-runtime'))
        for name in self.allowed:
            data = self.binary(name)
            require(read_elf(data, name == HOOKS) == (247 if name == HOOKS else machine),
                    'Ejecutable de base incompatible.')
            files[name] = sha(data)
        self.home.mkdir(mode=0o700)
        self.store.mkdir(mode=0o700)
        sync_directory(self.home.parent)
        self.state = dict(schema=1, profile=self.profile, machine=machine, base=base, files=files,
                          trust={}, active=[], loaded=None, scheduled=None, transition=None, audit=[])
        self.record('INSTALL')

    def read(self):
        directory(self.home, True)
        directory(self.store, True)
        data = regular(self.statefile, MAX_STATE, 0o600)
        envelope = json.loads(data)
        s = envelope['state']
        require(data == canonical(dict(state=s, sha256=sha(canonical(s))))
                and set(s) == {'schema', 'profile', 'machine', 'base', 'files', 'trust', 'active',
                               'loaded', 'scheduled', 'transition', 'audit'}
                and s['schema'] == 1 and s['profile'] == self.profile and s['machine'] in (62, 183)
                and set(s['files']) == set(self.allowed) and len(s['active']) <= 128
                and len(s['trust']) <= 128, 'Inventario de mantenimiento dañado.')
        version(s['base'])
        for signer, action in s['trust'].items():
            check_hash(signer)
            require(action in ('allow', 'revoke'), 'Política inválida.')
        for digest in s['files'].values():
            check_hash(digest)
        current = s['base']
        ids = set()
        for entry in s['active']:
            check_upgrade(entry['origin'], entry['target'])
            require(check_id(entry['id']) not in ids and entry['origin'] == current,
                    'Cadena PTF inconsistente.')
            ids.add(entry['id'])
            current = entry['target']
        self.state = s
        self.files()  # check all paths and the rollback chain before use

    def record(self, event, identifier=None):
        audit = self.state['audit']
        seq = audit[-1]['seq'] + 1 if audit else 1
        audit.append(dict(seq=seq, utc=int(time.time()), event=event, id=identifier))
        del audit[:-1024]
        payload = canonical(dict(state=self.state, sha256=sha(canonical(self.state))))
        require(len(payload) <= MAX_STATE, 'Sin espacio de inventario.')
        atomic(self.statefile, payload)

    def files(self):
        result = self.state['files'].copy()
        for entry in self.state['active']:
            require(set(entry['after']) == set(entry['before']) and entry['before']
                    and all(result[name] == digest for name, digest in entry['before'].items()),
                    'Cadena de archivos inconsistente.')
            result.update({name: check_hash(value) for name, value in entry['after'].items()})
        return result

    def verify(self):
        for name, expected in self.files().items():
            require(sha(self.binary(name)) == expected, f'El archivo {name} difiere del inventario.')

    @property
    def current(self):
        active = self.state['active']
        return active[-1]['target'] if active else self.state['base']

    def report(self):
        s = self.state
        pending = s['transition']
        if not pending:
            self.verify()
        return dict(profile=self.profile, version=self.current, active=[row['id'] for row in s['active']],
                    loaded=s['loaded'], scheduled=s['scheduled'], trust=s['trust'],
                    transition=pending, audit=s['audit'][-16:])

    def confirmed_level(self, boot_id):
        """Only public software identifiers, never the offline trust policy or history."""
        uuid.UUID(boot_id)
        require(not self.state['transition'], 'El IPL aún no ha confirmado el nivel.')
        lines = [f"L400PTF1 {boot_id} {self.state['base']} {self.current}"]
        for row in self.state['active']:
            digest = check_hash(row['package']['package.tar.gz'])
            lines.append(f"{row['id']} {row['origin']} {row['target']} {digest}")
        return ('\n'.join(lines) + '\n').encode('ascii')

    def get(self, digest):
        raw = regular(self.store / check_hash(digest), mode=0o600)
        require(sha(raw) == digest, 'Copia de mantenimiento dañada.')
        return raw

    def put(self, data):
        key = sha(data)
        path = self.store / key
        if not os.path.lexists(path):
            atomic(path, data)
        self.get(key)
        return key

    def collect(self):
        # Only unreferenced content-addressed files in this private store.
        require(not self.state['transition'], 'Primero recupere el cambio pendiente.')
        used = set()
        if self.state['loaded']:
            used.update(self.state['loaded']['package'].values())
        for entry in self.state['active']:
            used.update(entry['before'].values())
            used.update(entry['package'].values())
        for blob in self.store.iterdir():
            if len(blob.name) == 64 and all(c in '0123456789abcdef' for c in blob.name) and blob.name not in used:
                blob.unlink()
        sync_directory(self.store)

    def signer(self, fingerprint, revoke):
        check_hash(fingerprint)
        s = self.state
        require(not s['transition'], 'Primero recupere o confirme la transición pendiente.')
        trust = s['trust']
        require(fingerprint in trust or len(trust) < 128, 'Límite de claves alcanzado.')
        require(trust.get(fingerprint) != 'revoke', 'Una revocación es definitiva.')
        require(revoke or fingerprint not in trust, 'La clave ya está admitida.')
        if revoke and s['loaded'] and s['loaded']['signer'] == fingerprint:
            s['loaded'] = None
            if s['scheduled'] and s['scheduled']['action'] == 'APYPTF':
                s['scheduled'] = None
        trust[fingerprint] = 'revoke' if revoke else 'allow'
        self.record('REVOKE' if revoke else 'TRUST', fingerprint)
        self.collect()

    def check_origin(self, entry):
        active = self.state['active']
        require(len(active) < 128 and entry['origin'] == self.current
                and all(e['id'] != entry['id'] for e in active), 'Nivel de origen o identificador incompatible.')
        files = self.files()
        require(any(files[name] != digest for name, digest in entry['after'].items()),
                'El paquete no cambia ningún archivo.')

    def load(self, inputs):
        s = self.state
        require(not s['transition'] and not s['scheduled'], 'Hay mantenimiento pendiente.')
        self.verify()
        entry, _ = review(inputs, s['trust'], self.profile, s['machine'], self.validator)
        self.check_origin(entry)
        space(self.home, sum(map(len, inputs.values())))
        for data in inputs.values():
            self.put(data)
        s['loaded'] = entry
        self.record('LODPTF', entry['id'])
        self.collect()

    def plan(self, action, identifier):
        check_id(identifier)
        s = self.state
        require(not s['transition'], 'Transición sin confirmar.')
        self.verify()
        if action == 'APYPTF':
            entry = s['loaded']
            require(entry and entry['id'] == identifier, 'Seleccione una PTF cargada.')
            inputs = {name: self.get(key) for name, key in entry['package'].items()}
            checked, payloads = review(inputs, s['trust'], self.profile, s['machine'], self.validator)
            require(checked == entry, 'La revisión firmada no coincide con la carga.')
            self.check_origin(entry)
            return dict(entry, before={name: sha(self.binary(name)) for name in payloads}), payloads
        require(action == 'RMVPTF' and s['active'] and s['active'][-1]['id'] == identifier,
                'Sólo se puede retirar el último parche aplicado.')
        entry = s['active'][-1]
        return entry, {name: self.get(digest) for name, digest in entry['before'].items()}

    def change(self, action, identifier, deferred=False):
        s = self.state
        require(not s['scheduled'], 'Ya existe una operación programada.')
        entry, payloads = self.plan(action, identifier)
        space(self.home, sum(len(self.binary(name)) for name in payloads) + sum(map(len, payloads.values())))
        if deferred:
            s['scheduled'] = dict(action=action, id=identifier)
            self.record('IPL-' + action, identifier)
            return
        previous = {name: self.put(self.binary(name)) for name in payloads}
        proposed = {name: sha(value) for name, value in payloads.items()}
        s['transition'] = dict(action=action, entry=entry, previous=previous, proposed=proposed,
                               phase='writing', boot=None)
        self.record('BEGIN-' + action, identifier)
        # The old inventory remains authoritative until a successful IPL.
        for name, data in sorted(payloads.items()):
            self.replace(name, previous[name], data)
        self.check_transition()
        s['transition']['phase'] = 'trial'
        self.record('TRIAL-' + action, identifier)

    def replace(self, name, source, data):
        require(sha(self.binary(name)) == source, 'El ejecutable cambió durante el mantenimiento.')
        atomic(self.root / name[1:], data, self.allowed[name])
        require(sha(self.binary(name)) == sha(data), 'La comprobación del ejecutable escrito falló.')

    def check_transition(self, recovering=False):
        t = self.state['transition']
        expected = self.files()
        require(t['action'] in ('APYPTF', 'RMVPTF') and t['phase'] in ('writing', 'trial')
                and t['previous'] and set(t['previous']) == set(t['proposed'])
                and all(expected[name] == value for name, value in t['previous'].items()),
                'Registro de transición incompatible.')
        for name, old in expected.items():
            current = sha(self.binary(name))
            new = check_hash(t['proposed'].get(name, old))
            require(current == new or (recovering and current == old),
                    f'Contenido desconocido en {name}. Se requiere recuperación desde copia.')

    def cancel(self):
        s = self.state
        t = s['transition']
        if not t:
            require(s['scheduled'], 'No hay mantenimiento pendiente.')
            identifier = s['scheduled']['id']
            s['scheduled'] = None
            self.record('CANCEL-IPL', identifier)
            return
        self.check_transition(recovering=True)
        originals = {name: self.get(key) for name, key in t['previous'].items()}
        for name, data in sorted(originals.items()):
            if sha(self.binary(name)) != t['previous'][name]:
                self.replace(name, t['proposed'][name], data)
        self.verify()
        s['transition'] = None
        self.record('RECOVER-' + t['action'], t['entry']['id'])
        self.collect()

    def boot(self, boot_id):
        """Called before opening storage, loader, database, worker or terminal."""
        uuid.UUID(boot_id)
        s = self.state
        if s['transition']:
            t = s['transition']
            if t['phase'] == 'writing' or t['boot'] is not None:
                require(t['boot'] != boot_id, 'Falló el IPL de prueba. Reinicie para volver al nivel anterior.')
                self.cancel()
                return
        elif s['scheduled']:
            request = s['scheduled']
            s['scheduled'] = None
            self.change(request['action'], request['id'])
        if s['transition']:
            self.check_transition()
            s['transition']['boot'] = boot_id
            self.record('START-IPL', s['transition']['entry']['id'])
        else:
            self.verify()

    def confirm(self, boot_id):
        s = self.state
        t = s['transition']
        if not t:
            return
        require(t['phase'] == 'trial' and t['boot'] and t['boot'] == boot_id, 'IPL de prueba incorrecto.')
        self.check_transition()
        entry = t['entry']
        if t['action'] == 'APYPTF':
            require(s['trust'][entry['signer']] == 'allow', 'Firma revocada.')
            s['active'].append(entry)
        else:
            require(s['active'] and s['active'][-1] == entry, 'El nivel instalado cambió.')
            s['active'].pop()
        s['loaded'] = None
        s['transition'] = None
        self.verify()
        self.record('COMMIT-' + t['action'], entry['id'])
        self.collect()


@contextmanager
def opened(root, validator=VALIDATOR):
    session = Maintenance(root, validator)
    directory(session.home, True)
    fd = os.open(session.home, os.O_DIRECTORY | os.O_NOFOLLOW | os.O_RDONLY)
    try:
        fcntl.flock(fd, fcntl.LOCK_EX | fcntl.LOCK_NB)
        session.read()
        yield session
    finally:
        os.close(fd)


def installed(confirm=False):
    boot_id = Path('/proc/sys/kernel/random/boot_id').read_text().strip()
    level = Path('/run/l400/ptf-level')
    with opened(Path('/')) as session:
        if confirm:
            session.confirm(boot_id)
            atomic(level, session.confirmed_level(boot_id), mode=0o644)
            print(f'Linux/400 PTF {session.current} IPL verificado', flush=True)
        else:
            level.unlink(missing_ok=True)
            session.boot(boot_id)
