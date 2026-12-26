"""Drive the installed terminal on private PTYs inside the disposable guest."""
from contextlib import contextmanager
import fcntl
import os
from pathlib import Path
import pty
import re
import struct
import subprocess
import termios
import time

from test_ci_iso_boot import BRAND, LEGACY_BRAND
from terminal_client import Screen
from order_report_probe import rows


@contextmanager
def console(user, width, height, credentials):
    master, slave = pty.openpty()
    try:
        fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack('HHHH', height, width, 0, 0))
        proc = subprocess.Popen(['/usr/local/bin/l400-session'], stdin=slave, stdout=slave, stderr=slave,
                                env=dict(PATH='/usr/local/bin:/opt/l400/bin:/usr/bin:/bin', TERM='xterm',
                                         HOME='/', USER=user, LOGNAME=user),
                                start_new_session=True, **credentials(user))
        try:
            yield Screen(proc, master)
        finally:
            if proc.poll() is None:
                proc.kill()
            proc.wait(timeout=5)
    finally:
        os.close(master)
        os.close(slave)


def order_menu(base_version):
    # The upgrade exercise creates orders on the previous installation before SAVSYS.
    brand = LEGACY_BRAND if base_version == '0.2.0' else BRAND
    return f'{brand} Main Menu'


def select_orders(screen, user, width):
    menu = order_menu(Path('/opt/l400/base-version').read_text(encoding='ascii').strip())
    data = screen.see('operator sign on', lambda s: menu in s and user.upper() + '/QGPL ' in s)
    status, = [line for line in data.splitlines() if user.upper() + '/QGPL ' in line]
    job = re.search(r'/QGPL ([a-f0-9]{8})\b', status)
    if not job or len(status) != width:
        raise AssertionError(f'Unexpected terminal session {status!r}')
    screen.send(b'GO ORDAPP\r')
    screen.see('order menu', lambda s: 'Work with Orders' in s and 'Enter a new order' in s
               and 'Install the sample' not in s)
    return job.group(1)


def new_order(screen, wide):
    screen.send(b'1\r')
    text = screen.see('order subfile', lambda s: 'Enter=Review' in s and 'Reference tape' in s)
    line, = [line for line in text.splitlines() if 'Reference tape' in line]
    if 'TAPE' not in line or '0.10' not in line or '100' not in line or ('0.10' in line[76:]) != wide:
        raise AssertionError(f'Wrong subfile layout {line!r}')


def review(screen, oid, cid, qty, net):
    screen.send(f'{oid}\t{cid}\t\x1b[B{qty}\r'.encode('ascii'))
    screen.see('RPG review', lambda s: 'Review order' in s and oid in s and cid in s
               and 'TAPE' in s and 'Total' in s and s.count(net) >= 2 and 'Enter=Save' in s)


def check_changes(screen, owner, check):
    new_order(screen, False)
    screen.send(b'\x1bOP')
    screen.see('help', lambda s: 'Enter a unique order' in s)
    screen.send(b'\r')
    screen.see('dismiss help', lambda s: 'Enter=Review' in s and 'Enter a unique order' not in s)
    screen.send(b'BAD1\tC1\t\x1b[B101\r')
    screen.see('stock error', lambda s: 'Quantity exceeds' in s)
    screen.send(b'\r\x1b[24~')
    screen.see('cancel invalid input', lambda s: 'Order cancelled.' in s)
    new_order(screen, False)
    review(screen, 'CANCEL', 'C1', 2, '0.20')
    screen.send(b'\x1b[24~')
    screen.see('cancel review', lambda s: 'Order cancelled.' in s)
    new_order(screen, False)
    review(screen, 'STALE', 'C1', 2, '0.20')
    owner.call('STRSQL', "UPDATE ordapp.articles SET price=0.12 WHERE sku='TAPE'")
    screen.send(b'Y\r')
    screen.see('stale price refused', lambda s: 'Check order STALE' in s)
    owner.call('STRSQL', "UPDATE ordapp.articles SET price=0.10 WHERE sku='TAPE'")
    check('DDS help, invalid quantity, cancel and changed quote leave all data intact',
          not rows(owner, 'SELECT oid FROM ordapp.ordhdr')
          and not rows(owner, 'SELECT oid FROM ordapp.ordline')
          and not rows(owner, 'SELECT oid FROM ordapp.ordmove')
          and rows(owner, "SELECT qty FROM ordapp.stock WHERE sku='TAPE'") == [['100']])


def waiting_jobs():
    inspect = ("SELECT right(usename,32) FROM pg_stat_activity WHERE datname=current_database() "
               "AND wait_event_type='Lock' AND cardinality(pg_blocking_pids(pid)) > 0 ORDER BY 1")
    return subprocess.check_output(['/usr/libexec/postgresql19/psql', '-XqAt', '-h', '/run/l400/pg',
                                    '-U', 'postgres', '-d', 'linux400', '-v', 'ON_ERROR_STOP=1', '-c', inspect],
                                   timeout=4, text=True).splitlines()


def submit_pair(users, credentials, owner, check):
    with (console(users[0], 80, 24, credentials) as one,
          console(users[1], 132, 27, credentials) as two):
        jobs = [select_orders(one, users[0], 80), select_orders(two, users[1], 132)]
        check_changes(one, owner, check)
        new_order(one, False)
        new_order(two, True)
        review(one, 'RCP01', 'C1', 7, '0.70')
        review(two, 'RCP02', 'C2', 5, '0.50')
        owner.call('STRCMTCTL')
        try:
            owner.call('STRSQL', "UPDATE ordapp.stock SET qty=qty WHERE sku='TAPE'")
            for screen in (one, two):
                screen.send(b'Y\r')
            end = time.monotonic() + 20
            while True:
                waiting = waiting_jobs()
                if len(waiting) >= 2 or time.monotonic() > end:
                    break
                time.sleep(.05)
            check('both DDS jobs are waiting on PostgreSQL locks, neither header is committed',
                  len(set(jobs)) == 2 and sorted(jobs) == [job[:8] for job in waiting]
                  and all(re.fullmatch('[0-9a-f]{32}', job) for job in waiting)
                  and not rows(owner, 'SELECT oid FROM ordapp.ordhdr'))
        finally:
            owner.call('ROLLBACK')
        for screen, user, job, receipt in zip((one, two), users, jobs,
                                              ('Order RCP01 saved. Net 0.70', 'Order RCP02 saved. Net 0.50')):
            screen.see('order confirmation', lambda s: receipt in s and user.upper() + '/QGPL ' + job in s)
            screen.send(b'SIGNOFF\r')
            if screen.proc.wait(timeout=10) != 0:
                raise AssertionError('Terminal did not close on signoff')
        check('80x24 and 132x27 retain separate operator jobs through DDS, RPG and CL/C confirmation', True)
