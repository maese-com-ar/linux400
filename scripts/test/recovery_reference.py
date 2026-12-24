"""Host-side reconstruction of the 10 GiB N06 disaster exercise."""
import hashlib
import json
import os
import re
import time

GIB = 1024**3
ROWS = 163_840
SIZE = 10 * GIB
SYSTEM_GIB = 48
MEDIUM_GIB = 32


def configure(argv, private_dir=None):
    """Use four virtual CPUs and eight GiB on every reference boot."""
    if argv[argv.index('-accel') + 1] != 'kvm':
        raise ValueError('Reference recovery requires KVM')
    for flag, value in (('-smp', '4'), ('-m', '8192')):
        argv[argv.index(flag) + 1] = value
    if '-append' in argv:
        argv[argv.index('-append') + 1] += ' l400.dr=reference'
    # On small test hosts allow the kernel to reclaim guest pages without
    # changing global swap. QEMU creates an unlinked file in the private
    # directory. This option is only for disposable synthetic installations.
    if private_dir and os.environ.get('L400_TEST_FILE_RAM') == '1':
        if (not private_dir.is_dir() or private_dir.is_symlink() or ',' in str(private_dir)
                or private_dir.stat().st_mode & 0o077 or private_dir.stat().st_uid != os.geteuid()):
            raise ValueError('Expected a private test directory for the guest memory')
        # The PF, journal and WAL can exceed guest memory. Keep a single
        # filesystem page cache for those disks in the guest. Preserve disk
        # flushes and never apply this to the firmware or optical drive.
        for index, token in enumerate(argv[:-1]):
            if (token == '-drive' and argv[index + 1].startswith('if=none,id=')
                    and 'format=qcow2' in argv[index + 1].split(',')):
                if 'cache=' in argv[index + 1]:
                    raise ValueError('Unexpected test disk caching policy')
                argv[index + 1] += ',cache=none'
        argv[argv.index('-machine') + 1] += ',memory-backend=drmem'
        argv.extend(['-object', 'memory-backend-file,id=drmem,size=8G,share=on,dump=off,'
                     f'mem-path={private_dir}'])


def mark(logs, event, source):
    """Flush each host observation before continuing to the next phase."""
    item = dict(event=event, monotonic_ns=time.monotonic_ns(), wall_us=time.time_ns() // 1000,
                source_exists=source.exists())
    path = logs / 'timing.log'
    with path.open('x' if event == 'saving' else 'a', encoding='ascii') as stream:
        stream.write(json.dumps(item, sort_keys=True) + '\n')
        stream.flush()
        os.fsync(stream.fileno())


def assessment(results, events):
    before, after = (results[name]['dataset'] for name in ('prepare', 'compare'))
    for row in (before, after):
        if (set(row) != {'records', 'bytes', 'sha256', 'journal', 'last_us', 'database_bytes', 'cpu', 'memory_kib'}
                or not re.fullmatch('[0-9a-f]{64}', row['sha256'])
                or any(type(value) is not int or value <= 0 for k, value in row.items() if k != 'sha256')
                or row['records'] != ROWS or row['journal'] != ROWS or row['bytes'] != SIZE
                or row['cpu'] != 4 or not 7 * 1024**2 <= row['memory_kib'] <= 8 * 1024**2):
            raise ValueError('Incomplete 10 GiB data, journal or reference machine')
    if (any(before[key] != after[key] for key in ('sha256', 'records', 'bytes', 'journal', 'last_us'))
            or any(results[name]['metadata']['disk_bytes'] != SYSTEM_GIB * GIB for name in ('save', 'restore'))
            or results['prepare']['uuid'] == results['compare']['uuid']):
        raise ValueError('Changed application data, journal or recovery machine')
    if ([item['event'] for item in events] != ['saving', 'loss', 'verified']
            or any(type(item['source_exists']) is not bool for item in events)
            or [item['source_exists'] for item in events] != [True, False, False]
            or any(type(item[key]) is not int or item[key] <= 0
                   for item in events for key in ('monotonic_ns', 'wall_us'))):
        raise ValueError('Missing or reordered media loss evidence')
    start, loss, end = events
    for a, b in ((start, loss), (loss, end)):
        elapsed = b['monotonic_ns'] - a['monotonic_ns']
        wall = (b['wall_us'] - a['wall_us']) * 1000
        if min(elapsed, wall) <= 0 or abs(elapsed - wall) > 2 * 10**9:
            raise ValueError('Host clocks diverged during recovery')
    rpo = loss['wall_us'] - before['last_us']
    rto = end['monotonic_ns'] - loss['monotonic_ns']
    if not before['last_us'] <= start['wall_us'] or not 0 <= rpo <= 900_000_000:
        raise ValueError(f'Last recovered commit outside the 15 minute budget ({rpo} us)')
    if rto > 3600 * 10**9:
        raise ValueError(f'Recovery outside the 60 minute budget ({rto} ns)')
    return dict(rpo_us=rpo, rto_ns=rto, save_ns=loss['monotonic_ns'] - start['monotonic_ns'],
                bytes=before['bytes'], journal=before['journal'], sha256=before['sha256'])


def verify(logs, results):
    raw = (logs / 'timing.log').read_bytes()
    calculated = assessment(results, [json.loads(line) for line in raw.splitlines()])
    if (hashlib.sha256(raw).hexdigest() != results['logs']['timing.log']
            or results['reference'] != calculated):
        raise ValueError('Changed clock log or recovery metrics')
