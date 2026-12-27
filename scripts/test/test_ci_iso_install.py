#!/usr/bin/env python3
"""Offline x86_64 UEFI install, two disk boots and persistent DTAARA and PostgreSQL records."""

import argparse
import codecs
from contextlib import ExitStack
import hashlib
import json
import os
from pathlib import Path
import re
import secrets
import select
import shutil
import subprocess
import time
import uuid

from test_ci_iso_boot import (BRAND, LEGACY_BRAND, LEGACY_MEDIA, ScreenBuffer, form_visible, guest_arguments,
                              release_brand, stage_visible, visible_text)

BOOT_LABEL = f'({re.escape(BRAND)}|{re.escape(LEGACY_BRAND)})'
INSTALL_ENTRY = re.compile(BOOT_LABEL + ' Install')
# These published installers predate the English prompts. Only match their
# stable device and protocol markers when replaying or upgrading pinned media.
EARLY_INSTALLERS = LEGACY_MEDIA | {'bbe8b00d513f71c56260171db70f437068a82a4a'}


def installation_visible(text, brand, source_commit):
    if f'{brand} Installation Manager' not in text:
        return False
    if source_commit in EARLY_INSTALLERS:
        return (brand == release_brand(source_commit)
                and re.search(rf'(?m)^=== {re.escape(brand)} \w+ ===\r?\n'
                              r'\w+ +: /dev/vda\r?\nEFI +: /dev/vda1\r?\nRoot +: /dev/vda2\r?$', text)
                and '[R]eboot, [P]oweroff, [S]hell:' in text)
    return f'=== {brand} installed ===' in text


def confirm_destination(text, early):
    if early:
        return re.search(r'(?m)^\w+ \w+: /dev/vda\r?\n\w+ INSTALL [^:\r\n]+: ', text)
    return re.search(r'(?m)^Selected target: /dev/vda\r?\nType INSTALL to proceed with formatting: ', text)


def remote_disabled(text, early):
    if not early:
        return 'Remote access disabled.' in text
    # Exact UTF-8 line after skipping operator enrollment in the archived
    # RC18, alpha.1 and alpha.2 serial traces, without the line terminator.
    banner = re.search(r'tty6\. SSH [^\r\n]+\r?\n[^\r\n]+\r?\n([^\r\n]+)', text)
    return banner and hashlib.sha256(banner[1].encode()).hexdigest() == (
        '617053603ecfa483ff43f09f95be3b3dccffa829fb03a661bf88b3793f980a8f')


def verify_digest(iso, expected):
    if not iso.is_file() or not iso.stat().st_size:
        raise ValueError('Expected a nonempty ISO file')
    with iso.open('rb') as stream:
        actual = hashlib.file_digest(stream, 'sha256').hexdigest()
    if actual != expected:
        raise ValueError(f'ISO SHA-256 mismatch: expected {expected}, observed {actual}')


def install_selection(serial, *, upgrading=False):
    """Bind the installed and rollback guest labels to the source medium."""
    match = INSTALL_ENTRY.search(serial)
    if match is None:
        raise ValueError("Unrecognized distribution boot menu before Install")
    before, label = serial[:match.start()], match[1]
    entries = re.findall(BOOT_LABEL + r" (Live(?: PostgreSQL demo)?|Rescue)", before)
    menu = [entry for brand, entry in entries if brand == label]
    if len(menu) != len(entries):
        raise ValueError("Mixed distribution boot menu")
    if label != BRAND and not upgrading:
        raise ValueError("Previous distribution only allowed as the upgrade source")
    if menu not in (["Live"], ["Live", "Live PostgreSQL demo"]):
        raise ValueError("Unrecognized distribution boot menu before Install")
    return label, b"\x1b[B" * len(menu) + b"\r"


def catalog_guid(serial, *, require_export=False):
    guids = re.findall(r"Linux/400 ZFS ([1-9][0-9]{0,19}) xattr=sa /l400 \| BPF LSM 25 \| BTF \| cgroup2 cpu memory pids", serial)
    if len(guids) != 1 or int(guids[0]) >= 2**64 or "Linux/400 IPL failed" in serial:
        raise ValueError("Expected one verified ZFS, BPF LSM and cgroup v2 startup")
    exports = re.findall(r"Linux/400 ZFS ([1-9][0-9]{0,19}) exported /l400(?=\r?\n)", serial)
    if require_export or exports:
        if (exports != guids or serial.count(" exported /l400") != 1
                or serial.index(" exported /l400") <= serial.index(" xattr=sa /l400")):
            raise ValueError("Missing, mismatched or repeated ZFS export")
    return guids[0]


