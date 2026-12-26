#!/usr/bin/python3 -I
"""Console enrollment and a strictly interactive, opt-in installed SSH service."""
import base64
from datetime import UTC, datetime
import getpass
import grp
from ipaddress import IPv4Address, IPv4Interface
import json
import os
from pathlib import Path
import pwd
import re
import subprocess
import sys
import time
import warnings

CONFIG = Path('/etc/l400')
SHELL = '/usr/local/bin/l400-session'
ENV = dict(PATH='/usr/sbin:/usr/bin:/sbin:/bin', LANG='C', HOME='/')
MAX_USERS = 32
HOST_KEY = 'ssh_host_ed25519_key'
KEY_DIR = 'terminal-keys'
ACCESS = 'terminals.json'


def run(*command, data=None):
    return subprocess.run(command, input=data or b'', env=ENV, check=True, timeout=20,
                          stdout=subprocess.PIPE).stdout.decode('utf-8').strip()


def valid_name(value):
    return bool(re.fullmatch(r'[a-z][a-z0-9]{0,9}', value)) and value not in {
        'qsecofr', 'root', 'qsys', 'qpgmr', 'qsysopr', 'qpublic', 'public', 'l400users'}


def logical_key(line):
    """Keep only the public key, never client-supplied authorized_keys options."""
    pieces = line.strip().split()
    if len(pieces) < 2 or pieces[0] != 'ssh-ed25519' or len(pieces[1]) != 68:
        raise ValueError('Se necesita una clave pública ssh-ed25519.')
    blob = base64.b64decode(pieces[1], validate=True)
    if (blob[:19] != b'\0\0\0\x0bssh-ed25519\0\0\0\x20' or len(blob) != 51
            or base64.b64encode(blob).decode() != pieces[1]):
        raise ValueError('Clave pública inválida.')
    return 'ssh-ed25519 ' + pieces[1]


def network(address, gateway):
    if not re.fullmatch(r'[0-9.]+/[0-9]{1,2}', address):
        raise ValueError('Use una dirección IPv4 con prefijo.')
    local = IPv4Interface(address)

    def usable(ip):
        return (not (ip.is_multicast or ip.is_loopback or ip.is_unspecified or ip.is_reserved)
                and ip in local.network and ip not in (local.network.broadcast_address, local.network.network_address))

    if local.network.prefixlen not in range(1, 31) or not usable(local.ip):
        raise ValueError('Dirección de terminal inválida.')
    if gateway and (not usable(IPv4Address(gateway)) or gateway == str(local.ip)):
        raise ValueError('Puerta de enlace inválida.')
    return local


def interfaces():
    result = {}
    for entry in Path('/sys/class/net').iterdir():
        mac = (entry / 'address').read_text().strip()
        if (entry.name != 'lo' and re.fullmatch(r'[a-zA-Z][a-zA-Z0-9_.-]{0,14}', entry.name)
                and re.fullmatch(r'(?:[0-9a-f]{2}:){5}[0-9a-f]{2}', mac)
                and mac != '00:00:00:00:00:00' and not int(mac[:2], 16) & 1):
            result[entry.name] = mac
    return result


def configure_clock():
    while True:
        now = datetime.now(UTC).strftime('%Y-%m-%d %H:%M:%S')
        value = input(f'Hora UTC [{now}] (AAAA-MM-DD hh:mm:ss o Enter): ').strip()
        if not value:
            return
        try:
            instant = datetime.strptime(value, '%Y-%m-%d %H:%M:%S').replace(tzinfo=UTC)
            if instant.year not in range(2020, 2100):
                raise ValueError()
        except ValueError:
            print('Fecha UTC inválida.')
            continue
        if input(f'Para guardar {instant} en el reloj escriba UTC: ').strip() == 'UTC':
            time.clock_settime(time.CLOCK_REALTIME, instant.timestamp())
            run('/sbin/hwclock', '--systohc', '--utc')
            return


def local_hash(user):
    with warnings.catch_warnings():
        warnings.simplefilter('error', getpass.GetPassWarning)
        while True:
            first = getpass.getpass(f'Clave local de {user}: ')
            again = getpass.getpass(f'Confirmar clave de {user}: ')
            if first == again and re.fullmatch(r'[!-~]{12,128}', first):
                break
            print('Use dos claves iguales de 12 a 128 caracteres ASCII sin espacios.')
        result = run('/bin/busybox', 'mkpasswd', '-m', 'sha512', '-P', '0',
                     data=first.encode() + b'\n')
    if not re.fullmatch(r'\$6\$[A-Za-z0-9./]{1,16}\$[A-Za-z0-9./]{86}', result):
        raise RuntimeError('No se pudo proteger la credencial.')
    return result


