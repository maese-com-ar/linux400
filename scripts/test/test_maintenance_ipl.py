"""Signed maintenance across independent rescue, power loss and real UEFI boots."""
import json
from pathlib import Path
import shutil
import subprocess
import tempfile
import time
import uuid

from test_ci_iso_install import Guest, catalog_guid, disk_only_arguments, installed_session, ptf_screen_visible
from test_ci_iso_boot import stage_visible, visible_text
from test_installed_kernel import digest
from test_system_recovery import drive, layer

OPERATOR = Path(__file__).with_name('installed_ptf_probe.py')
LOSS = 'L400-PTF-POWER-LOSS'


def verify_screen(guest, phase):
    active = phase == 'schedule'

    def confirmed(serial):
        return ptf_screen_visible(serial, active)

    guest.send(b'WRKPTF\r')
    guest.see('installed PTF level', confirmed, seconds=30)
    frames = [len(guest.serial)]
    guest.send(b'\x1b[21~')
    guest.see('separate staging view', lambda t: 'PTF Staging' in visible_text(t), seconds=30)
    frames.append(len(guest.serial))
    guest.send(b'\x1b[21~')
    guest.see('return to installed PTFs', confirmed, seconds=30)
    frames.append(len(guest.serial))
    guest.send(b'\x1b[24~')
    guest.see('main menu after WRKPTF', lambda t: stage_visible(t, 'menu'), seconds=30)
    return frames


def run_guest(argv, log, interrupt):
    with log.open('xb') as stream:
        guest = subprocess.Popen(argv, stdin=subprocess.DEVNULL, stdout=stream, stderr=subprocess.STDOUT)
        try:
            end = time.monotonic() + 600
            while guest.poll() is None:
                if time.monotonic() >= end:
                    raise TimeoutError(f'Maintenance exceeded deadline. See {log}')
                if interrupt and LOSS in log.read_text(errors='replace').splitlines():
                    guest.kill()
                    guest.wait(timeout=20)
                    return
                time.sleep(.2)
            if guest.returncode or interrupt:
                raise RuntimeError(f'Unexpected maintenance guest termination. See {log}')
        finally:
            if guest.poll() is None:
                guest.kill()
                guest.wait(timeout=20)


def action(iso, stage, disk, accel, logs, phase):
    ticket = str(uuid.uuid4())
    medium = stage / f'{phase}.qcow2'
    subprocess.run(['qemu-img', 'create', '-q', '-f', 'qcow2', medium, '128M'], check=True, timeout=30)
    initrd = stage / 'ptf-initrd'
    shutil.copyfile(stage / 'original', initrd)
    with initrd.open('ab') as stream:
        stream.write(layer(stage, ticket, phase, OPERATOR))
    argv = ['qemu-system-x86_64', '-accel', accel, '-m', '2304', '-smp', '2', '-machine', 'q35',
            '-monitor', 'none', '-display', 'none', '-nic', 'none', '-no-reboot', '-serial', 'stdio',
            '-kernel', stage / 'kernel', '-initrd', initrd, '-uuid', ticket,
            '-drive', f'if=ide,media=cdrom,format=raw,readonly=on,file={iso}',
            *drive('system', disk, 'patch', ticket), *drive('package', medium, 'package', ticket),
            '-append', f'console=ttyS0,115200 quiet l400.rescue=1 rdinit=/probe/init panic=2 l400.test={ticket}']
    if accel == 'kvm':
        argv += ['-cpu', 'host']
    logfile = logs / f'{phase}.log'
    run_guest(argv, logfile, phase == 'interrupt')
    text = logfile.read_text(errors='replace')
    if 'L400-IMAGE-FAIL' in text:
        raise RuntimeError(f'Failed maintenance check. See {logfile}')
    if phase == 'interrupt':
        if 'PASS untrusted signer, bad signature and incompatible prerequisite rejected' not in text:
            raise ValueError('Power loss before validation')
        return dict(uuid=ticket, phase=phase)
    if text.count('L400-PTF-OK ') != 1:
        raise RuntimeError(f'Incomplete maintenance operation. See {logfile}')
    receipt = json.loads(text.split('L400-PTF-OK ')[1].splitlines()[0])
    if receipt['phase'] != phase or receipt['uuid'] != ticket:
        raise ValueError('Unexpected maintenance guest identity')
    return receipt


def exercise(iso, work, firmware, template, accel, password, report, observed, recovered=None):
    logs = work / 'maintenance'
    logs.mkdir(mode=0o700)
    source = recovered or work / 'guest.qcow2'
    before = digest(source)
    result = {'screens': {}}
    with tempfile.TemporaryDirectory(dir=logs) as name:
        stage = Path(name)
        disk = stage / 'maintenance.qcow2'
        subprocess.run(['qemu-img', 'convert', '-f', 'qcow2', '-O', 'qcow2', source, disk],
                       check=True, timeout=300)
        with (logs / 'extract.log').open('xb') as log:
            subprocess.run(['xorriso', '-osirrox', 'on', '-indev', iso, '-extract', '/boot/vmlinuz',
                            stage / 'kernel', '-extract', '/boot/initramfs.img', stage / 'original'],
                           check=True, timeout=120, stdout=log, stderr=subprocess.STDOUT)
        variables = stage / 'vars.fd'
        shutil.copyfile(template, variables)
        for phase in ('interrupt', 'schedule', 'remove', 'verify'):
            result[phase] = action(iso, stage, disk, accel, logs, phase)
            if phase == 'verify':
                break
            argv = disk_only_arguments(iso, firmware, variables, disk)
            argv[argv.index('-accel') + 1] = accel
            if accel == 'kvm':
                argv += ['-cpu', 'host']
            with Guest(argv, logs / f'{phase}-boot.log', password) as guest:
                def inspect():
                    result['screens'][phase] = verify_screen(guest, phase)

                installed_session(guest, report['dtaara_marker'], report['sql_marker'], False, observed,
                                  inspect, 'FULL' if report.get('catalog_pool_guid') else 'DEGRADED')
                if report.get('catalog_pool_guid') and catalog_guid(guest.serial) != report['catalog_pool_guid']:
                    raise ValueError('Wrong ZFS pool after maintenance')
            observed(f'PTF {phase} verified by a disk-only UEFI boot')
        if recovered:
            from test_application_recovery import observe
            result['recheck'] = observe(stage, disk, report.get('catalog_pool_guid'), accel, logs, 'recheck')
    if digest(source) != before:
        raise ValueError('Maintenance changed the source disk')
    result.update(original_sha256=before, logs={path.name: digest(path) for path in logs.glob('*.log')},
                  operator_sha256=digest(OPERATOR))
    return result
