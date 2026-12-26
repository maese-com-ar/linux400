#!/usr/bin/python3 -I
"""Provision once on the installer target and supervise the installed local database."""
from contextlib import contextmanager, nullcontext
import fcntl
import grp
import json
import os
from pathlib import Path
import pwd
import re
import select
import signal
import stat
import subprocess
import sys
import time

PG = Path('/usr/libexec/postgresql19')
RUN = Path('/run/l400')
SOCKET = RUN / 'pg'
DATA = Path('var/lib/l400/pg19')
ETC = Path('etc/l400')
CONFIG = f'host={SOCKET} user=postgres dbname=linux400\n'
HBA = 'local all postgres peer map=l400admin\nlocal linux400 all scram-sha-256\n'
IDENT = 'l400admin qsecofr postgres\n'
RUNTIME = '/opt/l400/bin/l400-runtime'
ENV = {'PATH': f'{PG}:/usr/local/sbin:/usr/local/bin:/opt/l400/bin:/usr/sbin:/usr/bin:/sbin:/bin',
       'HOME': '/', 'LANG': 'C', 'LC_ALL': 'C'}
stopping = False


def check_directory(path, uid=0, private=False):
    info = path.lstat()
    if (not stat.S_ISDIR(info.st_mode) or info.st_uid != uid
            or info.st_mode & (0o077 if private else 0o022)):
        raise RuntimeError(f'Unsafe service directory: {path}')


def read_config(path, private=True):
    fd = os.open(path, os.O_RDONLY | os.O_CLOEXEC | os.O_NOFOLLOW | os.O_NONBLOCK)
    with os.fdopen(fd, 'rb') as stream:
        info = os.fstat(fd)
        if (not stat.S_ISREG(info.st_mode) or info.st_uid != 0 or info.st_nlink != 1
                or info.st_mode & (0o077 if private else 0o022) or info.st_size > 65536):
            raise RuntimeError(f'Unsafe configuration: {path}')
        return stream.read(65537).decode('utf-8')


def write_config(path, content, mode=0o600):
    with path.open('x', encoding='utf-8') as stream:
        stream.write(content)
        stream.flush()
        os.fchmod(stream.fileno(), mode)
        os.fsync(stream.fileno())


def postgres_account():
    account = pwd.getpwnam('postgres')
    if account.pw_uid == 0 or account.pw_gid == 0 or pwd.getpwuid(0).pw_name != 'qsecofr':
        raise RuntimeError('Expected distinct QSECOFR and database service accounts')
    return dict(user=account.pw_uid, group=account.pw_gid, extra_groups=[])


def stop(child, sig):
    if child.poll() is None:
        child.send_signal(sig)
        try:
            child.wait(timeout=30)
        except subprocess.TimeoutExpired:
            child.kill()
            child.wait()
            raise


def query(database, sql):
    return subprocess.check_output(
        [PG / 'psql', '-XqAtw', '-v', 'ON_ERROR_STOP=1', '-h', SOCKET, '-U', 'postgres',
         '-d', database, '-c', sql], env=ENV, stdin=subprocess.DEVNULL, text=True,
        timeout=20).strip()


@contextmanager
def server(root, account):
    config, data = root / ETC, root / DATA
    check_directory(config)
    check_directory(data.parent)
    check_directory(data, account['user'], private=True)
    if (read_config(config / 'pg_hba.conf', False) != HBA
            or read_config(config / 'pg_ident.conf', False) != IDENT):
        raise RuntimeError('Unexpected PostgreSQL peer policy')
    if not SOCKET.exists():
        SOCKET.mkdir(mode=0o700)
        os.chown(SOCKET, account['user'], account['group'])
    check_directory(SOCKET, account['user'], private=True)
    process = subprocess.Popen(
        [PG / 'postgres', '-D', data, '-c', 'listen_addresses=',
         '-c', f'unix_socket_directories={SOCKET}', '-c', 'unix_socket_permissions=0700',
         '-c', 'password_encryption=scram-sha-256', '-c', 'shared_buffers=32MB',
         '-c', 'track_commit_timestamp=on',
         '-c', 'max_connections=64', '-c', f'hba_file={config}/pg_hba.conf',
         '-c', f'ident_file={config}/pg_ident.conf'],
        cwd='/', env=ENV, stdin=subprocess.DEVNULL, **account)
    try:
        deadline = time.monotonic() + 90
        while not stopping and process.poll() is None and time.monotonic() < deadline:
            result = subprocess.run([PG / 'pg_isready', '-q', '-h', SOCKET, '-d', 'postgres',
                                     '-U', 'postgres', '-t', '2'], env=ENV, timeout=5)
            if result.returncode == 0:
                break
            time.sleep(.2)
        else:
            raise RuntimeError('Installed database failed to start')
        identity = query('postgres', "SELECT system_identifier FROM pg_control_system() "
                         "WHERE current_setting('server_version_num')::int / 10000 = 19 "
                         "AND current_setting('listen_addresses') = ''")
        if not re.fullmatch(r'[1-9][0-9]{0,19}', identity):
            raise RuntimeError('Unexpected PostgreSQL server or transport')
        yield process, identity
    finally:
        stop(process, signal.SIGINT)  # fast shutdown, with rollback and checkpoint


