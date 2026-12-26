"""Prove the spare and the independently restored prior release across IPL."""
import hashlib
import json
from pathlib import Path
from command_schema import command_schema
import re
import shutil
import uuid

from test_ci_iso_install import (Guest, application_evidence, catalog_guid, disk_only_arguments,
                                  installed_session, persistence_visible)
from test_installed_kernel import digest


def exercise(iso, stage, logs, firmware, template, accel, password, report, observed, receipt, revision, pin):
    from test_application_recovery import observe
    target = stage / 'upgraded.qcow2'
    variables = stage / 'upgrade-vars.fd'
    shutil.copyfile(template, variables)
    machine = str(uuid.uuid4())
    argv = disk_only_arguments(iso, firmware, variables, target)
    argv[argv.index('-accel') + 1] = accel
    if accel == 'kvm':
        argv += ['-cpu', 'host']
    argv += ['-uuid', machine]
    pool = report.get('catalog_pool_guid')
    for boot in ['upgrade-boot', 'upgrade-reopen']:
        with Guest(argv, logs / f'{boot}.log', password) as guest:
            installed_session(guest, report['dtaara_marker'], report['sql_marker'], False, observed,
                              expected_mode='FULL' if pool else 'DEGRADED')
            if pool and catalog_guid(guest.serial) != pool:
                raise ValueError('Upgraded machine opened an unrelated catalog')
    receipt['recheck'] = observe(stage, target, pool, accel, logs, 'recheck')
    receipt['transition'] = dict(iso_sha256=pin, source_commit=revision, machine=machine,
                                 disk_sha256=digest(target))
    observed('Independent UPDSYS and prior RSTSYS disks completed IPL with the original data area and PF')


def verify(work, report, revision, pin):
    root = Path(work) / 'recovery'
    receipt = report['recovery']
    upgrade = receipt['transition']
    if (upgrade['iso_sha256'] != pin or not re.fullmatch('[0-9a-f]{64}', pin)
            or report['iso_sha256'] == pin or report['source_commit'] == revision
            or upgrade['source_commit'] != revision or not re.fullmatch('[0-9a-f]{40}', revision)
            or not re.fullmatch('[0-9a-f]{64}', upgrade['disk_sha256'])
            or upgrade['disk_sha256'] in (receipt['recovered_sha256'], receipt['original_sha256'])):
        raise ValueError('Unexpected upgrade source, medium or disk')
    ids = [receipt[k]['uuid'] for k in ('save', 'upgrade', 'restore', 'prepare', 'compare', 'recheck')]
    ids.extend((upgrade['machine'], receipt['machine']))
    if len({uuid.UUID(item) for item in ids}) != len(ids):
        raise ValueError('Use separate guests for each transfer and observation')
    before = receipt['prepare']['levels']
    sources = (dict(commands=103, database=7, upgrade=None), dict(commands=116, database=8, upgrade=None))
    after = dict(commands=int(command_schema()), database=8, upgrade='CONFIRMED')
    if (before not in sources or receipt['compare']['levels'] != before
            or receipt['compare']['digest'] != receipt['prepare']['digest']
            or receipt['recheck']['levels'] != after
            or application_evidence(root, receipt, 'recheck') != receipt['prepare']['digest']):
        raise ValueError('Incorrect catalog version or application drift after migration')
    for filename in ('upgrade.log', 'upgrade-boot.log', 'upgrade-reopen.log'):
        raw = (root / filename).read_bytes()
        if (hashlib.sha256(raw).hexdigest() != receipt['logs'][filename]
                or b'L400-TEST-FAILED' in raw or b'Kernel panic' in raw):
            raise ValueError('Altered upgrade evidence')
        text = raw.decode(errors='replace')
        if filename == 'upgrade.log':
            text = text.replace('\r', '')
            record = receipt['upgrade']
            if ('L400-IMAGE-FAIL' in text or text.count('L400-IMAGE-OK ') != 1
                    or 'PASS UPDSYS on an independent spare with pending IPL and prior SAVSYS intact' not in text.splitlines()
                    or json.loads(text.split('L400-IMAGE-OK ')[1].splitlines()[0]) != record
                    or record['phase'] != 'upgrade' or record['pin'] != receipt['save']['pin']
                    or record['metadata'] != receipt['save']['metadata']):
                raise ValueError('Upgrade used an unrelated SAVSYS')
        elif (not persistence_visible(text, report)
              or (report.get('catalog_pool_guid') and catalog_guid(text) != report['catalog_pool_guid'])):
            raise ValueError('Upgraded machine lacks original data or catalog identity')
