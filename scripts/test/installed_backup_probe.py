"""Application witness before and after a cold transfer to a separate VM."""
from contextlib import closing, nullcontext
import hashlib
import json
import os
from pathlib import Path
import pwd
import subprocess
import sys
import tempfile

from installed_order_probe import (BIN, CHECKS, Terminal, USERS, check, concurrent_orders,
                                   configure, enroll, runtime)
from order_report_probe import finish_close, plan_close, records, rows, snapshot
from installed_daily_probe import daily, inspect as inspect_daily
from installed_export_probe import export, retention, verify_copy

sys.path.insert(0, '/opt/l400/scripts/runtime')
import l400_installed_storage

ROOT = Path('/l400')
LIB = ROOT / 'RECFIX'
AREA = LIB / 'BALANCE'
OTHER = LIB / 'UNRELATED'
QUEUE = 'DTAQ(QGPL/RECFIFO)'
PROFILE = Path('/opt/l400/profile').read_text().strip()


def digest(data):
    return hashlib.sha256(data).hexdigest()


def inspect_file(path):
    info = path.stat()
    return dict(bytes=digest(path.read_bytes()), owner=[info.st_uid, info.st_gid, info.st_mode],
                attrs={name: digest(os.getxattr(path, name)) for name in os.listxattr(path)})


def cold_catalog():
    if PROFILE == 'artifact_profile=full':
        return l400_installed_storage.installed()
    return nullcontext()


def selective():
    with runtime(), closing(Terminal()) as admin:
        admin.call('CRTLIB', 'LIB(RECFIX)')
        admin.call('CRTDTAARA', 'DTAARA(RECFIX/BALANCE)', 'TYPE(*DEC)', 'LEN(18 2)', 'VALUE(9007199254740992.03)')
        admin.call('CRTDTAARA', 'DTAARA(RECFIX/UNRELATED)', 'TYPE(*CHAR)', 'LEN(8)', 'VALUE(RETAINED)')
        admin.call('GRTOBJAUT', 'OBJ(QSYS/RECFIX)', 'OBJTYPE(*LIB)', 'USER(OPERONE)', 'AUT(*USE)')
        admin.call('GRTOBJAUT', 'OBJ(RECFIX/BALANCE)', 'OBJTYPE(*DTAARA)', 'USER(OPERONE)', 'AUT(*USE)')
        admin.call('CRTDTAQ', QUEUE)
        admin.call('SNDDTAQ', QUEUE, 'MSG(RECOVERED)')
        receiver, = records(admin, 'L400JRNRCV', 'FILE(QGPL/RCSQL)', 'OP(CREATE)', 'RCV(SAVSYS)')
        check('sealed journal receiver captures the persisted record', int(receiver['ENTRIES']) >= 1)

    def tool(*args, succeeds=True):
        result = subprocess.run([BIN / 'l400-dtaara-backup', *args], capture_output=True, text=True,
                                timeout=40, umask=0o022)
        if (result.returncode == 0) != succeeds:
            raise AssertionError(f'Failed component expectation {args[0]} {result.stderr[-500:]}')
        if succeeds:
            return json.loads(result.stdout)

    with tempfile.TemporaryDirectory(dir='/run') as temporary:
        saved = Path(temporary) / 'selected.json'
        with cold_catalog():
            for directory in (ROOT, LIB, saved.parent):
                info = directory.stat()
                if info.st_uid or info.st_mode & 0o7777 != 0o700:
                    raise RuntimeError(f'Unexpected catalog or archive permissions {directory} {oct(info.st_mode)}')
            original = inspect_file(AREA)
            other = inspect_file(OTHER)
            summary = tool('capture', '--root', ROOT, '--area', 'RECFIX/BALANCE', '--output', saved)
            pin = summary['sha256']
            check('typed area backup passed a separate verification',
                  tool('verify', '--input', saved, '--sha256', pin) == summary)
        with runtime(), closing(Terminal()) as admin:
            admin.call('DLTOBJ', 'OBJ(RECFIX/BALANCE)', 'CONFIRM(*YES)')
            admin.call('RTVDTAARA', 'DTAARA(RECFIX/BALANCE)', succeeds=False)
        with cold_catalog():
            bad = saved.with_name('damaged.json')
            bad.write_bytes(saved.read_bytes()[:-1] + b'?')
            bad.chmod(0o600)
            tool('restore', '--root', ROOT, '--input', bad, '--sha256', pin, succeeds=False)
            check('corruption rejects before publication and leaves the sibling untouched',
                  not os.path.lexists(AREA) and inspect_file(OTHER) == other)
            tool('restore', '--root', ROOT, '--input', saved, '--sha256', pin)
            tool('restore', '--root', ROOT, '--input', saved, '--sha256', pin, succeeds=False)
            check('restore replaces only missing data with original owner, permissions and attributes',
                  inspect_file(AREA) == original and inspect_file(OTHER) == other)


