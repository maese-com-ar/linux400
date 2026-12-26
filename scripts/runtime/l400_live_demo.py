#!/usr/bin/env python3
"""Explicit disposable live demo; no TCP, persistent credentials or full claims."""
import fcntl
import json
import os
from pathlib import Path
import pwd
import signal
import re
import socket
import stat
import struct
import subprocess
import sys
import time

BASE = Path('/run/l400-live-demo')
TOOLCHAIN = Path('/opt/l400/live-demo-toolchain.json')
SOURCE = r'''
#include <stdint.h>
#include <string.h>
#include <stdio.h>
#include <stdlib.h>
#include <unistd.h>
#include <pwd.h>
#include <sys/prctl.h>
extern uint32_t l400_command_buffer(const unsigned char *,uint32_t);
static int command(const char *s) {
 return l400_command_buffer((const unsigned char *)s,(uint32_t)strlen(s));
}
int main(void) {
 struct passwd *account=getpwnam("nobody");
 if (!getenv("L400_RUNTIME_FD") || getenv("L400_RUNTIME_SOCKET") || !account ||
     account->pw_uid==0 || getuid()!=account->pw_uid || geteuid()!=account->pw_uid ||
     getgroups(0,NULL)!=0 || prctl(PR_GET_NO_NEW_PRIVS,0,0,0,0)!=1) return 10;
 printf("LIVE-DEMO-NATIVE uid=%lu pid=%lu nnp=1 groups=0\n",(unsigned long)getuid(),(unsigned long)getpid());
 fflush(stdout);
 if(command("RUNSQL SQL('UPDATE qgpl.batchdb SET value=41 WHERE id=1')")) return 11;
 if(command("RUNSQL SQL('SELECT pg_sleep(10)')")) return 12;
 if(command("RUNSQL SQL('UPDATE qgpl.batchdb SET value=value+1 WHERE id=1')")) return 13;
 puts("LIVE-DEMO-POSTGRES-OK");
 return 0;
}
'''


def allowed(cmdline, boot_mode, profile, uid):
    return (uid == 0 and boot_mode.strip() == 'live'
            and 'l400.demo=postgres' in cmdline.split()
            and profile.strip() in ('artifact_profile=dev', 'artifact_profile=degraded'))


def validate_mode():
    if not allowed(Path('/proc/cmdline').read_text(),
                   Path('/run/l400/boot-mode').read_text(),
                   Path('/opt/l400/profile').read_text(), os.geteuid()):
        raise RuntimeError('Demo requires explicit live boot, existing UID 0 and dev/degraded image')


class Session:
    def __init__(self):
        self.socket = socket.socket(socket.AF_UNIX)
        self.socket.settimeout(60)
        self.socket.connect(str(BASE / 'runtime.sock'))
        self.info = self.call('SESSION')['session']
        if self.info['uid'] != 0 or self.info['profile'] != 'QSECOFR':
            raise RuntimeError('Unexpected authenticated demo identity')

    def receive(self, count):
        data = b''
        while len(data) < count:
            chunk = self.socket.recv(count-len(data))
            if not chunk:
                raise EOFError('Runtime disconnected')
            data += chunk
        return data

    def call(self, command, *arguments, structured=False):
        data = json.dumps({'version': 1, 'command': command, 'arguments': arguments,
                           'structured': structured}).encode()
        self.socket.sendall(struct.pack('!I', len(data))+data)
        length = struct.unpack('!I', self.receive(4))[0]
        if length == 0 or length > 1024*1024:
            raise RuntimeError('Oversize runtime response')
        response = json.loads(self.receive(length))
        if response.get('version') != 1:
            raise RuntimeError('Unsupported runtime response version')
        if response['code'] != 'CPF0000':
            raise RuntimeError(f'{command}: {response}')
        return response


