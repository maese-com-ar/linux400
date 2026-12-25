"""Small, local operations channel between the supervisor and its exact runtime.

Only the supervised child process can submit requests. No shell, inherited
user credentials, path arguments or untrusted command names are accepted.
"""
from datetime import UTC, datetime
import json
import os
from pathlib import Path
import re
import signal
import socket
import struct
import subprocess
import time

import l400_installed_access as access
from l400_installed_database import RUN, check_directory, read_config, stop
import l400_network as network
import l400_profiles as profiles
from l400_maintenance import atomic
from l400_ptf_payload import version

EVENTS = Path('/var/lib/l400/operator-events.json')
PROBLEMS = (OSError, ValueError, TypeError, KeyError, RuntimeError, subprocess.SubprocessError)
COMMANDS = {'STATUS', 'EVENTS', 'SUPPORT', 'PROFILES', 'NEWPROFILE', 'STARTSSH', 'ENDSSH', 'SETNET', 'ACCEPTNET', 'CANCELNET'} | profiles.CHANGES
MUTATING = COMMANDS - {'STATUS', 'EVENTS', 'SUPPORT', 'PROFILES'}
REASONS = {
    'STATUS': 'Check supervisor and storage. Retry STATUS.',
    'PROFILES': 'Check the enrolled users and application groups on the console.',
    'NEWPROFILE': 'Check WRKUSRPRF. Resume a pending profile with its original name and group.',
    **dict.fromkeys(profiles.CHANGES, 'Check WRKUSRPRF for current UID and sign-on status.'),
    'SUPPORT': 'Check installed versions, operator history and storage.',
    'EVENTS': 'Check the integrity of the saved operator history.',
    'STARTSSH': 'Check enrolled keys, interface and port availability.',
    'ENDSSH': 'Check listener status. Existing sessions end at signoff.',
    'SETNET': 'Check interface, static IPv4 and revision. Clear a pending trial first.',
    'ACCEPTNET': 'Check the trial address and listener before acceptance.',
    'CANCELNET': 'Cancel before trial IPL. For an active trial restart without accepting.',
}
EVENT_NAMES = COMMANDS | {'IPL', 'ROLLBACK', 'TRIAL', 'SSH_EXIT'}
RESULTS = {'REQUESTED', 'COMPLETED', 'FAILED', 'UNAVAILABLE'}


def validate(fields, admin):
    if not isinstance(fields, dict) or not all(isinstance(v, str) for v in fields.values()):
        raise ValueError('Invalid operation')
    op = fields['OP']
    if op not in COMMANDS or type(admin) is not bool or not (admin or op == 'STATUS'):
        raise ValueError('Not an operator')
    required = {'OP'}
    if op in MUTATING:
        if fields.get('CONFIRM') != '*YES':
            raise ValueError('Explicit confirmation required')
        required.add('CONFIRM')
    if op.endswith('NET'):
        required.add('REVISION')
        if not re.fullmatch(r'(0|[1-9][0-9]{0,18})', fields['REVISION']):
            raise ValueError('Expected network revision')
    if op == 'NEWPROFILE':
        required.update({'USER', 'GROUP', 'PID'})
        if (not re.fullmatch(r'[1-9][0-9]{0,8}', fields['PID'])
                or not access.valid_name(fields['USER'].lower())
                or (fields['GROUP'] != '*NONE' and not access.valid_name(fields['GROUP'].lower()))):
            raise ValueError('Invalid profile request')
    if op in profiles.CHANGES:
        required.update({'USER', 'UID'})
        if (not access.valid_name(fields['USER'].lower())
                or not re.fullmatch(r'[1-9][0-9]{3,4}', fields['UID'])
                or not profiles.valid_id(int(fields['UID']))):
            raise ValueError('Invalid profile identity')
        if op == 'RESETPWD':
            required.add('PID')
            if not re.fullmatch(r'[1-9][0-9]{0,8}', fields['PID']):
                raise ValueError('Invalid terminal')
    if op == 'SETNET':
        required.update({'IFC', 'ADDRESS', 'GATEWAY', 'DNS'})
    if set(fields) != required:
        raise ValueError('Wrong parameters')
    return op


def events():
    if not os.path.lexists(EVENTS):
        return []
    rows = json.loads(read_config(EVENTS))
    if not isinstance(rows, list) or len(rows) > 64:
        raise ValueError('Invalid operator history')
    for row in rows:
        if (not isinstance(row, list) or len(row) != 3 or row[1] not in EVENT_NAMES
                or row[2] not in RESULTS or not re.fullmatch(r'\d{4}-\d\d-\d\dT\d\d:\d\d:\d\dZ', row[0])):
            raise ValueError('Unexpected operator history')
    return rows


