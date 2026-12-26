"""Run the Degraded userspace, local PostgreSQL and forced console in Docker."""
from contextlib import ExitStack
import fcntl
import grp
import json
import os
from pathlib import Path
import pwd
import secrets
import select
import signal
import stat
import subprocess
import sys
import time

sys.path.insert(0, str(Path(__file__).resolve().parent))
import l400_installed_access as access
import l400_installed_database as db

ROOT = Path('/')
CATALOG = Path('/l400')
CONFIG = ROOT / db.ETC
STATE = (ROOT / db.DATA).parent
MEDIA = Path('/opt/l400')
KEYS = Path('/run/secrets/linux400')
VOLUMES = (CATALOG, CONFIG, STATE)
IDENTITY = '.linux400-instance'


def load_keys(directory):
    if not stat.S_ISDIR(directory.lstat().st_mode):
        raise ValueError('Mount a directory of public keys')
    keys = {}
    for path in directory.iterdir():
        if (not access.valid_name(path.stem) or path.suffix != '.pub'
                or len(keys) >= access.MAX_USERS):
            raise ValueError('Expected one <profile>.pub file per operator')
        with os.fdopen(os.open(path, os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK), 'rb') as stream:
            if not stat.S_ISREG(os.fstat(stream.fileno()).st_mode):
                raise ValueError('Expected a regular key file')
            raw = stream.read(4097)
        if len(raw) > 4096 or len(raw.splitlines()) != 1:
            raise ValueError('Expected exactly one public key')
        key = access.logical_key(raw.decode())
        if key in keys.values():
            raise ValueError('Each profile needs its own key')
        keys[path.stem] = key
    if not keys:
        raise ValueError('No SSH operators configured')
    return dict(sorted(keys.items()))


def accounts(keys):
    """Pin UIDs across container replacement. Never reassign a retired UID."""
    assignments = {user: 10000 + i for i, user in enumerate(keys)}
    for user, uid in assignments.items():
        try:
            account = pwd.getpwnam(user)
        except KeyError:
            access.run('/bin/busybox', 'adduser', '-D', '-H', '-u', str(uid), '-s', access.SHELL, user)
            home = Path('/home') / user
            home.mkdir()
            home.chmod(0o755)
            access.run('/bin/busybox', 'addgroup', user, 'l400users')
            account = pwd.getpwnam(user)
        if (account.pw_uid != uid or pwd.getpwuid(uid).pw_name != user
                or account.pw_gid == 0 or account.pw_shell != access.SHELL
                or user not in grp.getgrnam('l400users').gr_mem):
            raise RuntimeError('Operator identity conflict')
        # Installed account admission requires a valid, enabled local hash.
        # Discard the generated password immediately. SSH accepts keys only.
        hashed = access.run('/bin/busybox', 'mkpasswd', '-m', 'sha512', '-P', '0',
                            data=(secrets.token_urlsafe(32) + '\n').encode())
        access.run('/bin/busybox', 'chpasswd', '-e', data=f'{user}:{hashed}\n'.encode())
    return assignments


def check_volumes(volumes, users, version):
    if all(not any(path.iterdir()) for path in volumes):
        return True
    records = [db.read_config(path / IDENTITY) for path in volumes]
    if len(set(records)) != 1:
        raise RuntimeError('Mismatched Linux/400 volumes')
    record = json.loads(records[0])
    if (record['version'] != version or record['users'] != users or not record['instance']):
        raise RuntimeError('Changed image version or operator list. Restore the original set.')
    return False


