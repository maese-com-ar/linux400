"""Transfer the encrypted system through a separate guest-only volume.

Only the recovery *operator* is automated through a private initramfs.
Both the original and recovered machines boot unmodified installed disks.
"""
import gzip
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import uuid

import recovery_reference as reference_run
from test_ci_iso_boot import BRAND
from test_ci_iso_install import Guest, catalog_guid, disk_only_arguments, installed_session
from test_installed_kernel import SHIM, digest

PROBE = Path(__file__).with_name('system_image_probe.py')
LAUNCH = """#!/bin/sh
export PATH=/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin
unset LD_LIBRARY_PATH
/usr/bin/python3 -I -u /run/probe/system_image_probe.py || echo L400-IMAGE-FAIL
sync
poweroff -f
"""


def layer(stage, ticket, phase, operator=PROBE):
    probe = stage / 'probe'
    probe.mkdir(exist_ok=True)
    (probe / 'uuid').write_text(ticket)
    (probe / 'phase').write_text(phase)
    shutil.copyfile(operator, probe / operator.name)
    for name, script in [('init', SHIM), ('launch', LAUNCH.replace(PROBE.name, operator.name))]:
        path = probe / name
        path.write_text(script)
        path.chmod(0o755)
    names = ['probe', *sorted(str(path.relative_to(stage)) for path in probe.iterdir())]
    archive = subprocess.check_output(['cpio', '--quiet', '-o', '-H', 'newc', '--owner', '0:0'],
                                      input=('\n'.join(names) + '\n').encode(), cwd=stage)
    return gzip.compress(archive, mtime=0)


def drive(name, path, label, ticket, readonly=False, raw=False):
    fmt = 'raw' if raw else 'qcow2'
    mode = 'on' if readonly else 'off'
    if ',' in str(path):
        raise ValueError('Use paths without commas')
    return ['-drive', f'if=none,id={name},format={fmt},file={path},readonly={mode}',
            '-device', f'virtio-blk-pci,drive={name},serial={label}{ticket[:10]}']


def transfer(iso, source, stage, accel, logs, pool, *, reference=False, upgrade=False):
    from test_application_recovery import observe
    medium = stage / 'savefile.qcow2'
    destination = stage / 'restored.qcow2'
    disks = (reference_run.MEDIUM_GIB, reference_run.SYSTEM_GIB) if reference else (6, 16)
    if reference and upgrade:
        raise ValueError('Use a separate upgrade fixture')
    upgraded = stage / 'upgraded.qcow2'
    outputs = [(medium, disks[0]), (destination, disks[1])]
    if upgrade:
        outputs.append((upgraded, disks[1]))
    for path, gib in outputs:
        size = f'{gib}G'
        subprocess.run(['qemu-img', 'create', '-q', '-f', 'qcow2', path, size], check=True, timeout=30)
    with (logs / 'extract.log').open('xb') as log:
        subprocess.run(['xorriso', '-osirrox', 'on', '-indev', iso, '-extract', '/boot/vmlinuz',
                        stage / 'kernel', '-extract', '/boot/initramfs.img', stage / 'original'],
                       check=True, timeout=120, stdout=log, stderr=subprocess.STDOUT)
    application = stage / 'orders.qcow2'
    subprocess.run(['qemu-img', 'convert', '-f', 'qcow2', '-O', 'qcow2', source, application],
                   check=True, timeout=300)
    results = {'prepare': observe(stage, application, pool, accel, logs, 'prepare', reference=reference)}
    if reference:
        reference_run.mark(logs, 'saving', application)
    # Preserve the throwaway recovery identity only across the two private
    # guests. It is never sent to serial output, a file path or an argument.
    with os.fdopen(os.memfd_create('test-transfer'), 'r+b') as transfer_disk:
        transfer_disk.truncate(1024**2)
        for phase in (['save', 'upgrade', 'restore'] if upgrade else ['save', 'restore']):
            ticket = str(uuid.uuid4())
            transfer_disk.seek(0)
            transfer_disk.write(ticket.encode() + b'\0')
            transfer_disk.flush()
            initrd = stage / 'initrd'
            shutil.copyfile(stage / 'original', initrd)
            with initrd.open('ab') as stream:
                stream.write(layer(stage, ticket, phase))
            saving = phase == 'save'
            system = {'save': application, 'upgrade': upgraded, 'restore': destination}[phase]
            fd = transfer_disk.fileno()
            argv = ['qemu-system-x86_64', '-accel', accel, '-m', '2048', '-smp', '2', '-machine', 'q35',
                    '-monitor', 'none', '-display', 'none', '-nic', 'none', '-no-reboot', '-serial', 'stdio',
                    '-kernel', stage / 'kernel', '-initrd', initrd, '-uuid', ticket,
                    '-drive', f'if=ide,media=cdrom,format=raw,readonly=on,file={iso}',
                    *drive('system', system, phase, ticket, readonly=saving),
                    *drive('backup', medium, 'savefile', ticket, readonly=not saving),
                    *drive('transfer', f'/proc/self/fd/{fd}', 'memory', ticket, raw=True),
                    '-append', f'console=ttyS0,115200 quiet l400.rescue=1 rdinit=/probe/init panic=2 l400.test={ticket}']
            if accel == 'kvm':
                argv += ['-cpu', 'host']
            if reference:
                reference_run.configure(argv, stage)
            log = logs / f'{phase}.log'
            with log.open('xb') as stream:
                subprocess.run(argv, stdin=subprocess.DEVNULL, stdout=stream, stderr=subprocess.STDOUT,
                               pass_fds=(fd,), timeout=3600, check=True)
            text = log.read_text(errors='replace')
            if 'L400-IMAGE-FAIL' in text or text.count('L400-IMAGE-OK ') != 1:
                raise RuntimeError(f'Incomplete {phase} exercise. See {log}')
            info = json.loads(text.split('L400-IMAGE-OK ')[1].splitlines()[0])
            if info['phase'] != phase or info['uuid'] != ticket:
                raise ValueError('Unexpected recovery guest identity')
            results[phase] = info
            if reference and saving:
                # Only this private copy has the ORDAPP and 10 GiB PF. The
                # original, unchanged install fixture is never a recovery input.
                application.unlink()
                reference_run.mark(logs, 'loss', application)
    for key in ['metadata', 'pin']:
        if any(results['save'][key] != results[p][key] for p in ('restore', 'upgrade') if p in results):
            raise ValueError('System identity mismatch')
    return destination, results


