"""Installed terminal profiles. Only the single installed supervisor calls here.

The runtime carries a name and group, never a password or shadow entry. A
short-lived, private local socket joins the credential to the authenticated
console PID. An interrupted enrollment may only finish its original identity.
"""
import grp
import json
import os
from pathlib import Path
import pwd
import re
import socket
import stat
import struct

import l400_installed_access as access
from l400_installed_database import RUN, check_directory, read_config
from l400_maintenance import atomic
from l400_system_image import sync_directory, require

PENDING = Path('/var/lib/l400/profile-create.json')
GROUPS = access.CONFIG / 'application-groups.json'
HOME = Path('/home')
BUSYBOX = '/bin/busybox'
MIN_ID = 1000
MAX_ID = 59999
HASH = re.compile(r'\$6\$[A-Za-z0-9./]{1,16}\$[A-Za-z0-9./]{86}')
# The leading bang blocks login. The tag distinguishes a product lock from
# an unrelated administrator lock. Retirement permanently discards the hash.
DISABLED = '!l400!'
RETIRED = '!l400-retired!'
CHANGES = {'DISABLEUSER', 'ENABLEUSER', 'RESETPWD', 'RETIREUSER'}


def valid_id(number):
    return type(number) is int and MIN_ID <= number <= MAX_ID


def verify_platform():
    require(os.geteuid() == os.getuid() == 0 and pwd.getpwuid(0).pw_name == 'qsecofr'
            and (RUN / 'boot-mode').read_text() == 'installed\n'
            and read_config(access.CONFIG / 'installed', private=False) == 'installed-pg19\n',
            'Installed operator required')
    for folder in [RUN, PENDING.parent, access.CONFIG, HOME, Path('/etc')]:
        check_directory(folder)


def groups():
    if not os.path.lexists(GROUPS):
        return {}
    records = json.loads(read_config(GROUPS))
    require(isinstance(records, dict) and len(records) <= access.MAX_USERS
            and all(access.valid_name(k) and valid_id(v) and grp.getgrnam(k).gr_gid == v
                    and grp.getgrgid(v).gr_name == k for k, v in records.items()),
            'Invalid application group inventory')
    return records


def credentials(pid):
    require(type(pid) is int and pid > 1, 'Invalid terminal')
    path = RUN / f'profile-{pid}.sock'
    info = path.lstat()
    require(stat.S_ISSOCK(info.st_mode) and info.st_uid == 0 and stat.S_IMODE(info.st_mode) == 0o600,
            'Private terminal required')
    with socket.socket(socket.AF_UNIX) as client:
        client.settimeout(5)
        client.connect(str(path))
        peer = client.getsockopt(socket.SOL_SOCKET, socket.SO_PEERCRED, struct.calcsize('3i'))
        actual_pid, uid, _ = struct.unpack('3i', peer)
        require(actual_pid == pid and uid == 0, 'Wrong terminal')
        with client.makefile('rb') as data:
            value = data.read(130)
    require(re.fullmatch(rb'[!-~]{12,128}\n', value), 'Invalid credential')
    result = access.run(BUSYBOX, 'mkpasswd', '-m', 'sha512', '-P', '0', data=value)
    require(HASH.fullmatch(result), 'Credential unavailable')
    return result


def shadow(user):
    rows = [line.split(':') for line in read_config(Path('/etc/shadow'), private=False).splitlines()
            if line.startswith(user + ':')]
    require(len(rows) == 1 and len(rows[0]) >= 2 and rows[0][1], 'Check account state')
    return rows[0][1]


def locked(user):
    return shadow(user).startswith(('!', '*'))


def status(entry):
    if entry == RETIRED:
        return 'RETIRED'
    if entry.startswith(DISABLED) and HASH.fullmatch(entry[len(DISABLED):]):
        return 'DISABLED'
    if HASH.fullmatch(entry):
        return 'ENABLED'
    return 'LOCKED'


def population():
    terminals = grp.getgrnam('l400users')
    result = {}
    for user in terminals.gr_mem:
        account = pwd.getpwnam(user)
        require(access.valid_name(user) and valid_id(account.pw_uid) and account.pw_gid > 0
                and account.pw_shell == access.SHELL and pwd.getpwuid(account.pw_uid).pw_name == user,
                'Check terminal identities')
        result[user] = account
    require(len(result) == len(terminals.gr_mem) <= access.MAX_USERS, 'Invalid number of profiles')
    return result


def pending():
    if not os.path.lexists(PENDING):
        return None
    plan = json.loads(read_config(PENDING))
    require(isinstance(plan, dict) and set(plan) == {'user', 'role', 'uid', 'gid'}
            and access.valid_name(plan['user']) and valid_id(plan['uid'])
            and (plan['role'] == '' and plan['gid'] is None or
                 access.valid_name(plan['role']) and plan['user'] != plan['role']
                 and valid_id(plan['gid']) and plan['gid'] != plan['uid']),
            'Review incomplete enrollment')
    return plan


def view():
    verify_platform()
    enrolled = population()
    roles = groups()
    allowed = set()
    if os.path.lexists(access.CONFIG / access.ACCESS):
        allowed = set(json.loads(read_config(access.CONFIG / access.ACCESS))['users'])
    rows = [['QSECOFR', '0|ADMIN|CONSOLE|*NONE']]
    plan = pending()
    for name, account in sorted(enrolled.items()):
        state = status(shadow(name))
        channel = 'LOCAL+KEY' if name in allowed else 'LOCAL'
        names = [role.upper() for role in roles if name in grp.getgrnam(role).gr_mem]
        require(len(names) <= 1, 'Unexpected application groups')
        role = names[0] if names else '*NONE'
        if plan and name == plan['user']:
            state = 'PENDING'
            role = plan['role'].upper() or '*NONE'
        rows.append([name.upper(), f'{account.pw_uid}|{state}|{channel}|{role}'])
    if plan and plan['user'] not in enrolled:
        rows.append([plan['user'].upper(), f"{plan['uid']}|PENDING|LOCAL|{plan['role'].upper() or '*NONE'}"])
    return rows


