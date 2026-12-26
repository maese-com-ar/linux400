"""Repeatable product-only console workflow on a throw-away disk overlay."""
import hashlib
import re
from pathlib import Path

from test_ci_iso_boot import BRAND, release_brand, stage_visible, visible_text

LOG = 'console-orders.log'
F12 = b'\x1b[24~'
F10 = b'\x1b[21~'


def steps(oid, operations=False, *, brand=BRAND):
    administration = [
        (b'WRKSYSVAL\r', 'Work with System Values', 'QSTGLOWLMT'),
        (b'2\r', 'Current', 'Enter=Review'),
        (b'DISCARD\r', 'New  DISCARD', 'F10=Apply'),
        (F12, 'Change cancelled', 'F5=Refresh'),
        (b'\x1bOSSYSOPER\r', 'New  SYSOPER', 'F10=Apply'),
        (F10, 'System value changed', 'SYSOPER'),
        (F12, f'{brand} Main Menu', 'Selection or command'),
        (b'WRKSYSSTS\r', 'SYSTEM_NAME', 'SYSOPER'),
        (F12, f'{brand} Main Menu', 'Selection or command'),
    ]
    return (administration if operations else []) + [
        (b'GO ORDAPP\r', 'Work with Orders', 'Install the sample order application'),
        (b'9\r', 'Create library ORDAPP', 'F10=Create'),
        (F12, 'Work with Orders', 'Install the sample order application'),
        (b'9\r', 'Create library ORDAPP', 'F10=Create'),
        (F10, 'ORDAPP installed.', 'Sample customers C1 and C2'),
        (b'1\r', 'Enter=Review', 'Reference widget'),
        (f'{oid}\tC2\t2\x1b[B7\r'.encode(), 'Review order', '3.20'),
        (b'Y\r', 'Work with Orders', f'Order {oid} saved. Net 3.20'),
        (F12, f'{brand} Main Menu', 'Selection or command'),
        (f"RUNSQL SQL('SELECT net FROM ordapp.ordhdr WHERE oid=''{oid}''')\r".encode(),
         'Query completed', '3.20'),
        (F12, f'{brand} Main Menu', 'Selection or command'),
        (b'PWRDWNSYS\r', f'Confirm power down of {brand}?', 'PWRDWNSYS'),
    ]


def exercise(disk_only, work, password, report, observed):
    from test_ci_iso_install import Guest, catalog_guid
    from test_installed_kernel import digest
    disk = work / 'guest.qcow2'
    original = digest(disk)
    args = list(disk_only)
    slot, = [i for i, value in enumerate(args) if str(value) == f'if=virtio,format=qcow2,file={disk}']
    args[slot] += ',snapshot=on'
    oid = 'QA' + report['sql_marker'][:8]
    positions = []
    with Guest(args, work / LOG, password) as console:
        console.see('order console sign-on', lambda text: stage_visible(text, 'sign-on'))
        console.send(f'QSECOFR\t{password}\r'.encode('ascii'))
        console.see('order console menu', lambda text: stage_visible(text, 'menu'), 60)
        if report.get('catalog_pool_guid') and catalog_guid(console.serial) != report['catalog_pool_guid']:
            raise RuntimeError('Unexpected console catalog')
        for keys, label, value in steps(oid, operations=True):
            console.send(keys)
            console.see(label, lambda text: matches(text, label, value), 300 if keys == F10 else 75)
            positions.append(len(console.serial))
        console.send(b'\r')
        console.poweroff()
        if (report.get('catalog_pool_guid')
                and catalog_guid(console.serial, require_export=True) != report['catalog_pool_guid']):
            raise RuntimeError('Console did not export its original ZFS pool')
    if original != digest(disk):
        raise RuntimeError('The console overlay changed its original disk')
    report['console'] = dict(oid=oid, positions=positions, original_disk=original, argv=args, operations=True)
    observed('Administrative console cancels a proposed value, confirms another and observes it in WRKSYSSTS')
    observed('ORDAPP installation, two-item order and SQL from the product console on an isolated overlay')


def matches(text, label, value):
    screen = visible_text(text)
    return label in screen and value in screen


def verify(work, report):
    from test_ci_iso_install import catalog_guid
    item = report['console']
    trace = (Path(work) / LOG).read_bytes()
    raw = trace.decode()
    if report.get('catalog_pool_guid') and catalog_guid(raw, require_export=True) != report['catalog_pool_guid']:
        raise ValueError('Missing console catalog shutdown')
    oid = 'QA' + report['sql_marker'][:8]
    original = report['disk_only_argv']
    argv = item['argv']
    if (report['serial_sha256'][LOG] != hashlib.sha256(trace).hexdigest()
            or not re.fullmatch('[0-9a-f]{64}', item['original_disk'])
            or [arg for arg in argv if arg.endswith(',snapshot=on')] !=
            [arg + ',snapshot=on' for arg in original if arg.startswith('if=virtio,format=qcow2,file=')]
            or sum(arg.endswith(',snapshot=on') for arg in argv) != 1
            or [arg.removesuffix(',snapshot=on') for arg in argv if arg.startswith('if=')]
            != [arg for arg in original if arg.startswith('if=')]
            or argv[argv.index('-nic') + 1] != 'none' or '-netdev' in argv
            or item.get('operations') is not True or item['oid'] != oid):
        raise ValueError('Changed console source or operator receipt')
    prior = 0
    brand = release_brand(report.get('source_commit'))
    expected = steps(oid, item.get('operations', False), brand=brand)
    for (_, label, value), end in zip(expected, item['positions'], strict=True):
        if type(end) is not int or not prior < end <= len(raw) or not matches(raw[:end], label, value):
            raise ValueError(f'Missing order console step {label}')
        prior = end