def record(operation, result):
    if operation not in EVENT_NAMES or result not in RESULTS:
        raise ValueError('Invalid operator event')
    check_directory(EVENTS.parent)
    stamp = datetime.now(UTC).strftime('%Y-%m-%dT%H:%M:%SZ')
    rows = events()[-63:] + [[stamp, operation, result]]
    atomic(EVENTS, json.dumps(rows).encode('ascii'))


def note(operation, result):
    try:
        record(operation, result)
    except PROBLEMS:
        print('Historial del operador no disponible. Revise el almacenamiento.', flush=True)


def resources():
    memory = {key: int(n) // 1024 for key, n in re.findall(
        r'^(MemAvailable|MemTotal):\s+(\d+) kB$', Path('/proc/meminfo').read_text(), re.M)}
    avg = Path('/proc/loadavg').read_text().split()[0]
    return [['UPTIME_SECONDS', str(int(time.clock_gettime(time.CLOCK_BOOTTIME)))],
            ['MEMORY_MIB', f"{memory['MemAvailable']} available of {memory['MemTotal']}"],
            ['LOAD_1_MINUTE', avg]]


def state_of(proc):
    return 'ACTIVE' if proc and proc.poll() is None else 'STOPPED'


def respond(connection, runtime, execute):
    # Linux SO_PEERCRED is set at connect time. Test the pid, uid and
    # original process lifetime, not any identifier in a request.
    peer = connection.getsockopt(socket.SOL_SOCKET, socket.SO_PEERCRED, struct.calcsize('3i'))
    pid, uid, _ = struct.unpack('3i', peer)
    if pid != runtime.pid or uid != 0 or runtime.poll() is not None:
        return
    connection.settimeout(1)
    with connection.makefile('rb') as stream:
        raw = stream.readline(1025)
        if len(raw) > 1024 or not raw.endswith(b'\n'):
            return
    req = json.loads(raw)
    if not isinstance(req, dict) or set(req) != {'fields', 'admin'}:
        return
    op = validate(req['fields'], req['admin'])
    try:
        rows = execute(op, req['fields'], req['admin'])
        result = dict(ok=True, rows=rows)
    except PROBLEMS:
        if op in MUTATING:
            note(op, 'FAILED')
        result = dict(ok=False, rows=[['ACTION', REASONS[op]]])
    connection.sendall(json.dumps(result).encode('ascii')+b'\n')