def new_plan(user, role, accounts, all_groups, roles):
    require(access.valid_name(user) and (not role or access.valid_name(role) and role != user),
            'Invalid operator or group')
    require(user not in accounts and user not in all_groups and not os.path.lexists(HOME / user)
            and not os.path.lexists(Path('/l400/QSYS') / user.upper()), 'Reserved profile')
    require(not role or role in roles or (role not in accounts and role not in all_groups
            and not os.path.lexists(Path('/l400/QSYS') / role.upper())), 'Reserved group')
    ids = [a.pw_uid for a in accounts.values()] + [g.gr_gid for g in all_groups.values()]
    uid = max([MIN_ID-1, *(value for value in ids if valid_id(value))]) + 1
    gid = roles.get(role, uid + 1) if role else None
    require(valid_id(uid) and (gid is None or valid_id(gid)), 'No operator IDs available')
    return dict(user=user, role=role, uid=uid, gid=gid)


def ensure_group(group, gid, members=None):
    known = {g.gr_name: g for g in grp.getgrall()}
    if group not in known:
        require(all(g.gr_gid != gid for g in known.values()), 'GID no longer available')
        access.run(BUSYBOX, 'addgroup', '-g', str(gid), group)
        sync_directory(Path('/etc'))
    actual = grp.getgrnam(group)
    require(actual.gr_gid == gid and grp.getgrgid(gid).gr_name == group
            and (members is None or set(actual.gr_mem) <= members), 'Group binding changed')


def ensure_membership(user, group):
    if user not in grp.getgrnam(group).gr_mem:
        access.run(BUSYBOX, 'addgroup', user, group)
        sync_directory(Path('/etc'))
    require(user in grp.getgrnam(group).gr_mem, 'Group assignment failed')


def provision(plan, roles, password):
    user, uid, role, gid = (plan[key] for key in ('user', 'uid', 'role', 'gid'))
    ensure_group(user, uid, {user})
    if role:
        ensure_group(role, gid, None if role in roles else {user})
        if role not in roles:
            atomic(GROUPS, json.dumps(roles | {role: gid}, sort_keys=True).encode())
    if not any(a.pw_name == user for a in pwd.getpwall()):
        require(all(a.pw_uid != uid for a in pwd.getpwall()), 'UID no longer available')
        access.run(BUSYBOX, 'adduser', '-D', '-H', '-G', user, '-u', str(uid), '-s', access.SHELL, user)
        sync_directory(Path('/etc'))
    account = pwd.getpwnam(user)
    home = HOME / user
    require(account.pw_uid == uid and account.pw_gid == uid and pwd.getpwuid(uid).pw_name == user
            and account.pw_shell == access.SHELL and account.pw_dir == str(home), 'Profile binding changed')
    if not home.exists():
        home.mkdir(mode=0o755)
        home.chmod(0o755)
        sync_directory(HOME)
    check_directory(home)
    if locked(user):
        if role:
            ensure_membership(user, role)
        ensure_membership(user, 'l400users')
        # Enable sign-on last. Never reset a password on replay.
        access.run(BUSYBOX, 'chpasswd', '-e', data=f'{user}:{password}\n'.encode())
        sync_directory(Path('/etc'))
    require(not locked(user) and user in population() and (not role or user in grp.getgrnam(role).gr_mem),
            'Review enrolled profile')
    PENDING.unlink()
    sync_directory(PENDING.parent)


def create(user, role, pid):
    verify_platform()
    plan, roles = pending(), groups()
    if plan is None:
        require(len(population()) < access.MAX_USERS, 'Terminal profile limit')
        plan = new_plan(user, role, {a.pw_name: a for a in pwd.getpwall()},
                        {g.gr_name: g for g in grp.getgrall()}, roles)
    require(user == plan['user'] and role == plan['role'], 'Finish interrupted enrollment first')
    password = credentials(pid)
    if not os.path.lexists(PENDING):
        atomic(PENDING, json.dumps(plan, sort_keys=True).encode())
    provision(plan, roles, password)
    return [['RESULT', 'Local operator enrolled. Verify access from a second terminal.']]


def change(op, user, uid, pid=None):
    """One supervisor serializes changes. A single shadow replacement is
    the commit point. No password, hash or pending unlock file is published.
    """
    verify_platform()
    require(pending() is None and op in CHANGES and valid_id(uid) and access.valid_name(user)
            and ((op == 'RESETPWD') == (pid is not None)), 'Invalid change')
    account = population().get(user)
    require(account is not None and account.pw_uid == uid, 'Review profile identity')
    current = shadow(user)
    state = status(current)
    if op == 'DISABLEUSER' and state == 'ENABLED':
        replacement = DISABLED + current
    elif op == 'ENABLEUSER' and state == 'DISABLED':
        replacement = current[len(DISABLED):]
    elif op == 'RESETPWD' and state == 'ENABLED':
        replacement = credentials(pid)
    elif op == 'RETIREUSER' and state == 'DISABLED':
        replacement = RETIRED
    else:
        raise ValueError('Review profile status')
    require(population().get(user) == account and pending() is None and shadow(user) == current,
            'Changed profile')
    access.run(BUSYBOX, 'chpasswd', '-e', data=f'{user}:{replacement}\n'.encode())
    sync_directory(Path('/etc'))
    require(shadow(user) == replacement and population().get(user) == account, 'Check sign-on state')
    return [['RESULT', status(replacement)]]
