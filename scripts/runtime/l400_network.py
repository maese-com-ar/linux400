"""Single installed IPv4 interface with a trial IPL and explicit acceptance.

No command takes a Linux path or arbitrary ip arguments. Changing the network
never changes an SSH account, host identity or authorized public key.
"""
from ipaddress import IPv4Address
import json
import os
from pathlib import Path
import re
import uuid

import l400_installed_access as access
from l400_installed_database import read_config
from l400_maintenance import atomic

STATE = access.CONFIG / 'network.json'
BOOT = Path('/proc/sys/kernel/random/boot_id')
RESOLVER = Path('/etc/resolv.conf')
MARKER = '# Managed by Linux/400\n'


def profile(record):
    if not isinstance(record, dict) or set(record) != {'mac', 'address', 'gateway', 'dns'}:
        raise ValueError('Incomplete network profile')
    if not all(isinstance(v, str) for v in record.values()):
        raise ValueError('Invalid network fields')
    if not re.fullmatch(r'(?:[a-f0-9]{2}:){5}[a-f0-9]{2}', record['mac']):
        raise ValueError('Invalid interface address')
    access.network(record['address'], record['gateway'])
    if record['dns']:
        ip = IPv4Address(record['dns'])
        if ip.is_multicast or ip.is_unspecified or ip.is_loopback or ip.is_reserved:
            raise ValueError('Invalid DNS address')
    return record


def select(iface, address, gateway, dns):
    choices = [(name, mac) for name, mac in access.interfaces().items() if name.upper() == iface.upper()]
    if len(choices) != 1:
        raise ValueError('Select one installed interface')
    return profile(dict(mac=choices[0][1], address=address,
                        gateway='' if gateway == '*NONE' else gateway, dns='' if dns == '*NONE' else dns))


def initial():
    return dict(version=1, revision=0, accepted=None, pending=None, scheduled=None, trial=None)


def validate(state):
    if (not isinstance(state, dict) or set(state) != set(initial()) or type(state['version']) is not int
            or state['version'] != 1 or type(state['revision']) is not int or not 0 <= state['revision'] < 2**63
            or (state['pending'] is None) != (state['scheduled'] is None)
            or state['trial'] is not None and (state['pending'] is None or state['trial'] == state['scheduled'])):
        raise ValueError('Invalid network state')
    for field in ('scheduled', 'trial'):
        if state[field] is not None and str(uuid.UUID(str(state[field]))) != state[field]:
            raise ValueError('Invalid network boot identity')
    for field in ('accepted', 'pending'):
        if state[field] is not None:
            profile(state[field])
    return state


def read():
    if not os.path.lexists(STATE):
        return initial()
    state = validate(json.loads(read_config(STATE)))
    if state['revision'] == 0:
        raise ValueError('Invalid network generation')
    return state


def update(state, **changes):
    new = validate(dict(state, revision=state['revision']+1, **changes))
    if state != read():
        raise ValueError('Network revision changed')
    atomic(STATE, json.dumps(new, sort_keys=True).encode('ascii'))
    return new


def effective(state, boot):
    return state['pending'] if state['trial'] == boot else state['accepted']


def transition(state, boot):
    if state['pending'] is None or boot in (state['scheduled'], state['trial']):
        return state
    if state['trial'] is None:
        # Write the trial boot id before changing even one network resource.
        return update(state, trial=boot)
    return update(state, pending=None, scheduled=None, trial=None)


def change(state, boot, op, revision, new=None, ready=False):
    if str(state['revision']) != revision:
        raise ValueError('Refresh network revision')
    if op == 'SETNET' and state['pending'] is None:
        return update(state, pending=profile(new), scheduled=boot)
    if op == 'CANCELNET' and state['scheduled'] == boot:
        return update(state, pending=None, scheduled=None)
    if op == 'ACCEPTNET' and state['trial'] == boot and ready:
        return update(state, accepted=state['pending'], pending=None, scheduled=None, trial=None)
    raise ValueError('Incompatible network transition')


def resolver(dns):
    # The installed image starts without resolv.conf. Never replace a foreign
    # file, symlink or mounted resolver (including that of a lab container).
    previous = None
    if os.path.lexists(RESOLVER):
        if RESOLVER.is_symlink() or RESOLVER.is_mount():
            if dns:
                raise ValueError('Unmanaged resolver')
            return
        previous = read_config(RESOLVER, private=False)
        if not previous.startswith(MARKER):
            if dns:
                raise ValueError('Unmanaged resolver')
            return
    if not dns and previous is None:
        return
    data = MARKER + (f'nameserver {dns}\n' if dns else '')
    if data != previous:
        atomic(RESOLVER, data.encode('ascii'), mode=0o644)


def installed(state, boot):
    """Apply only an enrolled or locally reviewed interface on installed IPL."""
    if os.geteuid() or Path('/run/l400/boot-mode').read_text().strip() != 'installed':
        raise ValueError('Installed supervisor required')
    override = effective(state, boot)
    if override and not os.path.lexists(access.CONFIG / access.ACCESS):
        device, = [name for name, mac in access.interfaces().items() if mac == override['mac']]
        local = access.network(override['address'], override['gateway'])
        access.configure_address(device, local, override['gateway'])
    if state['revision']:
        resolver(override['dns'] if override else '')
    return access.start(override)