def verify_terminals(work, report):
    from installed_services_probe import verify as verify_services
    verify_services(work, report)
    label = r'(?m)^\w+ \w+ \w+' if report['source_commit'] in EARLY_INSTALLERS else 'Host key'
    public, = re.findall(label + r': (ssh-ed25519 [a-zA-Z0-9/+]{68}) Linux400',
                         (work / 'install.log').read_text())
    sessions = report['terminal_sessions']
    if set(sessions) != {'create', 'retrieve'}:
        raise ValueError('Expected SSH evidence from both boots')
    seen = set()
    for stage, expected_marker in [('create', report['dtaara_marker']), ('retrieve', None)]:
        log = work / f'ssh-{stage}.log'
        text = log.read_text().replace('\r', '')
        if (report['serial_sha256'][log.name] != hashlib.sha256(log.read_bytes()).hexdigest()
                or text.count('L400-SSH-OK ') != 1 or 'L400-SSH-FAIL' in text):
            raise ValueError('Missing or changed SSH client trace')
        summary = json.loads(text.split('L400-SSH-OK ')[1].splitlines()[0])
        jobs = summary['jobs']
        if ('latency_ns' in summary) != ('latency_ns' in sessions[stage]):
            raise ValueError('SSH measurements do not match the original terminal trace')
        if 'latency_ns' in summary:
            ssh = summary['latency_ns']
            if (set(ssh) != {'operone', 'opertwo'}
                    or any(set(metrics) != {'echo', 'navigation'} for metrics in ssh.values())
                    or any(len(values) != 20 or any(type(ns) is not int or ns <= 0 for ns in values)
                           for metrics in ssh.values() for values in metrics.values())):
                raise ValueError('Invalid SSH terminal latency samples')
        mode = 'FULL' if report.get('catalog_pool_guid') else 'DEGRADED'
        if (summary['dimensions'] != ['80x24', '132x27']
                or summary.get('modes') != {'operone': mode, 'opertwo': mode}
                or summary['denied'] != ['different-key', 'admin', 'no-pty', 'exec']
                or summary['permitted_marker'] != expected_marker
                or set(jobs) != {'operone', 'opertwo'}
                or sessions[stage]['server_key_hash'] != hashlib.sha256(public.encode()).hexdigest()
                or any(sessions[stage][key] != value for key, value in summary.items())):
            raise ValueError('Missing enrollment, terminal or authority checks')
        for name, size in zip(('operone', 'opertwo'), summary['dimensions']):
            job = jobs[name]
            if (not re.fullmatch('[0-9a-fA-F]{8}', job) or job in seen
                    or any(text.splitlines().count(line) != 1 for line in [
                        f'PASS {name} {size} {job}', f'PASS QTEMP isolation and object authority {name}',
                        f'PASS services visible and operator controls denied {name}',
                        f'PASS help, return, SESSION, signoff {name}'])):
                raise ValueError('Missing or reused operator job')
            seen.add(job)


def application_evidence(root, receipt, phase):
    name = f'application-{phase}.log'
    raw = (root / name).read_bytes()
    text = raw.decode(errors='replace')
    item = receipt[phase]
    checks = [line[5:] for line in text.splitlines() if line.startswith('PASS ')]
    if (hashlib.sha256(raw).hexdigest() != receipt['logs'][name] or 'L400-TEST-FAILED' in text
            or text.count('L400-APP-OK ') != 1 or json.loads(text.split('L400-APP-OK ')[1].splitlines()[0]) != item
            or item['phase'] != phase or not re.fullmatch('[a-f0-9]{64}', item['digest'])
            or checks != item['checks'] or len(checks) < 2):
        raise ValueError('Missing or changed ORDAPP recovery evidence')
    return item['digest']