def exercise(iso, work, firmware, template, accel, password, report, observed, maintenance=False, *,
             reference=False, upgrade=None, source_brand=BRAND):
    from test_application_recovery import observe
    logs = work / 'recovery'
    logs.mkdir(mode=0o700)
    original = work / 'guest.qcow2'
    before = digest(original)
    with tempfile.TemporaryDirectory(dir=logs) as name:
        stage = Path(name)
        pool = report.get('catalog_pool_guid')
        target, results = transfer(iso, original, stage, accel, logs, pool, reference=reference,
                                   upgrade=upgrade is not None)
        if digest(original) != before:
            raise ValueError('Recovery changed the original disk')
        metadata = results['restore']['metadata']
        if metadata['pool_guid'] != report.get('catalog_pool_guid'):
            raise ValueError('Recovery did not preserve the catalog identity')
        observed('Encrypted SAVSYS, bad key and altered receipt rejected, RSTSYS verified on a blank disk')
        variables = stage / 'fresh-vars.fd'
        shutil.copyfile(template, variables)
        argv = disk_only_arguments(iso, firmware, variables, target)
        argv[argv.index('-accel') + 1] = accel
        if accel == 'kvm':
            argv += ['-cpu', 'host']
        if reference:
            reference_run.configure(argv, stage)
        results['machine'] = str(uuid.uuid4())
        argv += ['-uuid', results['machine']]
        with Guest(argv, logs / 'recovered-boot.log', password) as restored:
            installed_session(restored, report['dtaara_marker'], report['sql_marker'], False, observed,
                              expected_mode='FULL' if report.get('catalog_pool_guid') else 'DEGRADED',
                              brand=source_brand)
            if metadata['pool_guid'] and catalog_guid(restored.serial) != metadata['pool_guid']:
                raise ValueError('Recovered session opened an unrelated ZFS pool')
        observed('Another VM with fresh UEFI variables booted the restored disk alone and read both records')
        results['compare'] = observe(stage, target, pool, accel, logs, 'compare', reference=reference)
        if results['prepare']['digest'] != results['compare']['digest']:
            raise ValueError('Changed order, balance, journal, spool, data area or authority after recovery')
        if not reference:
            observed('Recovered ORDAPP, exact stock and totals, journal, spool, accounts and selective restore match')
        if reference:
            reference_run.mark(logs, 'verified', stage / 'orders.qcow2')
            events = [json.loads(line) for line in (logs / 'timing.log').read_bytes().splitlines()]
            metrics = results['reference'] = reference_run.assessment(results, events)
            observed(f"Verified 10 GiB and journal after media loss, RPO {metrics['rpo_us']/1e6:.3f} s, "
                     f"RTO {metrics['rto_ns']/1e9:.3f} s")
        results['recovered_sha256'] = digest(target)
        if upgrade:
            from test_upgrade_ipl import exercise as migrate
            migrate(iso, stage, logs, firmware, template, accel, password, report, observed, results, *upgrade)
        if maintenance:
            from test_maintenance_ipl import exercise as patch_test
            report['maintenance'] = patch_test(iso, work, firmware, template, accel, password, report,
                                               observed, recovered=target)
            if report['maintenance']['recheck']['digest'] != results['prepare']['digest']:
                raise ValueError('Maintenance changed the recovered application')
            observed('Signed patch, interrupted apply and rollback preserved the recovered application')
    results.update(original_sha256=before, logs={path.name: digest(path) for path in logs.glob('*.log')},
                   operator_sha256=hashlib.sha256(PROBE.read_bytes()).hexdigest())
    return results