class Operations:
    def __init__(self, runtime, postgres, loader):
        self.runtime = runtime
        self.postgres = postgres
        self.loader = loader
        self.boot = network.BOOT.read_text().strip()
        self.endpoint = RUN / f'operations-{os.getpid()}.sock'
        self.server = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        self.ssh = None
        self.available = False
        self.bound = False
        self.network_state = None

    def start(self):
        check_directory(RUN)
        self.server.bind(str(self.endpoint))
        self.bound = True
        self.endpoint.chmod(0o600)
        self.server.listen(8)
        self.server.setblocking(False)
        try:
            old = network.read()
            current = network.transition(old, self.boot)
            self.network_state = current
            self.ssh = network.installed(current, self.boot)
            self.available = not os.path.lexists(access.CONFIG / access.ACCESS) or self.ssh is not None
            if old != current:
                note('TRIAL' if current['trial'] else 'ROLLBACK', 'COMPLETED' if self.available else 'FAILED')
        except PROBLEMS:
            print('Red no disponible. Revise el perfil desde la consola local.', flush=True)
        note('IPL', 'COMPLETED' if self.available else 'UNAVAILABLE')

    def check(self):
        if self.ssh and self.ssh.poll() is not None:
            self.ssh = None
            note('SSH_EXIT', 'FAILED')
        try:
            connection, _ = self.server.accept()
        except BlockingIOError:
            return
        with connection:
            try:
                respond(connection, self.runtime, self.execute)
            except PROBLEMS:
                # A malformed/aborted operation must not terminate the
                # database supervisor or put payloads in diagnostic logs.
                return

    def close(self):
        try:
            if self.ssh:
                stop(self.ssh, signal.SIGTERM)
        finally:
            self.server.close()
            if self.bound:
                self.endpoint.unlink(missing_ok=True)
                self.bound = False

    def status(self, admin):
        rows = [['RUNTIME', state_of(self.runtime)], ['POSTGRESQL', state_of(self.postgres)],
                ['KERNEL_GUARD', state_of(self.loader) if self.loader else 'NOT CONFIGURED'],
                ['SSH', state_of(self.ssh)], *resources()]
        if not admin:
            return rows
        state = self.network_state
        if state is None or state != network.read():
            return rows + [['NETWORK', 'UNAVAILABLE - check the saved network profile']]
        phase = ('TRIAL - accept or restart to roll back' if state['trial'] == self.boot
                 else 'PENDING - next IPL' if state['pending'] else 'CONFIRMED')
        rows += [['NETWORK', phase], ['REVISION', str(state['revision'])],
                 ['INTERFACES', ', '.join(sorted(access.interfaces()))[:60] or 'NONE']]
        current = network.effective(state, self.boot)
        if not current and os.path.lexists(access.CONFIG / access.ACCESS):
            original = json.loads(read_config(access.CONFIG / access.ACCESS))
            current = network.profile({k: original[k] for k in ['address', 'mac', 'gateway']} | {'dns': ''})
        if current:
            rows += [['ADDRESS', current['address']], ['GATEWAY', current['gateway'] or 'NONE'],
                     ['DNS', current['dns'] or 'NONE']]
        if state['pending']:
            rows.append(['NEXT_ADDRESS', state['pending']['address']])
        if not self.available:
            rows.append(['ACTION', 'Check enrolled interface, address and terminal keys'])
        return rows

    def support(self):
        # Build from the public process observations. Do not echo arbitrary
        # errors, Linux paths, addresses, boot IDs, keys or account data.
        report = self.status(False)
        release = os.uname().release
        report.append(['KERNEL', release if re.fullmatch(r'[a-zA-Z0-9_.+-]{1,64}', release) else 'UNKNOWN'])
        try:
            first, *_ = read_config(RUN / 'ptf-level', private=False).splitlines()
            tag, ticket, base, level = first.split()
            if tag != 'L400PTF1' or ticket != self.boot:
                raise ValueError('Stale IPL')
            version(base)
            version(level)
            report += [['BASE', base], ['CONFIRMED_PTF', level]]
        except PROBLEMS:
            report.append(['ACTION', 'Verify the IPL and the confirmed level in WRKPTF.'])
        try:
            issue = next((' '.join(row) for row in reversed(events()) if row[2] in {'FAILED', 'UNAVAILABLE'}), None)
            report.append(['LAST_ALERT_UTC', issue or 'NONE IN SAVED HISTORY'])
        except PROBLEMS:
            report.append(['ACTION', 'Check the saved operator history.'])
        return report

    def execute(self, op, fields, admin):
        if op == 'PROFILES' and admin:
            return profiles.view()
        if op == 'NEWPROFILE' and admin:
            record(op, 'REQUESTED')
            result = profiles.create(fields['USER'].lower(),
                                     '' if fields['GROUP'] == '*NONE' else fields['GROUP'].lower(),
                                     int(fields['PID']))
            note(op, 'COMPLETED')
            return result
        if op in profiles.CHANGES and admin:
            record(op, 'REQUESTED')
            result = profiles.change(op, fields['USER'].lower(), int(fields['UID']),
                                     int(fields['PID']) if op == 'RESETPWD' else None)
            note(op, 'COMPLETED')
            return result
        if op == 'SUPPORT' and admin:
            return self.support()
        if op == 'STATUS':
            return self.status(admin)
        if op == 'EVENTS':
            return [[date, f'{name} {result}'] for date, name, result in reversed(events())] or [['HISTORY', 'EMPTY']]
        state = self.network_state
        if not admin or state is None or state != network.read():
            raise ValueError('Missing or changed installed profile')
        record(op, 'REQUESTED')
        if op == 'ENDSSH':
            if not self.ssh or self.ssh.poll() is not None:
                raise ValueError('Listener not active')
            stop(self.ssh, signal.SIGTERM)
            self.ssh = None
            text = 'SSH listener stopped until STARTSSH or IPL. Existing jobs sign off normally.'
        elif op == 'STARTSSH':
            if self.ssh or not os.path.lexists(access.CONFIG / access.ACCESS):
                raise ValueError('No enrolled access or already active')
            self.ssh = network.installed(state, self.boot)
            if not self.ssh:
                raise ValueError('Terminal unavailable')
            try:
                self.ssh.wait(timeout=.5)
            except subprocess.TimeoutExpired:
                self.available = True
            else:
                self.ssh = None
                raise ValueError('Listener failed')
            text = 'SSH listener started. Verify remote access from an enrolled terminal.'
        else:
            profile = (network.select(fields['IFC'], fields['ADDRESS'], fields['GATEWAY'], fields['DNS'])
                       if op == 'SETNET' else None)
            ready = self.available and (not os.path.lexists(access.CONFIG / access.ACCESS)
                                        or state_of(self.ssh) == 'ACTIVE')
            self.network_state = network.change(state, self.boot, op, fields['REVISION'], profile, ready)
            text = {'SETNET': 'Network staged for one trial IPL. Accept after checking connectivity.',
                    'ACCEPTNET': 'Trial network accepted.', 'CANCELNET': 'Pending trial cancelled.'}[op]
        try:
            record(op, 'COMPLETED')
        except PROBLEMS:
            return [['WARNING', 'Operation applied. Review status and repair operator history before retry.']]
        return [['RESULT', text]]