def verify_recovery(work, report, require_reference=False):
    root = work / 'recovery'
    receipt = report['recovery']
    if (application_evidence(root, receipt, 'prepare') != application_evidence(root, receipt, 'compare')
            or not re.fullmatch('[a-f0-9]{64}', receipt['recovered_sha256'])):
        raise ValueError('Changed recovered application')
    operator = Path(__file__).with_name('system_image_probe.py')
    # Previously recorded 16 GiB tests used the original fixed-geometry probe.
    reference = require_reference or 'reference' in receipt or 'dataset' in receipt['prepare']
    operators = {hashlib.sha256(operator.read_bytes()).hexdigest()}
    if not reference and receipt['save']['metadata']['disk_bytes'] == 16 * 1024**3:
        operators.add('774c64827b4586d0d0d319e26b6d0be4a75b22959acb4fdd7e8621cc06420145')
    if receipt['operator_sha256'] not in operators:
        raise ValueError('Recovery operator changed since the test')
    with (work / 'guest.qcow2').open('rb') as source:
        if hashlib.file_digest(source, 'sha256').hexdigest() != receipt['original_sha256']:
            raise ValueError('Source disk changed since recovery')
    if len({uuid.UUID(value) for value in (receipt['save']['uuid'], receipt['restore']['uuid'],
                                          receipt['machine'])}) != 3:
        raise ValueError('Use separate rescue and restored machines')
    labels = {'save': ['PASS encrypted SAVSYS after a clean database checkpoint'],
              'restore': ['PASS mismatched pin and incorrect identity rejected before any target write',
                          'PASS RSTSYS on a blank disk with both partition tables verified']}
    for name in ['save.log', 'restore.log', 'recovered-boot.log']:
        data = (root / name).read_bytes()
        text = data.decode(errors='replace')
        if not data or hashlib.sha256(data).hexdigest() != receipt['logs'][name] or 'L400-IMAGE-FAIL' in text:
            raise ValueError('Missing or changed rescue evidence')
        if name == 'recovered-boot.log':
            if (not persistence_visible(text, report)
                    or (report.get('catalog_pool_guid') and catalog_guid(
                        text, require_export=require_reference or 'console' in report) != report['catalog_pool_guid'])):
                raise ValueError('Missing recovered object, SQL row or catalog')
            continue
        phase = name.split('.')[0]
        text = text.replace('\r', '')
        if (text.count('L400-IMAGE-OK ') != 1 or receipt[phase]['phase'] != phase
                or any(item not in text.splitlines() for item in labels[phase])
                or json.loads(text.split('L400-IMAGE-OK ')[1].splitlines()[0]) != receipt[phase]):
            raise ValueError('Missing rescue operation')
    if (receipt['save']['metadata'] != receipt['restore']['metadata']
            or receipt['save']['pin'] != receipt['restore']['pin']
            or not re.fullmatch('[0-9a-f]{64}', receipt['save']['pin'])
            or receipt['save']['metadata']['pool_guid'] != report.get('catalog_pool_guid')):
        raise ValueError('Restored system does not match the source')
    if reference or receipt['save']['metadata']['disk_bytes'] != 16 * 1024**3:
        from recovery_reference import verify
        verify(root, receipt)


def ptf_screen_visible(serial, active, level=None):
    text = visible_text(serial)
    return ('Installed PTFs' in text and 'Confirmed level' in text
            and (level is None or f'Confirmed level  {level}' in text)
            and ('PTFVERIFY' in text) == active
            and f'Active PTFs      {int(active)}' in text
            and 'F10=Staging' in text and 'IPL receipt unavailable' not in text)


def verify_maintenance(work, report):
    receipt = report['maintenance']
    root = work / 'maintenance'
    helper = Path(__file__).with_name('installed_ptf_probe.py')
    if hashlib.sha256(helper.read_bytes()).hexdigest() != receipt['operator_sha256']:
        raise ValueError('Changed maintenance operator')
    if 'recovery' in report:
        if (report['recovery']['recovered_sha256'] != receipt['original_sha256']
                or application_evidence(root, receipt, 'recheck') != report['recovery']['compare']['digest']):
            raise ValueError('Maintenance did not preserve the recovered installation')
    else:
        with (work / 'guest.qcow2').open('rb') as stream:
            if hashlib.file_digest(stream, 'sha256').hexdigest() != receipt['original_sha256']:
                raise ValueError('Original disk changed after maintenance')

    def read(name):
        data = (root / name).read_bytes()
        if not data or hashlib.sha256(data).hexdigest() != receipt['logs'][name]:
            raise ValueError(f'Missing or changed maintenance evidence in {name}')
        return data.decode(errors='replace')

    guests = set()
    base = receipt['schedule']['base']
    events = {'schedule': 'RECOVER-APYPTF', 'remove': 'COMMIT-APYPTF', 'verify': 'COMMIT-RMVPTF'}
    for phase in ['interrupt', *events]:
        evidence = receipt[phase]
        guests.add(uuid.UUID(evidence['uuid']))
        text = read(phase + '.log')
        if evidence['phase'] != phase or 'L400-IMAGE-FAIL' in text:
            raise ValueError('Wrong maintenance phase')
        if phase == 'interrupt':
            if ('PASS untrusted signer, bad signature and incompatible prerequisite rejected' not in text
                    or 'L400-PTF-POWER-LOSS' not in text.splitlines()):
                raise ValueError('Missing interruption evidence')
        elif (text.count('L400-PTF-OK ') != 1 or json.loads(text.split('L400-PTF-OK ')[1].splitlines()[0]) != evidence
              or evidence['last_event'] != events[phase] or evidence['base'] != base
              or evidence['active'] != (['PTFVERIFY'] if phase == 'remove' else [])
              or (evidence['version'] != base) != (phase == 'remove')):
            raise ValueError('Incomplete upgrade or rollback')
        if phase != 'verify':
            serial = read(phase + '-boot.log')
            if (not persistence_visible(serial, report)
                    or (report.get('catalog_pool_guid') and catalog_guid(
                        serial, require_export='console' in report) != report['catalog_pool_guid'])):
                raise ValueError('Missing original system data after maintenance')
            first, staging, second = receipt['screens'][phase]
            active = phase == 'schedule'
            level = receipt['remove']['version'] if active else base
            if (not 0 < first < staging < second < len(serial)
                    or not ptf_screen_visible(serial[:first], active, level)
                    or 'PTF Staging' not in visible_text(serial[:staging])
                    or not ptf_screen_visible(serial[:second], active, level)):
                raise ValueError('WRKPTF does not match the confirmed system level')
    if len(guests) != 4:
        raise ValueError('Maintenance requires separate rescue boots')


