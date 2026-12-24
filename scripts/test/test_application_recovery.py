"""Run the same installed ORDAPP observations before and after cold recovery."""
import json
from pathlib import Path
import shutil
import subprocess
import tempfile
import uuid

from test_installed_kernel import layer
from test_system_recovery import drive


def observe(stage, disk, pool, accel, logs, phase, *, reference=False):
    ticket = str(uuid.uuid4())
    initrd = stage / 'application-initrd'
    shutil.copyfile(stage / 'original', initrd)
    with tempfile.TemporaryDirectory(dir=stage) as directory, initrd.open('ab') as stream:
        stream.write(layer(Path(directory), ticket, pool or '-', scenario=phase))
    argv = ['qemu-system-x86_64', '-machine', 'q35', '-accel', accel, '-m', '3072', '-smp', '2',
            '-uuid', ticket, '-nic', 'none', '-monitor', 'none', '-display', 'none', '-serial', 'stdio',
            '-no-reboot', *drive('orders', disk, 'orders', ticket),
            '-kernel', stage / 'kernel', '-initrd', initrd,
            '-append', 'console=ttyS0,115200 quiet l400.installed=1 root=/dev/vda2 rw '
                       'rdinit=/probe/init lsm=landlock,lockdown,yama,integrity,apparmor,bpf panic=2']
    if accel == 'kvm':
        argv += ['-cpu', 'host']
    if reference:
        from recovery_reference import configure
        configure(argv, stage)
    log = logs / f'application-{phase}.log'
    with log.open('xb') as output:
        # Bulk preparation precedes the last committed marker and the loss.
        # Allow a slow host to finish it without changing either recovery limit.
        timeout = (14400 if phase == 'prepare' else 3600) if reference else 1200
        subprocess.run(argv, timeout=timeout, stdin=subprocess.DEVNULL,
                       stdout=output, stderr=subprocess.STDOUT, check=True)
    text = log.read_text(errors='replace')
    if text.count('L400-APP-OK ') != 1 or 'L400-TEST-FAILED' in text:
        raise RuntimeError(f'Unverified application recovery. See {log}')
    info = json.loads(text.split('L400-APP-OK ')[1].splitlines()[0])
    if info['phase'] != phase or info['uuid'] != ticket or ('dataset' in info) != reference:
        raise ValueError('Unexpected application guest')
    return info