def prepare(session):
    session.call('CRTPF', 'FILE(QGPL/BATCHDB)', 'FIELDS(ID:INT,VALUE:INT)', 'KEY(ID)')
    session.call('WRTPFM', 'FILE(QGPL/BATCHDB)', 'VALUES(\'{"ID":"1","VALUE":"0"}\')')
    session.call('CRTSRCPF', 'FILE(QGPL/BATCHSRC)')
    session.call('ADDPFM', 'FILE(QGPL/BATCHSRC)', 'MBR(BATCHDB)', 'SRCTYPE(C)')
    document = session.call('L400SRC', 'OP(READ)', 'FILE(QGPL/BATCHSRC)', 'MBR(BATCHDB)', structured=True)
    revision = document['tables'][0]['rows'][0][1]
    source = "'"+SOURCE.replace("'", "''")+"'"
    session.call('L400SRC', 'OP(WRITE)', 'FILE(QGPL/BATCHSRC)', 'MBR(BATCHDB)',
                 'CONTENT('+source+')', 'REVISION('+revision+')')
    session.call('CRTPGM', 'PGM(QGPL/BATCHPG)', 'SRCFILE(QGPL/BATCHSRC)', 'SRCMBR(BATCHDB)')


def environment():
    env = dict(os.environ)
    for key in ('L400_RUNTIME_FD', 'L400_RUNTIME_SOCKET'):
        env.pop(key, None)
    env.update(L400_ROOT=str(BASE/'objects'), L400_RUN_DIR=str(BASE/'run'),
               L400_SPOOL_DIR=str(BASE/'spool'), L400_LIB_PATH='/lib/l400')
    return env


def redact(text):
    return re.sub(r"(?i)(password\s*(?:=|\s)\s*)(?:'[^']*'|\S+)", r"\1[redacted]", text)


def prepare_demo_null():
    """PROPOSAL ONLY: standard null access in an explicit disposable demo."""
    validate_mode()
    fd = os.open('/dev/null', os.O_RDONLY | os.O_NOFOLLOW | os.O_CLOEXEC | os.O_NONBLOCK)
    try:
        metadata = os.fstat(fd)
        if (not stat.S_ISCHR(metadata.st_mode) or metadata.st_rdev != os.makedev(1, 3)
                or metadata.st_uid != 0 or metadata.st_gid != 0):
            raise RuntimeError('Unexpected null device; permissions unchanged')
        mode = stat.S_IMODE(metadata.st_mode)
        if mode == 0o666:
            return
        if mode != 0o660:
            raise RuntimeError('Unexpected null permissions; no automatic policy change')
        os.fchmod(fd, 0o666)
    finally:
        os.close(fd)


def wait_postgres(pg, pg_bin):
    deadline = time.monotonic()+60
    while True:
        if pg.poll() is not None or time.monotonic()>deadline:
            raise RuntimeError('Isolated PostgreSQL failed to become ready')
        ready = subprocess.run([str(pg_bin/'pg_isready'), '-h', str(BASE/'pgsocket'),
                                '-U', 'postgres', '-d', 'postgres'], stdout=subprocess.DEVNULL,
                               stderr=subprocess.DEVNULL, timeout=5)
        if ready.returncode == 0:
            return
        time.sleep(.1)