def verify_upgrade_displays(work, target_commit=None, source_commit=None):
    """Check the source, restored and upgraded boots against the pinned serial evidence."""
    installer = (work / 'install.log').read_bytes().decode(errors='replace')
    source, _ = install_selection(installer, upgrading=True)
    target = release_brand(target_commit)
    if not installation_visible(installer, source, source_commit):
        raise ValueError('Upgrade source has inconsistent installation screens')
    for name, brand in (('installed-boot.log', source), ('installed-reopen.log', source),
                        ('recovery/recovered-boot.log', source),
                        ('recovery/upgrade-boot.log', target), ('recovery/upgrade-reopen.log', target)):
        state = ScreenBuffer()
        serial = (work / name).read_bytes().decode(errors='replace')
        start = 0
        frames = re.finditer(r'\x1b\[\?25h', serial)
        for stage in ('sign-on', 'menu'):
            for frame in frames:
                text = visible_text(serial[start:frame.end()], state)
                start = frame.end()
                if form_visible(text, stage, brand=brand):
                    break
            else:
                raise ValueError(f'Missing {brand} {stage} in {name}')


def verify_receipt(work, iso, digest, commit, require_kernel=False, require_terminals=False,
                   require_recovery=False, require_maintenance=False, require_console=False,
                   require_reference=False, upgrade=None):
    report = json.loads((work / 'summary.json').read_text())
    if (report.get('status') != 'passed'
            or report.get('iso_path') != str(iso)
            or report.get('iso_sha256') != digest
            or report.get('source_commit') != commit
            or report.get('completed_stages') != ['install', 'create', 'retrieve']
            or not re.fullmatch(r'[0-9A-F]{12}', report.get('dtaara_marker', ''))
            or not re.fullmatch(r'[0-9A-F]{12}', report.get('sql_marker', ''))
            or report['sql_marker'] == report['dtaara_marker']):
        raise ValueError('Missing or mismatched installed persistence evidence')
    for name in ('install.log', 'installed-boot.log', 'installed-reopen.log'):
        path = work / name
        data = path.read_bytes() if path.is_file() else b''
        if not data or report.get('serial_sha256', {}).get(name) != hashlib.sha256(data).hexdigest():
            raise ValueError(f'Missing guest serial evidence: {name}')
        if name == 'install.log':
            continue
        serial = data.decode(errors='replace')
        if not persistence_visible(serial, report, create=name == 'installed-boot.log'):
            raise ValueError(f'Missing installed command results: {name}')
        if require_kernel or report.get('catalog_pool_guid'):
            closed = require_console or require_reference or 'console' in report
            if catalog_guid(serial, require_export=closed) != report.get('catalog_pool_guid'):
                raise ValueError("Installed ZFS pool identity changed")
    if require_terminals or 'terminal_sessions' in report:
        verify_terminals(work, report)
    if require_console or 'console' in report:
        from installed_console_probe import verify
        verify(work, report)
    if require_recovery or require_reference or 'recovery' in report:
        verify_recovery(work, report, require_reference)
    if upgrade is not None or {'transition', 'upgrade'} & report.get('recovery', {}).keys():
        if upgrade is None:
            raise ValueError('Pin the upgrade ISO and source commit to verify this transfer')
        from test_upgrade_ipl import verify
        verify(work, report, *upgrade)
        verify_upgrade_displays(work, upgrade[0], commit)
    if require_maintenance or 'maintenance' in report:
        verify_maintenance(work, report)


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
    def __init__(self, args, log, password, pass_fds=()):
        self.args = args
        self.log = log
        self.password = password
        self.secrets = [password]
        self.pass_fds = pass_fds
        self.decoder = codecs.getincrementaldecoder('utf-8')(errors='replace')
        self.serial = ''

    def __enter__(self):
        self.stream = self.log.open('xb')
        try:
            self.process = subprocess.Popen(
                self.args, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                stderr=subprocess.STDOUT, bufsize=0, pass_fds=self.pass_fds)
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
            # Redact across split serial reads, including failure paths.
            with self.stream:
                protected = self.serial
                for secret in self.secrets:
                    protected = protected.replace(secret, '[redacted]')
                self.stream.write(protected.encode())

    def _receive(self, size):
        data = os.read(self.process.stdout.fileno(), size)
        self.serial += self.decoder.decode(data, final=not data)
        if any(secret in self.serial for secret in self.secrets):
            raise RuntimeError('Guest echoed the disposable account password')
        if len(self.serial) > 2 * 1024 * 1024:
            raise RuntimeError('Guest serial exceeded 2MiB')
        return data

    def read(self):
        data = self._receive(65536)
        marker = 'Linux/400 IPL failed'
        if marker in self.serial:
            # The UART can split a fatal status even in the middle of its
            # exception type. Preserve the rest of this line under the same
            # byte and secret checks, then unconditionally reject the guest.
            start = self.serial.index(marker)
            deadline = time.monotonic() + 2
            while data and len(self.serial) - start < 512 and '\n' not in self.serial[start:]:
                remaining = deadline - time.monotonic()
                if remaining <= 0 or not select.select([self.process.stdout], [], [], remaining)[0]:
                    break
                data = self._receive(512 - (len(self.serial) - start))
            raise RuntimeError('Guest failed; see preserved serial log')
        if any(failure in self.serial for failure in (
                'Kernel panic - not syncing:', 'Installation failed. Press Enter',
                'Enter your credentials for ')):
            raise RuntimeError('Guest failed; see preserved serial log')
        return data

    def see(self, label, predicate, seconds=360):
        deadline = time.monotonic() + seconds
        while True:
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