def ask_key(user, enrolled):
    while True:
        entry = input(f'Clave SSH pública de {user} (Enter para sólo consola): ').strip()
        if not entry:
            return None
        try:
            key = logical_key(entry)
            if key in enrolled:
                raise ValueError('La clave ya identifica a otro operador.')
            print(run('/usr/bin/ssh-keygen', '-lf', '-', data=(key + '\n').encode()))
            return key
        except (ValueError, subprocess.CalledProcessError):
            print('Use una clave pública Ed25519 válida y propia.')


def ask_network():
    choices = interfaces()
    if not choices:
        print('Sin adaptadores. Se mantiene únicamente el acceso local.')
        return None
    while True:
        for interface, mac in sorted(choices.items()):
            print(interface, mac)
        interface = input('Interfaz SSH (Enter para cancelar): ').strip()
        if not interface:
            return None
        if interface not in choices or list(choices.values()).count(choices[interface]) != 1:
            print('Seleccione una interfaz con MAC única.')
            continue
        address = input('IPv4/prefijo: ').strip()
        gateway = input('Puerta de enlace (opcional): ').strip()
        try:
            local = network(address, gateway)
        except ValueError:
            print('Revise la dirección, el prefijo y la puerta de enlace.')
            continue
        if input(f'Para habilitar la terminal en {local.ip}:22 escriba SSH: ').strip() == 'SSH':
            return dict(address=str(local), gateway=gateway, mac=choices[interface])
        return None


def account_names(root, name):
    return {line.split(':')[0] for line in (root / 'etc' / name).read_text().splitlines()}


def enroll(root, registered_groups=None):
    """Create local profiles in a fresh target. Existing groups are never selectable."""
    command = ['/bin/busybox', 'chroot', str(root), '/bin/busybox']
    reserved = account_names(root, 'passwd') | account_names(root, 'group')
    groups, keys = set(), {}
    total = 0
    print('Operadores locales en tty2 a tty6. SSH sólo con clave pública y confirmación.')
    while total < MAX_USERS:
        user = input('Perfil de operador (Enter para terminar): ').strip().lower()
        if not user:
            break
        if not valid_name(user) or user in reserved or user in groups:
            print('Use un nombre libre de 1 a 10 letras y números que empiece con letra.')
            continue
        while True:
            group = input('Grupo de aplicación (opcional): ').strip().lower()
            if not group or (valid_name(group) and group not in reserved and group != user):
                break
            print('Nombre de grupo inválido o reservado.')
        password = local_hash(user)
        key = ask_key(user, keys.values())
        if group and group not in groups:
            run(*command, 'addgroup', group)
            groups.add(group)
        run(*command, 'adduser', '-D', '-H', '-s', SHELL, user)
        home = root / 'home' / user
        home.mkdir()
        home.chmod(0o755)
        run(*command, 'chpasswd', '-e', data=f'{user}:{password}\n'.encode())
        del password
        run(*command, 'addgroup', user, 'l400users')
        if group:
            run(*command, 'addgroup', user, group)
        if key:
            keys[user] = key
        reserved.add(user)
        total += 1
        print(f'Perfil {user.upper()} creado.')
    if registered_groups is not None:
        for row in (root / 'etc/group').read_text().splitlines():
            name, _, gid, _ = row.split(':')
            if name in groups:
                registered_groups[name] = int(gid)
        if set(registered_groups) != groups:
            raise RuntimeError('No se pudo confirmar la identidad de los grupos.')
    return keys


def provision(root):
    from l400_installed_database import check_directory, write_config
    if (os.geteuid() != 0 or not os.isatty(0) or not os.isatty(1)
            or root == Path('/') or root.resolve(strict=True) != root or not root.is_mount()
            or Path('/run/l400/boot-mode').read_text().strip() != 'install'):
        raise RuntimeError('Se necesita la consola de instalación y un destino montado.')
    config = root / CONFIG.relative_to('/')
    for directory in (root, root / 'etc', root / 'home'):
        check_directory(directory)
    if os.path.lexists(config):
        raise RuntimeError('No se admite sobrescribir los accesos de otra instalación.')
    configure_clock()
    groups = {}
    keys = enroll(root, groups)
    settings = ask_network() if keys else None
    if groups or settings:
        config.mkdir()
        config.chmod(0o755)
    if groups:
        write_config(config / 'application-groups.json', json.dumps(groups, sort_keys=True))
    if not settings:
        print('Acceso remoto desactivado.')
        return
    directory = config / KEY_DIR
    directory.mkdir()
    directory.chmod(0o755)
    for user, key in keys.items():
        write_config(directory / user, f'restrict,pty {key}\n', 0o644)
    host = config / HOST_KEY
    run('/usr/bin/ssh-keygen', '-q', '-t', 'ed25519', '-N', '', '-C', 'Linux400', '-f', str(host))
    print('Huella de la terminal:', run('/usr/bin/ssh-keygen', '-lf', str(host) + '.pub'))
    print('Clave de host:', Path(str(host) + '.pub').read_text().strip())
    write_config(config / ACCESS, json.dumps(dict(settings, users=sorted(keys), version=1)) + '\n')


