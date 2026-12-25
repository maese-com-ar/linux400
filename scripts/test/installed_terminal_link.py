"""Two QEMU guests share one in-process socketpair and no external network."""
from contextlib import contextmanager
import gzip
import hashlib
import json
from pathlib import Path
import re
import secrets
import shutil
import socket
import subprocess
import tempfile

from test_ci_iso_install import Guest
from test_installed_kernel import SHIM

ROOT = Path(__file__).resolve().parent
USERS = ('operone', 'opertwo')
LAUNCH = """#!/bin/sh
export PATH=/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin
unset LD_LIBRARY_PATH
mkdir -p /dev/pts
mount -t devpts devpts /dev/pts || exit 1
ip link set lo up
ip link set eth0 up
ip addr add 192.0.2.11/24 dev eth0
/usr/bin/python3 -B -u /run/probe/terminal_client.py || echo L400-SSH-FAIL
poweroff -f
"""


def nic(fd, mac):
    # QEMU uses an already-connected anonymous stream. Neither end listens
    # on the host or uses a bridge, TAP, SLIRP, forwarding or a real NIC.
    return ['-netdev', f'socket,id=link0,fd={fd}',
            '-device', f'virtio-net-pci,netdev=link0,mac=52:54:00:40:00:{mac}']


class TerminalLink:
    def __init__(self, resources, work, iso, accel):
        self.temp = Path(resources.enter_context(tempfile.TemporaryDirectory(dir=work)))
        self.probe = self.temp / 'probe'
        self.probe.mkdir()
        self.iso = iso
        self.work = work
        self.accel = accel
        self.host_key = None
        for name in USERS:
            subprocess.run(['ssh-keygen', '-qt', 'ed25519', '-N', '', '-C', name, '-f', self.probe / name],
                           timeout=15, check=True)
        with (work / 'client-extract.log').open('xb') as stream:
            subprocess.run(['xorriso', '-osirrox', 'on', '-indev', iso,
                            '-extract', '/boot/vmlinuz', self.temp / 'kernel',
                            '-extract', '/boot/initramfs.img', self.temp / 'initrd'],
                           check=True, timeout=90, stdout=stream, stderr=subprocess.STDOUT)

    @contextmanager
    def server(self, argv, logfile, password):
        offset = argv.index('-nic')
        if argv[offset + 1] != 'none':
            raise ValueError('Server must start isolated')
        left, right = socket.socketpair()
        with left, right:
            self.client = right.fileno()
            args = argv[:offset] + nic(left.fileno(), '10') + argv[offset + 2:]
            with Guest(args, logfile, password, pass_fds=(left.fileno(),)) as guest:
                yield guest

    def enroll(self, guest):
        position = 0

        def enter(prompt, answer):
            nonlocal position
            guest.see(prompt, lambda text: prompt in text[position:], 45)
            position = len(guest.serial)
            guest.send((answer + '\r').encode())

        for user in USERS:
            password = 'Op1X' + secrets.token_hex(8)
            guest.secrets.append(password)
            enter('Perfil de operador (Enter para terminar): ', user)
            enter('Grupo de aplicación (opcional): ', 'frontend')
            enter(f'Clave local de {user}: ', password)
            enter(f'Confirmar clave de {user}: ', password)
            enter(f'Clave SSH pública de {user}', (self.probe / f'{user}.pub').read_text().strip())
        enter('Perfil de operador (Enter para terminar): ', '')
        enter('Interfaz SSH (Enter para cancelar): ', 'eth0')
        enter('IPv4/prefijo: ', '192.0.2.10/24')
        enter('Puerta de enlace (opcional): ', '')
        enter('192.0.2.10:22 escriba SSH: ', 'SSH')
        pattern = r'Clave de host: (ssh-ed25519 [a-zA-Z0-9/+]{68}) Linux400'
        guest.see('installation host key', lambda text: re.search(pattern, text), 45)
        self.host_key, = re.findall(pattern, guest.serial)
        self.prepare()

    def prepare(self):
        # Only the disposable client gets the private keys. The target guest
        # is uninstrumented and receives the public half over its console.
        (self.probe / 'known_hosts').write_text('192.0.2.10 ' + self.host_key + '\n')
        for name in ['terminal_client.py', 'test_ci_iso_boot.py']:
            shutil.copyfile(ROOT / name, self.probe / name)
        for name, content in [('init', SHIM), ('launch', LAUNCH)]:
            path = self.probe / name
            path.write_text(content)
            path.chmod(0o755)
        names = ['probe', *sorted(str(path.relative_to(self.temp)) for path in self.probe.iterdir())]
        archive = subprocess.check_output(['cpio', '--quiet', '-o', '-H', 'newc', '--owner', '0:0'],
                                          input=('\n'.join(names) + '\n').encode(), cwd=self.temp)
        initrd = self.temp / 'initrd'
        initrd.chmod(0o600)
        with initrd.open('ab') as stream:
            stream.write(gzip.compress(archive, mtime=0))

    def exercise(self, stage):
        argv = ['qemu-system-x86_64', '-accel', self.accel, '-m', '1536', '-smp', '2', '-machine', 'q35',
                '-monitor', 'none', '-display', 'none', '-no-reboot', '-serial', 'stdio',
                *nic(self.client, '11'), '-kernel', self.temp / 'kernel', '-initrd', self.temp / 'initrd',
                '-drive', f'if=ide,media=cdrom,format=raw,readonly=on,file={self.iso}',
                '-append', f'console=ttyS0,115200 quiet rdinit=/probe/init panic=2 l400.clientstage={stage}']
        if self.accel == 'kvm':
            argv += ['-cpu', 'host']
        log = self.work / f'ssh-{stage}.log'
        with log.open('xb') as stream:
            subprocess.run(argv, stdin=subprocess.DEVNULL, stdout=stream, stderr=subprocess.STDOUT,
                           pass_fds=(self.client,), timeout=240, check=True)
        text = log.read_text(errors='replace')
        if 'L400-SSH-FAIL' in text or text.count('L400-SSH-OK ') != 1:
            raise RuntimeError(f'Failed SSH exercise. See {log}')
        summary = json.loads(text.split('L400-SSH-OK ')[1].splitlines()[0])
        summary.update(server_key_hash=hashlib.sha256(self.host_key.encode()).hexdigest(),
                       transport='anonymous socketpair between two isolated QEMU guests')
        return summary
