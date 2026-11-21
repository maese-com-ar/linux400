#!/usr/bin/env python3
"""Offline x86_64 UEFI install and disk-only boot, using a fresh qcow2 only."""

import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import select
import shutil
import subprocess
import time

from test_ci_iso_boot import guest_arguments, stage_visible, visible_text


def install_arguments(iso, firmware, variables, disk):
    args = guest_arguments(iso, firmware, variables)
    args += ["-drive", f"if=virtio,format=qcow2,file={disk}"]
    return args


def disk_only_arguments(iso, firmware, variables, disk):
    args = install_arguments(iso, firmware, variables, disk)
    cdrom = next(i for i, item in enumerate(args) if item.startswith('if=ide,media=cdrom,'))
    del args[cdrom - 1:cdrom + 1]
    args[args.index('-boot') + 1] = 'order=c'
    return args


class Guest:
    def __init__(self, args, log):
        self.args = args
        self.log = log
        self.serial = ''

    def __enter__(self):
        self.stream = self.log.open('xb')
        try:
            self.process = subprocess.Popen(
                self.args, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                stderr=subprocess.STDOUT, bufsize=0)
        except BaseException:
            self.stream.close()
            raise
        return self

    def __exit__(self, *_):
        try:
            if self.process.poll() is None:
                self.process.terminate()
                try:
                    self.process.wait(timeout=10)
                except subprocess.TimeoutExpired:
                    self.process.kill()
                    self.process.wait(timeout=10)
        finally:
            self.process.stdin.close()
            self.process.stdout.close()
            self.stream.close()

    def read(self):
        data = os.read(self.process.stdout.fileno(), 65536)
        self.stream.write(data)
        self.stream.flush()
        self.serial += data.decode('utf-8', errors='replace')
        if len(self.serial) > 2 * 1024 * 1024:
            raise RuntimeError('Guest serial exceeded 2MiB')
        return data

    def see(self, label, predicate, seconds=360):
        deadline = time.monotonic() + seconds
        while True:
            if any(marker in self.serial for marker in (
                'Kernel panic - not syncing:', 'La instalacion fallo. Presione Enter',
                'Usuario mega.io:', 'Ingrese sus credenciales de mega.io')):
                raise RuntimeError('Guest failed; see preserved serial log')
            if predicate(self.serial):
                return
            if time.monotonic() >= deadline:
                raise TimeoutError(f'Timed out waiting for {label}')
            if select.select([self.process.stdout], [], [], .2)[0] and not self.read():
                raise RuntimeError(f'Guest stopped before {label}: exit {self.process.wait(timeout=5)}')

    def send(self, data):
        self.process.stdin.write(data)
        self.process.stdin.flush()

    def poweroff(self):
        deadline = time.monotonic() + 45
        while True:
            if time.monotonic() >= deadline:
                raise TimeoutError('Guest did not power off')
            if select.select([self.process.stdout], [], [], .2)[0] and not self.read():
                if self.process.wait(timeout=5) != 0:
                    raise RuntimeError('Guest poweroff returned a nonzero exit')
                return


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--iso', type=Path, required=True)
    parser.add_argument('--work-dir', type=Path, required=True)
    parser.add_argument('--source-commit', default=os.environ.get('GITHUB_SHA'))
    parser.add_argument('--firmware-dir', type=Path, default=Path('/usr/share/OVMF'))
    args = parser.parse_args()
    if not re.fullmatch(r'[a-f0-9]{40}', args.source_commit or ''):
        parser.error('Exact 40-hex source commit required')
    iso = args.iso.resolve(strict=True)
    firmware = args.firmware_dir.resolve() / 'OVMF_CODE_4M.fd'
    template = args.firmware_dir.resolve() / 'OVMF_VARS_4M.fd'
    if not all(path.is_file() for path in (iso, firmware, template)):
        parser.error('ISO and ordinary OVMF images must be regular files')
    if not all(shutil.which(name) for name in ('qemu-system-x86_64', 'qemu-img')):
        parser.error('qemu-system-x86_64 and qemu-img required')

    # New private workspace; never borrow an existing disk, host device or backing file.
    args.work_dir.mkdir(mode=0o700, parents=True, exist_ok=False)
    work = args.work_dir.resolve()
    variables = work / 'OVMF_VARS.fd'
    disk = work / 'guest.qcow2'
    if any(',' in str(path) for path in (iso, firmware, variables, disk)):
        parser.error('QEMU argument paths cannot contain commas')
    shutil.copyfile(template, variables)
    with iso.open('rb') as stream:
        digest = hashlib.file_digest(stream, 'sha256').hexdigest()
    evidence = {'source_commit': args.source_commit, 'iso_sha256': digest,
                'scope': 'actual offline OVMF/TCG UI install and disk-only authenticated sign-on; no full/RC claim',
                'checks': [], 'status': 'failed',
                'qemu_version': subprocess.check_output(
                    ['qemu-system-x86_64', '--version'], text=True).splitlines()[0]}

    def observed(label):
        evidence['checks'].append(label)
        print(label, flush=True)

    try:
        subprocess.run(['qemu-img', 'create', '-f', 'qcow2', str(disk), '16G'],
                       check=True, timeout=15, capture_output=True)
        install = install_arguments(iso, firmware, variables, disk)
        disk_only = disk_only_arguments(iso, firmware, variables, disk)
        evidence.update(install_argv=install, disk_only_argv=disk_only)
        with Guest(install, work / 'install.log') as guest:
            guest.see('GRUB install entry', lambda text: 'Linux/400 Install' in text, 90)
            guest.send(b'\x1b[B\x1b[B\r')
            guest.see('disk selection', lambda text: 'Linux/400 Installation Manager' in text
                      and 'Ingrese el disco destino' in text
                      and bool(re.search(r'(?m)^/dev/vda\s+16G\b', text)))
            observed('Installer displayed the new 16G virtio guest disk')
            guest.send(b'/dev/vda\r')
            guest.see('explicit destructive-action confirmation',
                      lambda text: 'Destino seleccionado: /dev/vda' in text
                      and 'Escriba INSTALL' in text, 30)
            observed('Installer confirmed exact disposable destination /dev/vda')
            guest.send(b'INSTALL\r')
            guest.see('successful install and power-off menu',
                      lambda text: '=== Linux/400 instalado ===' in text
                      and 'Instalacion completada.' in text and '[P]oweroff' in text)
            observed('Installer completed and offered guest poweroff')
            guest.send(b'P\r')
            guest.poweroff()
            observed('Guest powered off cleanly')

        with Guest(disk_only, work / 'installed-boot.log') as guest:
            guest.see('installed sign-on', lambda text: stage_visible(text, 'sign-on'))
            observed('Observed installed Sign On with ISO detached')
            guest.send(b'QSECOFR\tl400\r')  # Public defaults for this disposable, offline image.
            guest.see('installed main menu', lambda text: stage_visible(text, 'menu'), 60)
            observed('Observed authenticated main menu from installed disk')
        with iso.open('rb') as stream:
            if hashlib.file_digest(stream, 'sha256').hexdigest() != digest:
                raise RuntimeError('ISO changed during qualification')
        evidence['status'] = 'passed'
    except Exception as error:
        evidence['error'] = str(error)
        raise
    finally:
        (work / 'summary.json').write_text(json.dumps(evidence, indent=2) + '\n')


if __name__ == '__main__':
    main()