def provision(root, account):
    if (not root.is_absolute() or root == Path('/') or root.resolve(strict=True) != root
            or not root.is_mount() or (RUN / 'boot-mode').read_text().strip() != 'install'):
        raise RuntimeError('A fresh mounted installer target is required')
    config, data = root / ETC, root / DATA
    for parent in (root, root / 'var', root / 'var/lib', root / 'etc'):
        check_directory(parent)
    for parent in (data.parent, config):
        if not parent.exists():
            parent.mkdir()
            parent.chmod(0o755)
        check_directory(parent)
    if any(os.path.lexists(p) for p in (config / 'installed', config / 'database.conf',
                                       config / 'toolchain.json', config / 'postgres.id', data)):
        raise RuntimeError('Refusing to replace an existing installation or database')
    initialize_fresh(root, account)
    sys.path.insert(0, str(Path(__file__).resolve().parent))
    import l400_maintenance
    l400_maintenance.Maintenance(root).initialize(read_config(root / 'opt/l400/base-version', False).strip())


def initialize_fresh(root, account):
    """Called only after the installer or container verifies a fresh target."""
    config, data = root / ETC, root / DATA
    data.mkdir(mode=0o700)
    os.chown(data, account['user'], account['group'])
    subprocess.run([PG / 'initdb', '-D', data, '--username=postgres', '--encoding=UTF8',
                    '--locale=C', '--auth-local=reject', '--auth-host=reject', '--no-instructions'],
                   check=True, timeout=180, cwd='/', env=ENV, stdin=subprocess.DEVNULL, **account)
    write_config(config / 'pg_hba.conf', HBA, 0o644)
    write_config(config / 'pg_ident.conf', IDENT, 0o644)
    with server(root, account) as (process, identity):
        query('postgres', 'CREATE DATABASE linux400')
        query('linux400', 'REVOKE CREATE ON SCHEMA public FROM PUBLIC')
    if process.returncode:
        raise RuntimeError('PostgreSQL did not shut down cleanly after initialization')
    write_config(config / 'postgres.id', identity + '\n')
    write_config(config / 'database.conf', CONFIG)
    toolkit = root / 'opt/l400'
    tools = json.loads(read_config(toolkit / 'live-demo-toolchain.json'))
    rpg = toolkit / 'rpg-toolchain.candidate.json'
    if os.path.lexists(rpg):
        fragment = json.loads(read_config(rpg, private=False))
        if set(fragment) != {'rpg'}:
            raise RuntimeError('Invalid RPG toolchain fragment')
        tools.update(fragment)
    write_config(config / 'toolchain.json', json.dumps(tools, sort_keys=True) + '\n')


def request_stop(_signal, _frame):
    global stopping
    stopping = True


def ready(stream, endpoint):
    # A socket can outlive its process. Only this child's inherited pipe
    # identifies a completed startup, including publication of worker limits.
    if os.read(stream.fileno(), 64) != b'L400READY1\n':
        raise RuntimeError('Missing runtime startup notification')
    info = endpoint.lstat()
    if not stat.S_ISSOCK(info.st_mode) or info.st_uid != 0 or stat.S_IMODE(info.st_mode) != 0o660:
        raise RuntimeError('Invalid installed runtime socket')


