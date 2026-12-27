"""Offline maintenance operator for an isolated, serial-bound QEMU test disk."""
from contextlib import contextmanager
import json
import os
from pathlib import Path
import signal
import subprocess
import sys
import tempfile

sys.path.insert(0, '/opt/l400/scripts/runtime')
import l400_ptf_signature as signature
from l400_ptf_payload import HOOKS, LOADER, VALIDATOR, sha, version
import l400_recovery as recovery
import l400_service_ptf as service
from l400_system_image import require

DISK = Path('/dev/vda')
MEDIUM = Path('/dev/vdb')
ID = 'PTFVERIFY'


def check_fixture(ticket, phase):
    recovery.rescue_only()
    require(Path('/sys/class/dmi/id/product_uuid').read_text().strip() == ticket
            and set(os.listdir('/sys/class/net')) == {'lo'}
            and f'l400.test={ticket}' in Path('/proc/cmdline').read_text().split()
            and phase in ('interrupt', 'schedule', 'remove', 'verify'), 'Wrong maintenance environment')
    for device, serial, size in [(DISK, 'patch', 16 * 1024**3), (MEDIUM, 'package', 128 * 1024**2)]:
        require(recovery.geometry(device) == (size, 512)
                and (Path('/sys/class/block') / device.name / 'serial').read_text().strip() == serial + ticket[:10],
                'Wrong maintenance test disk')
        recovery.inspect_device(device, whole=True)


@contextmanager
def rejection(message):
    try:
        yield
    except ValueError as error:
        require(message in str(error), 'Unexpected maintenance rejection')
    else:
        raise AssertionError('Invalid PTF accepted')


def signed(session, root, private, public, wrong=False):
    # Use real binaries from this media with their symbol tables removed.
    # The supervisor, validator and kernel are never supplied by the patch.
    payloads = ['/opt/l400/bin/os400-tui', '/opt/l400/bin/l400-session']
    if session.profile == 'full':
        payloads.extend([LOADER, HOOKS])
    files = []
    for path in payloads:
        item = root / Path(path).name
        if path == HOOKS:
            item.write_bytes(session.binary(path))
        else:
            subprocess.run(['strip', '--strip-all', '-o', item, session.root / path[1:]], check=True, timeout=30)
            require(sha(item.read_bytes()) != session.files()[path], 'Expected changed software')
        files.append(f'{item}:{path}:{session.allowed[path]:o}')
    major, minor, patch = version(session.current)
    if wrong:
        major += 1
    start = f'{major}.{minor}.{patch}'
    end = f'{major}.{minor}.{patch+1}'
    archive = root / ('wrong' if wrong else 'correct')
    subprocess.run([VALIDATOR, '--id', ID, '--name', 'Disposable installation qualification',
                    '--origin-version', start, '--target-version', end, '--files', *files,
                    '--output', archive], check=True, timeout=120, stdout=subprocess.DEVNULL)
    msg = root / 'message'
    msg.write_bytes(signature.DOMAIN + archive.read_bytes())
    detached = subprocess.check_output([signature.OPENSSL, 'pkeyutl', '-rawin', '-sign',
                                        '-inkey', private, '-in', msg], timeout=60)
    return {'package.tar.gz': archive.read_bytes(), 'signature': detached, 'public.pem': public.read_bytes()}


def interrupt(session):
    require(not recovery.run('lsblk', '-dno', 'FSTYPE', MEDIUM), 'Expected blank test volume')
    recovery.run('mkfs.ext4', '-q', '-L', 'L400PTF', MEDIUM)
    with tempfile.TemporaryDirectory(dir='/run') as name:
        root = Path(name)
        private, public = root / 'private', root / 'public'
        recovery.run(signature.OPENSSL, 'genpkey', '-algorithm', 'ED25519', '-out', private)
        recovery.run(signature.OPENSSL, 'pkey', '-in', private, '-pubout', '-out', public)
        signer = signature.load_key(public, False)[1]
        invalid = signed(session, root, private, public, True)
        valid = signed(session, root, private, public)
    with recovery.mounted(MEDIUM, writable=True) as volume:
        for name, data in valid.items():
            (volume / name).write_bytes(data)
    package = service.read_package(DISK, MEDIUM)
    with rejection('unknown or revoked'):
        session.load(package)
    session.signer(signer, False)
    before = session.statefile.read_bytes()
    with rejection('Ed25519 verification failed'):
        session.load(dict(package, signature=bytes(64)))
    with rejection('source level'):
        session.load(invalid)
    require(before == session.statefile.read_bytes(), 'Rejected package affected inventory')
    session.verify()
    print('PASS untrusted signer, bad signature and incompatible prerequisite rejected', flush=True)
    session.load(package)
    original = session.replace

    def power_failure(*args):
        original(*args)
        print('L400-PTF-POWER-LOSS', flush=True)
        # Host kills only this private QEMU process with the volume still mounted.
        while True:
            signal.pause()

    session.replace = power_failure
    session.change('APYPTF', ID)
    raise AssertionError('Missing interruption')


def execute():
    ticket = Path('/run/probe/uuid').read_text().strip()
    phase = Path('/run/probe/phase').read_text().strip()
    check_fixture(ticket, phase)
    with service.offline(DISK, phase != 'verify') as session:
        report = session.report()
        base = session.state['base']
        require(report['transition'] is None, 'Unreconciled change after boot')
        if phase == 'interrupt':
            interrupt(session)
        elif phase == 'schedule':
            require(session.current == base and not report['active'] and report['loaded']['id'] == ID
                    and report['audit'][-1]['event'] == 'RECOVER-APYPTF', 'Missing automatic rollback')
            session.change('APYPTF', ID, deferred=True)
            session.verify()
            print('PASS restored original inventory automatically and scheduled signed patch for IPL')
        elif phase == 'remove':
            require(report['active'] == [ID] and session.current != base
                    and report['audit'][-1]['event'] == 'COMMIT-APYPTF', 'Missing committed upgrade')
            session.change('RMVPTF', ID)
            print('PASS patched version booted and removal awaits IPL')
        else:
            require(not report['active'] and not report['scheduled'] and session.current == base
                    and report['audit'][-1]['event'] == 'COMMIT-RMVPTF', 'Missing committed removal')
            print('PASS original software confirmed after removal and IPL')
    print('L400-PTF-OK ' + json.dumps(dict(phase=phase, uuid=ticket, base=base, version=report['version'],
                                           last_event=report['audit'][-1]['event'], active=report['active'])))


if __name__ == '__main__':
    os.umask(0o077)
    execute()