def ssh_command(ip, users):
    if not users or len(users) > MAX_USERS or any(not valid_name(user) for user in users):
        raise ValueError('Invalid SSH user list')
    options = [
        f'ListenAddress {IPv4Address(ip)}', 'AddressFamily inet', 'Port 22',
        f'HostKey {CONFIG / HOST_KEY}', f'AuthorizedKeysFile {CONFIG / KEY_DIR}/%u',
        'PidFile /run/l400/terminal.pid', 'AllowGroups l400users', 'AllowUsers ' + ' '.join(users),
        'PermitRootLogin no', 'PermitEmptyPasswords no', 'PasswordAuthentication no',
        'KbdInteractiveAuthentication no', 'AuthenticationMethods publickey',
        'PubkeyAuthentication yes', 'PubkeyAcceptedAlgorithms ssh-ed25519',
        'StrictModes yes', 'DisableForwarding yes', 'PermitTunnel no', 'X11Forwarding no',
        'PermitUserRC no', 'PermitUserEnvironment no', f'ForceCommand {SHELL}',
        'MaxSessions 1', 'MaxAuthTries 3', 'LoginGraceTime 30', 'PrintMotd no', 'UseDNS no',
    ]
    return ['/usr/sbin/sshd', '-f', '/dev/null', *[item for option in options for item in ('-o', option)]]


def prepare_listener(override=None):
    from l400_installed_database import check_directory, read_config
    config = json.loads(read_config(CONFIG / ACCESS))
    if set(config) != {'address', 'mac', 'gateway', 'users', 'version'} or config['version'] != 1:
        raise ValueError('Invalid terminal configuration')
    if override is not None:
        config.update({key: override[key] for key in ('address', 'gateway', 'mac')})
    local = network(config['address'], config['gateway'])
    device, = [name for name, mac in interfaces().items() if mac == config['mac']]
    users = config['users']
    if not isinstance(users, list) or users != sorted(set(users)):
        raise ValueError('Expected unique terminal profiles')
    command = ssh_command(local.ip, users)
    read_config(CONFIG / HOST_KEY)
    check_directory(CONFIG / KEY_DIR)
    keys = set()
    group = grp.getgrnam('l400users')
    for user in users:
        entry = pwd.getpwnam(user)
        if (entry.pw_uid < 1000 or entry.pw_gid == 0 or entry.pw_shell != SHELL
                or pwd.getpwuid(entry.pw_uid).pw_name != user or user not in group.gr_mem):
            raise ValueError('Terminal account changed')
        line = read_config(CONFIG / KEY_DIR / user, private=False)
        key = logical_key(line.removeprefix('restrict,pty '))
        if line != f'restrict,pty {key}\n' or key in keys:
            raise ValueError('Invalid terminal key or key options')
        keys.add(key)
    run(*command, '-t')
    configure_address(device, local, config['gateway'])
    return command


def configure_address(device, local, gateway):
    ip = '/sbin/ip'
    current = run(ip, 'addr', 'show', 'dev', device)
    addresses = re.findall(r'\binet (\S+)', current)
    if addresses and addresses != [str(local)]:
        raise RuntimeError('Interface already has other addresses')
    existing = [line for line in run(ip, 'route', 'show').splitlines() if line.startswith('default ')]
    if existing and (not gateway or any(line.split()[:5] != ['default', 'via', gateway, 'dev', device]
                                        for line in existing)):
        raise RuntimeError('Another default route exists')
    run(ip, 'link', 'set', 'dev', device, 'up')
    if not addresses:
        run(ip, 'addr', 'add', str(local), 'dev', device)
    if gateway:
        if not existing:
            run(ip, 'route', 'add', 'default', 'via', gateway, 'dev', device)


def start(override=None):
    """An unavailable peripheral must not prevent local administrative recovery."""
    if not os.path.lexists(CONFIG / ACCESS):
        return None
    try:
        command = prepare_listener(override)
        return subprocess.Popen([*command, '-D', '-e'], stdin=subprocess.DEVNULL, env=ENV, cwd='/')
    except (OSError, ValueError, KeyError, TypeError, RuntimeError, subprocess.SubprocessError) as exc:
        print(f'SSH desactivado. Revise la interfaz y los perfiles ({type(exc).__name__}).',
              file=sys.stderr, flush=True)
        return None


if __name__ == '__main__':
    if len(sys.argv) != 2:
        raise SystemExit('Expected target mount')
    os.umask(0o077)
    sys.path.insert(0, str(Path(__file__).resolve().parent))
    provision(Path(sys.argv[1]))