def prepare():
    enroll()
    selective()
    with runtime():
        configure()
        concurrent_orders()
        with closing(Terminal()) as admin, closing(Terminal()) as app:
            number = plan_close(admin, app, check, create=False)
    with runtime(), closing(Terminal()) as admin, closing(Terminal()) as app:
        finish_close(admin, app, number, check)
    with runtime():
        receipt = daily(Terminal, USERS[1], check)
        export(Terminal, USERS[1], check, receipt)


def inspect_reference():
    # The N06 witness measures an independent, fixed-size dataset. A09
    # separately runs the complete ORDAPP compiler, terminals and batch.
    with runtime(), closing(Terminal()) as admin:
        result = dict(accounts={user: pwd.getpwnam(user).pw_uid for user in USERS},
                      areas=[inspect_file(path) for path in (AREA, OTHER)],
                      fifo=records(admin, 'DSPDTAQ', QUEUE)[0]['COUNT'])
        receiver, = records(admin, 'L400JRNRCV', 'FILE(QGPL/RCSQL)', 'OP(LIST)')
        result['receiver'] = receiver
        result['journal'] = records(admin, 'L400DSPJRN', 'FILE(QGPL/RCSQL)', f"RCVID({receiver['RCVID']})")
        check('reference journal and queue match the committed witnesses',
              len(result['journal']) == int(receiver['ENTRIES']) > 0 and result['fifo'] == '1')
        with closing(Terminal(USERS[0])) as permitted, closing(Terminal(USERS[1])) as excluded:
            value = permitted.call('RTVDTAARA', 'DTAARA(RECFIX/BALANCE)')['message']
            excluded.call('RTVDTAARA', 'DTAARA(RECFIX/BALANCE)', succeeds=False)
            check('independent operator grants preserve the selectively restored decimal',
                  '9007199254740992.03' in value)
        return digest(json.dumps(result, sort_keys=True, separators=(',', ':')).encode())