def serve():
    prepare_demo_null()
    def stopped(signum, frame):
        raise SystemExit(128+signum)
    signal.signal(signal.SIGTERM, stopped)
    signal.signal(signal.SIGINT, stopped)
    postgres = pwd.getpwnam('postgres')  # Existing locked package account; no login password.
    os.chown(BASE, 0, postgres.pw_gid)
    os.chmod(BASE, 0o750)
    for name in ('pgdata', 'pgsocket'):
        path = BASE/name
        path.mkdir(mode=0o700)
        os.chown(path, postgres.pw_uid, postgres.pw_gid)

    def drop_postgres():
        os.setgroups([])
        os.setgid(postgres.pw_gid)
        os.setuid(postgres.pw_uid)

    pg_bin = Path('/usr/libexec/postgresql19')
    subprocess.run([str(pg_bin/'initdb'), '-D', str(BASE/'pgdata'), '--username=postgres',
                    '--auth-local=reject', '--auth-host=reject', '--encoding=UTF8', '--locale=C'],
                   check=True, preexec_fn=drop_postgres, timeout=60)
    # Only UID-0 QSECOFR maps to the administrator over this private socket.
    # Runtime-generated restricted per-job roles continue to use SCRAM.
    (BASE/'pgdata/pg_ident.conf').write_text('l400demo qsecofr postgres\n')
    (BASE/'pgdata/pg_hba.conf').write_text('local all postgres peer map=l400demo\nlocal linux400 all scram-sha-256\n')
    for name in ('pg_ident.conf', 'pg_hba.conf'):
        os.chown(BASE/'pgdata'/name, postgres.pw_uid, postgres.pw_gid)
    pg = runtime = None
    session = None
    try:
        pg = subprocess.Popen([str(pg_bin/'postgres'), '-D', str(BASE/'pgdata'),
                               '-c', 'listen_addresses=', '-c', 'unix_socket_directories='+str(BASE/'pgsocket'),
                               '-c', 'unix_socket_permissions=0700', '-c', 'password_encryption=scram-sha-256'],
                              preexec_fn=drop_postgres)
        wait_postgres(pg, pg_bin)
        subprocess.run([str(pg_bin/'psql'), '-h', str(BASE/'pgsocket'), '-U', 'postgres', '-d', 'postgres',
                        '-X', '-v', 'ON_ERROR_STOP=1', '-c', 'CREATE DATABASE linux400'], check=True, timeout=30)
        config = BASE/'database.conf'
        config.write_text(f'host={BASE}/pgsocket user=postgres dbname=linux400\n')
        env = environment()
        subprocess.run(['/opt/l400/bin/l400-bootstrap', '--quiet'], env=env, check=True, timeout=60)
        runtime = subprocess.Popen(['/opt/l400/bin/l400-runtime', '--root', env['L400_ROOT'],
                                    '--socket', str(BASE/'runtime.sock'), '--require-command-catalog', '--database-config', str(config),
                                    '--toolchain-config', str(TOOLCHAIN)], env=env)
        deadline = time.monotonic()+60
        while not (BASE/'runtime.sock').exists():
            if runtime.poll() is not None or time.monotonic()>deadline:
                raise RuntimeError('Authenticated runtime failed to start')
            time.sleep(.1)
        session = Session()
        prepare(session)
        (BASE/'ready').write_text('synthetic local PostgreSQL; ephemeral dev/degraded only\n')
        # Keep the owner/admin connection and only this runtime alive for the live session.
        while runtime.poll() is None and pg.poll() is None:
            time.sleep(1)
        raise RuntimeError('Demo service stopped')
    finally:
        (BASE/'ready').unlink(missing_ok=True)
        if session:
            session.socket.close()
        for process in (runtime, pg):
            if process is not None and process.poll() is None:
                process.terminate()
                try:
                    process.wait(timeout=15)
                except subprocess.TimeoutExpired:
                    process.kill()
                    process.wait(timeout=15)


def console():
    # Both consoles share a single disposable service; no persistent rc/service changes.
    try:
        BASE.mkdir(mode=0o700)
    except FileExistsError:
        stat = BASE.lstat()
        if BASE.is_symlink() or not BASE.is_dir() or stat.st_uid != 0 or stat.st_mode & 0o027:
            raise RuntimeError('Unsafe existing demo directory')
    with (BASE/'startup.lock').open('a') as lock:
        fcntl.flock(lock, fcntl.LOCK_EX)
        if not (BASE/'ready').is_file():
            if (BASE/'failed').is_file():
                print((BASE/'failed').read_text(), file=sys.stderr)
                raise RuntimeError('Demo startup failed previously; reboot for a fresh ephemeral fixture')
            with (BASE/'service.log').open('ab') as log:
                process = subprocess.Popen([sys.executable, __file__, '--serve'], stdin=subprocess.DEVNULL,
                                           stdout=log, stderr=log, start_new_session=True)
                deadline = time.monotonic()+300
                while not (BASE/'ready').is_file():
                    if process.poll() is not None or time.monotonic()>deadline:
                        if process.poll() is None:
                            process.terminate()
                            process.wait(timeout=30)
                        detail = redact((BASE/'service.log').read_text(errors='replace')[-8192:])
                        (BASE/'failed').write_text(detail)
                        print(detail, file=sys.stderr)
                        raise RuntimeError('Demo startup failed; see /run/l400-live-demo/service.log')
                    time.sleep(.2)
    env = environment()
    env['L400_RUNTIME_SOCKET'] = str(BASE/'runtime.sock')
    print('Linux/400 synthetic live PostgreSQL demo ready; no persistent data or TCP.', flush=True)
    os.execve('/usr/local/bin/os400-tui', ['os400-tui'], env)


if __name__ == '__main__':
    os.umask(0o077)
    validate_mode()
    if sys.argv[1:] == ['--serve']:
        serve()
    elif not sys.argv[1:]:
        console()
    else:
        raise SystemExit('No supported option')