def command_succeeded(serial, command, message, row=None, *, state=None):
    # Match the rendered result, never the typed command or a stale serial frame.
    screen = visible_text(serial, state)
    lines = [line.strip() for line in screen.splitlines() if line.strip()]
    expected = ['CMD: ' + command, 'CPF0000 ' + message]
    if row is not None:
        expected.extend(['val', row])
    return 'Command Entry' in screen and any(
        lines[i:i + len(expected)] == expected for i in range(len(lines)))


def runtime_command(guest, command, expected, row=None, *, brand=BRAND):
    guest.send((command + '\r').encode('ascii'))
    guest.see(command.split()[0] + ' acknowledged by runtime',
              lambda serial: command_succeeded(serial, command, expected, row), 60)
    guest.send(b'\x1b[24~')  # F12
    guest.see('return to main menu', lambda text: stage_visible(text, 'menu', brand=brand), 30)


def persistence_steps(marker, sql_marker, create):
    """Use the same commands, success messages and SQL rows live and on replay."""
    yield ('SESSION', 'Session context'), 'Authenticated runtime session on disk-only boot'
    if create:
        yield (f'CRTDTAARA DTAARA(QGPL/RCBOOT) TYPE(*CHAR) LEN(12) VALUE({marker})',
               'Data area created'), 'Created QGPL/RCBOOT via installed runtime'
        yield ('CRTPF FILE(QGPL/RCSQL)', 'Physical file created'), None
        yield (f'WRTPFM FILE(QGPL/RCSQL) KEY(BOOT) DATA({sql_marker})',
               'Record written: RRN(1)'), 'Wrote a distinct marker through the record interface'
    else:
        # The new guest has never seen the marker in its serial input.
        yield ('RTVDTAARA DTAARA(QGPL/RCBOOT)', marker), 'Retrieved original QGPL/RCBOOT value after disk-only restart'
    stage = 'first boot' if create else 'disk-only restart'
    yield ("RUNSQL SQL('SELECT trim(data) AS val FROM qgpl.rcsql')",
           'Query completed', sql_marker), 'SQL returned the record marker on ' + stage


def persistence_visible(serial, report, create=False):
    """Replay each completed redraw in order, preserving cells the TUI reused."""
    state = ScreenBuffer()
    start = 0
    # The terminal makes the cursor visible at the end of each frame.
    frames = re.finditer(r'\x1b\[\?25h', serial)
    for request, _ in persistence_steps(report['dtaara_marker'], report['sql_marker'], create):
        for frame in frames:
            seen = command_succeeded(serial[start:frame.end()], *request, state=state)
            start = frame.end()
            if seen:
                break
        else:
            return False
    return True