def inspect_application(levels):
    with runtime(), closing(Terminal()) as admin, closing(Terminal()) as app:
        import l400_installed_database as db
        levels['commands'] = int(os.getxattr(ROOT / 'QSYS/CRTLIB', 'user.l400.cmd.schema'))
        levels['database'] = int(db.query('linux400', 'SELECT version FROM l400_catalog.version WHERE singleton'))
        result = snapshot(app)
        result['orders'] = rows(app, 'SELECT oid,cid,rev,state,net FROM ordapp.ordhdr ORDER BY oid')
        result['lines'] = rows(app, 'SELECT oid,sku,qty,price,amount FROM ordapp.ordline ORDER BY oid,sku')
        day, = records(admin, 'WRKSPLF', 'OUTQ(ORDAPP/DAYFILE)')
        result['daily'] = [day, inspect_daily(admin, day['NUMBER'])]
        result['retention'] = retention(admin, day['NUMBER'])
        result['export'] = verify_copy(app, day['NUMBER'], result['daily'][1])
        admin.call('DLTSPLF', f"SPLF({day['NUMBER']})", 'CONFIRM(*YES)', succeeds=False)
        result['closes'] = rows(app, 'SELECT oid,action,rev,net FROM ordapp.ordend ORDER BY oid')
        check('the same closed orders match both pages and the batch total after transfer',
              day['STATE'] == 'Ready' and day['NAME'] == 'DAYCLOSE'
              and not records(admin, 'WRKSPLF', 'OUTQ(ORDAPP/DAYOUT)')
              and result['closes'] == [['RCP01', 'CLOSE', '2', '0.70'], ['RCP02', 'CLOSE', '2', '0.50']])
        result['accounts'] = {user: pwd.getpwnam(user).pw_uid for user in USERS}
        result['receiver'] = records(admin, 'L400JRNRCV', 'FILE(QGPL/RCSQL)', 'OP(LIST)')
        receiver, = result['receiver']
        result['journal'] = records(admin, 'L400DSPJRN', 'FILE(QGPL/RCSQL)', f"RCVID({receiver['RCVID']})")
        result['areas'] = [inspect_file(path) for path in (AREA, OTHER)]
        result['fifo'] = records(admin, 'DSPDTAQ', QUEUE)[0]['COUNT']
        check('two original orders, one individual report, intact receiver and single queued effect',
              len(result['orders']) == len(result['lines']) == 2 and result['stock'] == [['88']]
              and len(result['ledger']) == len(result['outputs']) == len(result['terminal']) == 1
              and len(result['journal']) == int(receiver['ENTRIES']) > 0 and result['fifo'] == '1')
        with closing(Terminal(USERS[0])) as permitted, closing(Terminal(USERS[1])) as excluded:
            value = permitted.call('RTVDTAARA', 'DTAARA(RECFIX/BALANCE)')['message']
            excluded.call('RTVDTAARA', 'DTAARA(RECFIX/BALANCE)', succeeds=False)
            excluded.call('STRSQL', 'SELECT * FROM ordapp.stock', succeeds=False)
            excluded.call('DSPPFM', 'FILE(ORDAPP/STOCK)', succeeds=False)
            excluded.call('DSPSPLF', f"SPLF({day['NUMBER']})", succeeds=False)
            excluded.call('STRSQL', 'SELECT * FROM ordapp.daycopy', succeeds=False)
            check('selective restore retains exact decimal and two independent authority decisions',
                  '9007199254740992.03' in value and rows(permitted, 'SELECT qty FROM ordapp.stock WHERE sku=\'TAPE\'') == [['88']])
        return digest(json.dumps(result, sort_keys=True, separators=(',', ':')).encode())


def main():
    ticket, pool, phase = Path('/run/probe/environment').read_text().split()
    if (os.geteuid() != 0 or os.getppid() != 1 or phase not in ('prepare', 'compare', 'recheck')
            or Path('/sys/class/dmi/id/product_uuid').read_text().strip().lower() != ticket
            or 'rdinit=/probe/init' not in Path('/proc/cmdline').read_text().split()
            or set(os.listdir('/sys/class/net')) != {'lo'}
            or Path('/sys/class/block/vda/serial').read_text().strip() != 'orders' + ticket[:10]):
        raise RuntimeError('Expected the attached isolated test disk')
    if PROFILE == 'artifact_profile=full':
        if Path('/etc/l400/catalog.zfs').read_text().split()[2] != pool or ROOT.is_mount():
            raise RuntimeError('Unexpected catalog identity')
    elif PROFILE != 'artifact_profile=degraded' or pool != '-':
        raise RuntimeError('Expected a persistent installed profile')
    reference = 'l400.dr=reference' in Path('/proc/cmdline').read_text().split()
    if reference and (phase == 'recheck' or os.cpu_count() != 4
                      or int(Path('/sys/class/block/vda/size').read_text()) * 512 != 48 * 1024**3):
        raise RuntimeError('Expected the isolated recovery reference machine')
    if phase == 'prepare':
        if reference:
            enroll()
            selective()
        else:
            prepare()
    levels = {}
    if not reference:
        state = Path('/var/lib/l400/maintenance/upgrade.json')
        levels['upgrade'] = json.loads(state.read_bytes())['state']['phase'] if state.exists() else None
    data = inspect_reference() if reference else inspect_application(levels)
    result = dict(uuid=ticket, phase=phase, digest=data, checks=CHECKS)
    if not reference:
        result['levels'] = levels
    if reference:
        from installed_disaster_probe import dataset
        result['dataset'] = dataset(phase == 'prepare')
    print('L400-APP-OK ' + json.dumps(result))


if __name__ == '__main__':
    os.umask(0o077)
    main()