def prepare(keys, account):
    for path in VOLUMES:
        db.check_directory(path, private=path == CATALOG)
    version = db.read_config(MEDIA / 'base-version', False).strip()
    users = list(keys)
    fresh = check_volumes(VOLUMES, users, version)
    accounts(keys)
    host = CONFIG / access.HOST_KEY
    directory = CONFIG / access.KEY_DIR
    if fresh:
        subprocess.run([MEDIA / 'bin/l400-bootstrap', '--root', CATALOG, '--quiet'],
                       check=True, env=dict(db.ENV, L400_ZFS_CREATE_DATASETS='0'))
        db.initialize_fresh(ROOT, account)
        directory.mkdir()
        directory.chmod(0o755)
        access.run('/usr/bin/ssh-keygen', '-q', '-t', 'ed25519', '-N', '', '-f', str(host))
        db.write_config(CONFIG / 'installed', 'installed-pg19\n', 0o644)
        stamp = json.dumps(dict(instance=secrets.token_hex(32), users=users, version=version))
        for volume in VOLUMES:
            db.write_config(volume / IDENTITY, stamp)
    for library in ['QSYS', 'QGPL', 'QUSRSYS']:
        db.check_directory(CATALOG / library)
    if (db.read_config(CONFIG / 'installed', False) != 'installed-pg19\n'
            or db.read_config(CONFIG / 'database.conf') != db.CONFIG):
        raise RuntimeError('Invalid database configuration')
    db.read_config(CONFIG / 'toolchain.json')
    db.read_config(host)
    db.check_directory(directory)
    for user, key in keys.items():
        tmp = directory / ('.new-' + secrets.token_hex(8))
        db.write_config(tmp, f'restrict,pty {key}\n', 0o644)
        tmp.replace(directory / user)
    print('SSH host key:', access.run('/usr/bin/ssh-keygen', '-lf', str(host)), flush=True)


def serve(account, users):
    endpoint = db.RUN / 'runtime.sock'
    group = grp.getgrnam('l400users').gr_gid
    if not group:
        raise RuntimeError('Invalid operator group')
    listener = access.ssh_command('0.0.0.0', users)
    access.run(*listener, '-t')
    with db.server(ROOT, account) as (postgres, identity):
        if (db.read_config(CONFIG / 'postgres.id') != identity + '\n'
                or db.query('linux400', 'SELECT current_database()') != 'linux400'):
            raise RuntimeError('Unexpected PostgreSQL cluster')
        child = subprocess.Popen(
            [db.RUNTIME, '--root', CATALOG, '--socket', endpoint, '--notify-ready', '--require-command-catalog',
             '--database-config', CONFIG / 'database.conf', '--toolchain-config', CONFIG / 'toolchain.json'],
            env=dict(db.ENV, L400_ROOT=str(CATALOG), L400_RUN_DIR=str(db.RUN),
                     L400_LIB_PATH='/lib/l400', L400_ZFS_CREATE_DATASETS='0'),
            cwd='/', stdin=subprocess.DEVNULL, stdout=subprocess.PIPE)
        try:
            if not select.select([child.stdout], [], [], 60)[0]:
                raise RuntimeError('Runtime startup timed out')
            db.ready(child.stdout, endpoint)
            os.chown(endpoint, 0, group, follow_symlinks=False)
            if db.stopping or postgres.poll() is not None or child.poll() is not None:
                raise RuntimeError('Service terminated during startup')
            ssh = subprocess.Popen([*listener, '-D', '-e'], env=access.ENV, stdin=subprocess.DEVNULL)
            try:
                while not db.stopping:
                    if any(p.poll() is not None for p in (postgres, child, ssh)):
                        raise RuntimeError('A required service stopped')
                    time.sleep(.25)
            finally:
                db.stop(ssh, signal.SIGTERM)
        finally:
            child.stdout.close()
            db.stop(child, signal.SIGTERM)


def main():
    os.umask(0o077)
    if (os.geteuid() or len(sys.argv) != 1
            or db.read_config(MEDIA / 'profile', False).strip() != 'artifact_profile=degraded'):
        raise RuntimeError('Expected a Degraded terminal image')
    db.check_directory(db.RUN)
    for sig in (signal.SIGTERM, signal.SIGINT):
        signal.signal(sig, db.request_stop)
    keys = load_keys(KEYS)
    account = db.postgres_account()
    with ExitStack() as locks:
        for volume in VOLUMES:
            lock = os.open(volume, os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW)
            locks.callback(os.close, lock)
            fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
        prepare(keys, account)
        marker = db.RUN / 'boot-mode'
        if not marker.exists():
            db.write_config(marker, 'installed\n', 0o644)
        if db.read_config(marker, False) != 'installed\n':
            raise RuntimeError('Unexpected boot mode')
        serve(account, list(keys))


if __name__ == '__main__':
    main()
