"""Inject lock waits in disposable ORDAPP jobs, never in the production runner."""
from concurrent.futures import ThreadPoolExecutor
from contextlib import closing, contextmanager
import os
from pathlib import Path
import re
import select
import subprocess
import time
import uuid

from order_report_probe import rows

PSQL = ['/usr/libexec/postgresql19/psql', '-XqAt', '-h', '/run/l400/pg', '-U', 'postgres',
        '-d', 'linux400', '-v', 'ON_ERROR_STOP=1']


def query(sql):
    return subprocess.check_output([*PSQL, '-c', sql], timeout=5, text=True).splitlines()


def effects(session):
    result = [
        rows(session, f'SELECT * FROM ordapp.{name} ORDER BY rrn')
        for name in ('ordhdr', 'stock', 'ordmove', 'ordline')
    ]
    result.append(query("SELECT o.name,j.sequence,j.transaction_id,j.before_image,j.after_image "
                        "FROM l400_catalog.journal j JOIN l400_catalog.objects o ON o.id=j.object_id "
                        "WHERE o.library='ORDAPP' ORDER BY j.sequence"))
    return result


@contextmanager
def barrier(name, client):
    # SHARE permits SELECT FOR UPDATE, but conflicts with ROW EXCLUSIVE acquired
    # at the first INSERT, UPDATE or DELETE. No test triggers or catalog changes.
    if name not in {'ORDHDR', 'STOCK', 'ORDMOVE', 'ORDLINE'}:
        raise ValueError('Not a fixture file')
    # Open the job's original SQL facade (including role grants) before the
    # lock. Test the business write itself, not the setup of a new SQL role.
    backend, = rows(client, 'SELECT pg_backend_pid()')
    number, = query("SELECT id FROM l400_catalog.objects WHERE scope='' AND library='ORDAPP' "
                    f"AND name='{name}' AND attribute='PF'")
    if not re.fullmatch('[1-9][0-9]*', number):
        raise ValueError('Invalid test file number')
    with subprocess.Popen(PSQL, text=True, stdin=subprocess.PIPE, stdout=subprocess.PIPE) as proc:
        try:
            proc.stdin.write(f"BEGIN; SET LOCAL lock_timeout='3s'; LOCK TABLE l400_data.pf_{number} "
                             "IN SHARE MODE; SELECT pg_backend_pid();\n")
            proc.stdin.flush()
            if not select.select([proc.stdout], [], [], 5)[0]:
                raise TimeoutError('Test lock unavailable')
            pid = int(proc.stdout.readline())
            yield pid, int(backend[0])
        finally:
            if proc.poll() is None:
                proc.stdin.close()
                try:
                    proc.wait(timeout=4)
                except subprocess.TimeoutExpired:
                    proc.kill()
                    raise
            if proc.returncode:
                raise RuntimeError('Test lock failed')


def interruptions(terminal, operator, owner, check):
    if (os.getuid() or set(os.listdir('/sys/class/net')) != {'lo'} or not (
            os.environ.get('L400_DISPOSABLE') == 'installed-orders'
            or 'rdinit=/probe/init' in Path('/proc/cmdline').read_text().split())):
        raise RuntimeError('Only on the private installed test snapshot')
    before = effects(owner)
    with ThreadPoolExecutor(max_workers=1) as pool:
        for name, kind, existing in [('ORDHDR', 'insert', False), ('STOCK', 'update', False),
                                     ('ORDMOVE', 'insert', False), ('ORDLINE', 'delete', False),
                                     ('ORDHDR', 'update', True)]:
            change = 'RCP01 C1 1' if existing else 'FAIL01 C1 0'
            with closing(terminal(operator)) as client, barrier(name, client) as (holder, backend):
                job = uuid.UUID(client.info['job_id']).hex
                future = pool.submit(client.call, 'CALL', 'PGM(ORDAPP/ORDRUN)',
                                     f"PARM({change} 'NUT:2,TAPE:8')", succeeds=False)
                # The interactive CALL ceiling is 30 seconds. A loaded
                # installed guest may still be checking the caller's SQL
                # facade at 12 seconds. Keep time for the matched cancel.
                deadline = time.monotonic() + 27
                blocked = ("FROM pg_stat_activity WHERE datname=current_database() "
                           f"AND pid={backend} AND right(usename,32)='{job}' AND {holder}=ANY(pg_blocking_pids(pid)) "
                           "AND wait_event_type='Lock'")
                while True:
                    wait = query('SELECT lower(query) ' + blocked)
                    if wait or time.monotonic() > deadline or future.done():
                        break
                    time.sleep(.1)
                if len(wait) != 1 or kind not in wait[0] or 'ordapp.' + name.lower() not in wait[0]:
                    observed = query(f"SELECT pid,wait_event,pg_blocking_pids(pid),left(query,90) "
                                     f"FROM pg_stat_activity WHERE pid={backend} OR {holder}=ANY(pg_blocking_pids(pid))")
                    result = future.result()['message'][:180] if future.done() else 'pending'
                    raise AssertionError(f'Missing {kind} wait on {name} ({wait!r}, {observed!r}, {result})')
                # The actor, the database and the blocking PID must still match.
                # End just the test backend on the last write before COMMIT.
                action = 'pg_terminate_backend' if existing else 'pg_cancel_backend'
                if query(f'SELECT {action}(pid) ' + blocked) != ['t']:
                    raise AssertionError(f'Could not interrupt test {name}')
                future.result(timeout=15)
            check(f'{action} on {kind} {name} preserves headers, stock, movements, detail and journal',
                  effects(owner) == before)