def installed_session(guest, marker, sql_marker, create, observed, exercise=None, expected_mode=None, *, brand=BRAND):
    guest.see('installed sign-on', lambda text: stage_visible(text, 'sign-on', brand=brand))
    guest.send(f'QSECOFR\t{guest.password}\r'.encode('ascii'))
    guest.see('installed main menu', lambda text: stage_visible(text, 'menu', brand=brand), 60)
    if expected_mode:
        guest.see('installed platform mode', lambda text: any(
            line.endswith(' ' + expected_mode) and 'QSECOFR/QGPL ' in line
            for line in visible_text(text).splitlines()), 15)
        observed('Installed menu shows ' + expected_mode + ' for the authenticated job')
    for request, check in persistence_steps(marker, sql_marker, create):
        runtime_command(guest, *request, brand=brand)
        if check:
            observed(check)
    if exercise:
        exercise()
    guest.send(b'PWRDWNSYS\r')
    guest.see('poweroff confirmation', lambda text: f'Confirm power down of {brand}?' in visible_text(text), 30)
    guest.send(b'\r')
    guest.poweroff()
    observed('Installed guest powered off via TUI')


def platform_inputs(firmware, template):
    def sha256(path):
        with Path(path).open('rb') as stream:
            return hashlib.file_digest(stream, 'sha256').hexdigest()
    return {'firmware_sha256': {p.name: sha256(p) for p in (firmware, template)},
            'emulator_sha256': sha256(shutil.which('qemu-system-x86_64'))}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--accel', choices=('tcg', 'kvm'), default='tcg')
    parser.add_argument('--terminal-pair', action='store_true',
                        help='Two simultaneous SSH sessions from another isolated QEMU guest')
    parser.add_argument('--order-console', action='store_true',
                        help='Install and operate ORDAPP via the product console on a private snapshot')
    parser.add_argument('--system-recovery', action='store_true',
                        help='Verify encrypted offline transfer and an independent restored disk boot')
    parser.add_argument('--recovery-reference', action='store_true',
                        help='Run the N06 KVM reference on a private 48 GiB disk with 10 GiB of PF data')
    parser.add_argument('--maintenance', action='store_true',
                        help='Require a signed PTF, power interruption, deferred IPL and verified rollback')
    parser.add_argument('--iso', type=Path, required=True)
    parser.add_argument('--upgrade-iso', type=Path, help='Use the new rescue medium after installing --iso')
    parser.add_argument('--upgrade-sha256')
    parser.add_argument('--upgrade-commit')
    parser.add_argument('--iso-sha256', required=True)
    parser.add_argument('--verify-only', action='store_true', help='Recheck existing evidence without booting')
    parser.add_argument('--require-kernel', action='store_true',
                        help='Require the same protected ZFS catalog on both disk boots')
    parser.add_argument('--work-dir', type=Path, required=True)
    parser.add_argument('--source-commit', default=os.environ.get('GITHUB_SHA'))
    parser.add_argument('--firmware-dir', type=Path, default=Path(os.environ.get('L400_OVMF_DIR', '/usr/share/OVMF')))
    args = parser.parse_args()
    upgrade = None
    if any(v is not None for v in (args.upgrade_iso, args.upgrade_sha256, args.upgrade_commit)):
        if (not args.upgrade_iso or not re.fullmatch('[0-9a-f]{64}', args.upgrade_sha256 or '')
                or not re.fullmatch('[0-9a-f]{40}', args.upgrade_commit or '')
                or args.iso_sha256 == args.upgrade_sha256 or args.source_commit == args.upgrade_commit
                or args.maintenance or args.recovery_reference or args.terminal_pair or args.order_console):
            parser.error('Use two distinct pinned releases and run upgrade separately')
        args.system_recovery = True
        args.upgrade_iso = args.upgrade_iso.resolve(strict=True)
        upgrade = args.upgrade_commit, args.upgrade_sha256
        verify_digest(args.upgrade_iso, args.upgrade_sha256)
    if args.recovery_reference:
        args.system_recovery = True
        if not args.verify_only and (args.accel != 'kvm' or os.geteuid() == 0 or args.maintenance):
            parser.error('Use unprivileged --accel kvm and run the 16 GiB maintenance test separately')
    if not re.fullmatch(r'[a-f0-9]{40}', args.source_commit or ''):
        parser.error('Exact 40-hex source commit required')
    if not re.fullmatch(r'[a-f0-9]{64}', args.iso_sha256):
        parser.error('Exact 64-hex ISO SHA-256 required')
    iso = args.iso.resolve(strict=True)
    verify_digest(iso, args.iso_sha256)
    if args.verify_only:
        verify_receipt(args.work_dir, iso, args.iso_sha256, args.source_commit, args.require_kernel,
                       args.terminal_pair, args.system_recovery, args.maintenance, args.order_console,
                       args.recovery_reference, upgrade)
        return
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
    marker = secrets.token_hex(6).upper()
    sql_marker = secrets.token_hex(6).upper()
    while sql_marker == marker:
        sql_marker = secrets.token_hex(6).upper()
    password = 'Qa1B' + secrets.token_hex(6)  # Disposable account, never included in evidence.
    evidence = {'source_commit': args.source_commit, 'iso_sha256': args.iso_sha256,
                'iso_path': str(iso), 'dtaara_marker': marker, 'completed_stages': [],
                'sql_marker': sql_marker,
                'scope': f'Offline OVMF/{args.accel} UI install, DTAARA and PostgreSQL record/SQL across two disk boots',
                'checks': [], 'status': 'failed', 'platform_inputs': platform_inputs(firmware, template),
                'qemu_version': subprocess.check_output(
                    ['qemu-system-x86_64', '--version'], text=True).splitlines()[0]}

    def observed(label):
        evidence['checks'].append(label)
        print(label, flush=True)

    resources = ExitStack()
    try:
        size = '16G'
        if args.recovery_reference:
            from recovery_reference import SYSTEM_GIB, configure
            if shutil.disk_usage(work).free < 40 * 1024**3:
                raise ValueError('Reference recovery needs at least 40 GiB of free scratch space')
            size = f'{SYSTEM_GIB}G'
        subprocess.run(['qemu-img', 'create', '-f', 'qcow2', str(disk), size],
                       check=True, timeout=15, capture_output=True)
        install = install_arguments(iso, firmware, variables, disk)
        disk_only = disk_only_arguments(iso, firmware, variables, disk)
        for command in (install, disk_only):
            command[command.index('-accel') + 1] = args.accel
            if args.recovery_reference:
                configure(command, work)
                evidence['reference_ram'] = 'file' if '-object' in command else 'anonymous'
            if args.accel == 'kvm':
                command += ['-cpu', 'host']
        pair = None
        if args.terminal_pair:
            from installed_terminal_link import TerminalLink
            pair = TerminalLink(resources, work, iso, args.accel)
        with (pair.server(install, work / 'install.log', password)
              if pair else Guest(install, work / 'install.log', password)) as guest:
            evidence['install_argv'] = guest.args
            guest.see('GRUB install entry', INSTALL_ENTRY.search, 240)
            source_brand, selection = install_selection(guest.serial, upgrading=upgrade is not None)
            guest.send(selection)
            early = upgrade is not None and args.source_commit in EARLY_INSTALLERS
            guest.see('disk selection', lambda text: f'{source_brand} Installation Manager' in text
                      and (re.search(r'/dev/vda\) [^\r\n]+ shell [^:\r\n]+: ', text) if early
                           else 'Enter the target disk' in text)
                      and bool(re.search(rf'(?m)^/dev/vda\s+{size}\b', text)))
            observed(f'Installer displayed the new {size} virtio guest disk')
            guest.send(b'/dev/vda\r')
            guest.see('explicit destructive-action confirmation',
                      lambda text: confirm_destination(text, early), 30)
            observed('Installer confirmed exact disposable destination /dev/vda')
            guest.send(b'INSTALL\r')
            for index, prompt in enumerate(('New QSECOFR password: ', 'Confirm QSECOFR password: '), 1):
                guest.see(prompt, lambda text: text.count(' QSECOFR: ') == index if early else prompt in text, 30)
                guest.send((password + '\r').encode('ascii'))
            guest.see('installer clock', lambda text: re.search(r' UTC \[[\d :-]+\] \(\w{4}-MM-DD hh:mm:ss \w+ Enter\): ', text)
                      if early else '(YYYY-MM-DD hh:mm:ss or Enter): ' in text)
            guest.send(b'\r')
            if pair:
                pair.enroll(guest)
                observed('Provisioned two separate operator profiles and pinned the SSH host key')
            else:
                guest.see('operator enrollment', lambda text: re.search(r'tty6\. SSH [^\r\n]+\r?\n\w+ \w+ \w+ \(Enter [^)]+\): ', text)
                          if early else 'Operator profile (Enter to finish): ' in text)
                guest.send(b'\r')
                guest.see('no SSH by default', lambda text: remote_disabled(text, early))
            guest.see('successful install and power-off menu',
                      lambda text: installation_visible(text, source_brand, args.source_commit if early else None)
                      and (early or 'Installation complete.' in text and '[P]oweroff' in text))
            observed('Installer completed and offered guest poweroff')
            guest.send(b'P\r')
            guest.poweroff()
            observed('Guest powered off cleanly')

        evidence['completed_stages'].append('install')
        for stage, logfile in [('create', 'installed-boot.log'), ('retrieve', 'installed-reopen.log')]:
            with (pair.server(disk_only, work / logfile, password)
                  if pair else Guest(disk_only, work / logfile, password)) as guest:
                evidence['disk_only_argv'] = guest.args
                evidence[stage + '_argv'] = guest.args
                def exercise():
                    # Finish the record/SQL application before changing authorities.
                    guest.send(b'SIGNOFF\r')
                    guest.see('end data job', lambda text: stage_visible(text, 'sign-on'), 30)
                    guest.send(f'QSECOFR\t{password}\r'.encode('ascii'))
                    guest.see('new authority job', lambda text: stage_visible(text, 'menu'), 60)
                    action, level = ('GRTOBJAUT', '*USE') if stage == 'create' else ('RVKOBJAUT', '*ALL')
                    runtime_command(guest, f'{action} OBJ(QGPL/RCBOOT) OBJTYPE(*DTAARA) USER(OPERONE) AUT({level})',
                                    'Object authorities changed')
                    from installed_services_probe import exercise as service_control
                    service_control(guest, evidence, stage)
                    evidence.setdefault('terminal_sessions', {})[stage] = pair.exercise(stage)
                    expected = marker if stage == 'create' else None
                    if evidence['terminal_sessions'][stage]['permitted_marker'] != expected:
                        raise RuntimeError('Unexpected remote object authority or data')
                    service_control(guest, evidence, stage, after=True)
                    observed(f'SSH 80x24 and 132x27 independent sessions on {stage} boot')
                    observed('Controlled SSH stop, restart and staged network' if stage == 'create'
                             else 'Trial network confirmed after independent remote connections')

                installed_session(guest, marker, sql_marker, stage == 'create', observed, exercise if pair else None,
                                  'FULL' if args.require_kernel else 'DEGRADED', brand=source_brand)
                if args.require_kernel:
                    guid = catalog_guid(guest.serial, require_export=args.order_console or args.recovery_reference)
                    if evidence.setdefault('catalog_pool_guid', guid) != guid:
                        raise ValueError("ZFS pool changed across installed boots")
                    observed('Bound ZFS catalog, xattr=sa, 25 LSM hooks, BTF and cgroup2 controllers')
            evidence['completed_stages'].append(stage)
        if args.order_console:
            from installed_console_probe import exercise as orders
            orders(disk_only, work, password, evidence, observed)
        if args.system_recovery:
            from test_system_recovery import exercise as restore_system
            evidence['recovery'] = restore_system(args.upgrade_iso or iso, work, firmware, template,
                                                  args.accel, password, evidence, observed,
                                                  args.maintenance, reference=args.recovery_reference, upgrade=upgrade,
                                                  source_brand=source_brand)
            if upgrade:
                from test_upgrade_ipl import verify
                verify(work, evidence, *upgrade)
                verify_upgrade_displays(work, upgrade[0], args.source_commit)
                observed('Prior and current releases verified with separate boots and identical ORDAPP state')
            verify_recovery(work, evidence, args.recovery_reference)
        elif args.maintenance:
            from test_maintenance_ipl import exercise as test_patch
            evidence['maintenance'] = test_patch(iso, work, firmware, template, args.accel, password, evidence, observed)
        if args.maintenance:
            verify_maintenance(work, evidence)
        verify_digest(iso, args.iso_sha256)
        if upgrade:
            verify_digest(args.upgrade_iso, args.upgrade_sha256)
        evidence['serial_sha256'] = {p.name: hashlib.sha256(p.read_bytes()).hexdigest()
                                     for p in work.glob('*.log')}
        if pair:
            verify_terminals(work, evidence)
        if args.order_console:
            from installed_console_probe import verify
            verify(work, evidence)
        if evidence['platform_inputs'] != platform_inputs(firmware, template):
            raise ValueError('Firmware or QEMU changed during installation')
        evidence['status'] = 'passed'
    except Exception as error:
        evidence['error'] = str(error)
        raise
    finally:
        resources.close()
        (work / 'summary.json').write_text(json.dumps(evidence, indent=2) + '\n')


if __name__ == '__main__':
    main()