def supervise(account):
    # Only load the system-owned siblings, never the caller's working directory.
    sys.path.insert(0, str(Path(__file__).resolve().parent))
    from l400_operations import Operations
    import l400_maintenance
    import l400_upgrade
    config = Path('/') / ETC
    check_directory(config)
    if ((RUN / 'boot-mode').read_text().strip() != 'installed'
            or read_config(config / 'installed', False) != 'installed-pg19\n'
            or read_config(config / 'database.conf') != CONFIG):
        raise RuntimeError('Invalid installed configuration')
    read_config(config / 'toolchain.json')
    l400_maintenance.installed()
    expected = read_config(config / 'postgres.id')
    group = grp.getgrnam('l400users').gr_gid
    if group == 0:
        raise RuntimeError('Invalid terminal group')
    endpoint = RUN / 'runtime.sock'
    command = [RUNTIME, '--root', '/l400', '--socket', endpoint, '--notify-ready', '--require-command-catalog',
               '--database-config', config / 'database.conf',
               '--toolchain-config', config / 'toolchain.json']
    profile = read_config(Path('/opt/l400/profile'), private=False).strip()
    storage = nullcontext()
    if profile == 'artifact_profile=full':
        import l400_installed_storage
        storage = l400_installed_storage.installed()
        command += ['--kernel-status', RUN / 'loader-status', '--job-cgroups']
    elif (profile not in ('artifact_profile=dev', 'artifact_profile=degraded')
          or os.path.lexists(config / "catalog.zfs")):
        raise RuntimeError('Invalid installed profile')
    for sig in [signal.SIGTERM, signal.SIGINT]:
        signal.signal(sig, request_stop)
    with storage as loader, server(Path('/'), account) as (postgres, identity):
        if expected != identity + '\n' or query('linux400', 'SELECT current_database()') != 'linux400':
            raise RuntimeError('Wrong cluster or missing Linux/400 database')
        upgrade = l400_upgrade.start(Path('/'), identity, query)
        child = subprocess.Popen(command, cwd='/', stdin=subprocess.DEVNULL, stdout=subprocess.PIPE,
                                 env=dict(ENV, L400_ROOT='/l400', L400_RUN_DIR=str(RUN),
                                          L400_LIB_PATH='/lib/l400', L400_ZFS_CREATE_DATASETS='0'))
        operations = None
        next_health = 0

        def verify_platform():
            workers = read_config(RUN / 'runtime-workers')
            return l400_installed_storage.confirm_live(loader, child, postgres, workers)

        try:
            published = False
            deadline = time.monotonic() + 60
            while (not stopping and not (RUN / "stopping").exists()
                   and child.poll() is None and postgres.poll() is None
                   and (not loader or loader.poll() is None)):
                if not published:
                    if time.monotonic() >= deadline:
                        raise RuntimeError('Runtime startup timed out')
                    if not select.select([child.stdout], [], [], .2)[0]:
                        continue
                    ready(child.stdout, endpoint)
                    if loader:
                        next_health = verify_platform()
                    if child.poll() is not None or postgres.poll() is not None or (loader and loader.poll() is not None):
                        raise RuntimeError('A service stopped during startup')
                    l400_maintenance.installed(confirm=True)
                    l400_upgrade.finish(Path('/'), upgrade, query)
                    operations = Operations(child, postgres, loader)
                    operations.start()
                    os.chown(endpoint, 0, group, follow_symlinks=False)
                    published = True
                if loader and published and time.monotonic() >= next_health:
                    next_health = verify_platform()
                if published:
                    operations.check()
                time.sleep(.2)
            if not stopping and not (RUN / "stopping").exists():
                raise RuntimeError('Installed runtime, kernel policy or PostgreSQL stopped')
        finally:
            try:
                try:
                    if loader:
                        (RUN / 'platform-live').unlink(missing_ok=True)
                finally:
                    if operations:
                        operations.close()
            finally:
                child.stdout.close()
                stop(child, signal.SIGTERM)


def main():
    os.umask(0o077)
    if os.geteuid() != 0:
        raise RuntimeError('Installed database supervisor requires the system account')
    check_directory(RUN)
    account = postgres_account()
    with (RUN / 'database.lock').open('a') as lock:
        if sys.argv[1:] == ["stop"]:
            (RUN / "stopping").touch(mode=0o600)
            # BusyBox init calls this before its final broadcast of SIGTERM.
            # Let the supervisor stop the children, checkpoint and export.
            fcntl.flock(lock, fcntl.LOCK_EX)
            return
        fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
        if len(sys.argv) == 3 and sys.argv[1] == 'provision':
            provision(Path(sys.argv[2]), account)
        elif sys.argv[1:] == ['serve'] and not (RUN / "stopping").exists():
            try:
                supervise(account)
            except Exception as exc:
                if Path('/dev/console').is_char_device():
                    # Only bounded local failure categories reach the login screen.
                    action = " ".join(map(str, exc.cmd[:2])) if isinstance(exc, subprocess.CalledProcessError) else ""
                    if isinstance(exc, RuntimeError):
                        action = str(exc)[:112]
                    with open('/dev/console', 'w') as stream:
                        print(f"Linux/400 IPL failed ({type(exc).__name__}) {action}. See /run/l400/runtime.log", file=stream)
                raise
        else:
            raise SystemExit('Expected provision TARGET or serve')


if __name__ == '__main__':
    main()
