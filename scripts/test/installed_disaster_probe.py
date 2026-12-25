"""Materialize and re-read N06 PF data through the isolated installed runtime."""
from contextlib import closing
from itertools import chain
import hashlib
import os
from pathlib import Path
import re
import shutil
import subprocess
import time

from installed_order_probe import runtime, SOCKET
from order_report_probe import rows
from test_runtime_database import Session, UnexpectedResponse

PAYLOAD = 65536
COUNT = 10 * 1024**3 // PAYLOAD
# Bound one transaction and its journal to 2 MiB of user data. A timeout
# with unknown effects aborts the attempt, there is no blind replay.
WRITE_ROWS = 32
READ_ROWS = 64


def ranges(limit):
    for start in range(1, COUNT + 1, limit):
        yield start, min(COUNT, start + limit - 1)


def statement(start, end):
    return ("INSERT INTO qgpl.drfiles (k,payload) SELECT i, "
            "(SELECT string_agg(repeat(encode(sha512(convert_to(i::text||':'||j::text,'UTF8')), 'hex'),2), "
            "'' ORDER BY j) FROM generate_series(1,256) AS j) "
            f"FROM generate_series({start},{end}) AS i")


# Materialize just the key, length and verdict before DISTINCT. Sorting the
# expanded JSON images would require another copy of the 10 GiB dataset.
JOURNAL_SQL = f"""BEGIN READ ONLY;
    SET LOCAL temp_file_limit = '64MB';
    WITH inspected AS MATERIALIZED (
        SELECT image.k, octet_length(image.payload) AS bytes,
               (j.operation IS DISTINCT FROM 'INSERT' OR j.before_image IS NOT NULL
                OR j.member IS DISTINCT FROM 'PF_MEMBER'
                OR image._member IS DISTINCT FROM j.member OR image._rrn IS DISTINCT FROM j.rrn
                OR octet_length(image.payload) IS DISTINCT FROM {PAYLOAD}
                OR (SELECT f.rrn = j.rrn AND f.payload COLLATE "C" = image.payload
                    FROM qgpl.drfiles f WHERE f.k = image.k) IS NOT TRUE) AS invalid
        FROM l400_catalog.journal j
        LEFT JOIN LATERAL jsonb_to_record(j.after_image)
            AS image(_member text, _rrn bigint, k int, payload text) ON true
        WHERE j.object_id = (SELECT id FROM l400_catalog.objects
                              WHERE library='QGPL' AND name='DRFILES' AND scope='')
    )
    SELECT count(*), coalesce(sum(bytes), 0), count(DISTINCT k),
           count(*) FILTER (WHERE invalid), pg_database_size(current_database())
    FROM inspected;
    COMMIT;"""


def check_journal(result, records):
    count, size, keys, errors, database = map(int, result.split("|"))
    if (count, size, keys, errors) != (records, records * PAYLOAD, records, 0):
        raise RuntimeError(f"Unexpected journal inventory {result}")
    return count, database


def inspect_journal():
    result = subprocess.check_output([
        '/usr/libexec/postgresql19/psql', '-XqAt', '-h', '/run/l400/pg',
        '-U', 'postgres', '-d', 'linux400', '-v', 'ON_ERROR_STOP=1', '-c', JOURNAL_SQL
    ], timeout=1800, text=True).strip()
    return check_journal(result, COUNT)


def observe_write(job_id, start, end):
    """Read back the isolated fixture only after its original SQL role is gone."""
    if (not re.fullmatch('[0-9a-f]{32}', job_id)
            or not 1 <= start <= end <= COUNT or end - start >= WRITE_ROWS):
        raise ValueError("Invalid N06 observation boundary")
    psql = ['/usr/libexec/postgresql19/psql', '-XqAt', '-h', '/run/l400/pg',
            '-U', 'postgres', '-d', 'linux400', '-v', 'ON_ERROR_STOP=1', '-c']

    def query(sql):
        return subprocess.check_output([*psql, sql], timeout=120, text=True).strip()

    # The job may leave a retained role. Wait for its actual backend and
    # any prepared transaction to disappear. This newly created fixture has
    # one writer. The authenticated job has been closed by the caller.
    released = f"""SELECT NOT EXISTS (
        SELECT FROM pg_prepared_xacts p JOIN pg_database d ON d.datname=p.database
        WHERE p.database=current_database() AND p.owner='l400_'||d.oid::text||'_j_{job_id}') AND NOT EXISTS (
        SELECT FROM pg_stat_activity a WHERE a.datname=current_database()
          AND a.usename='l400_'||a.datid::text||'_j_{job_id}')"""
    for attempt in range(12):
        if query(released) == 't':
            break
        if attempt < 11:
            time.sleep(1)
    else:
        raise RuntimeError("Original SQL job still present after timeout")

    expected = statement(start, end).removeprefix("INSERT INTO qgpl.drfiles (k,payload) ")
    result = query(f"""BEGIN ISOLATION LEVEL REPEATABLE READ READ ONLY;
        SET LOCAL statement_timeout='90s';
        WITH obj AS (SELECT id FROM l400_catalog.objects
                       WHERE scope='' AND library='QGPL' AND name='DRFILES'),
             expected(k, payload) AS ({expected}),
             recent AS MATERIALIZED (
               SELECT operation,before_image,after_image FROM l400_catalog.journal
               WHERE object_id=(SELECT id FROM obj) ORDER BY sequence DESC LIMIT {end-start+1}),
             observed AS (SELECT image.k,image.payload FROM recent
               CROSS JOIN LATERAL jsonb_to_record(after_image) AS image(k int,payload text)
               WHERE operation='INSERT' AND before_image IS NULL)
        SELECT (SELECT count(*) FROM obj),count(*),COALESCE(min(k),0),COALESCE(max(k),0),
            (SELECT count(*) FROM l400_catalog.journal WHERE object_id=(SELECT id FROM obj)),
            (SELECT count(*) FROM expected e JOIN qgpl.drfiles f USING (k) WHERE e.payload=f.payload),
            (SELECT count(DISTINCT e.k) FROM expected e JOIN observed j USING (k) WHERE e.payload=j.payload)
        FROM qgpl.drfiles;
        COMMIT;""")
    return tuple(map(int, result.split('|')))


def confirmed_write(job_id, start, end):
    evidence = observe_write(job_id, start, end)
    size = end - start + 1
    if evidence == (1, end, 1, end, end, size, size):
        print("N06 CONFIRMED", start, end, "PF AND JOURNAL", flush=True)
        return True
    if evidence == (1, start-1, int(start > 1), start-1, start-1, 0, 0):
        print("N06 ABSENT", start, end, "PF AND JOURNAL", flush=True)
        return False
    raise RuntimeError(f"Unknown N06 write outcome for {start}..{end} {evidence}")


def write_timeout(error):
    reply = error.response
    message = reply.get("message", "")
    return (reply.get("code") == "CPF0001"
            and (message.startswith("SQLSTATE unknown (Transport/Unknown): Database request timed out.")
                 or (message.startswith("SQLSTATE 57014") and "statement timeout" in message)))


def apply_ranges(limit, operation, *, reconcile_writes=False):
    # Each request is its own transaction. Rotate only at confirmed
    # boundaries so one bulk load never exhausts a terminal's durable log.
    batches = iter(ranges(limit))
    current = next(batches, None)
    incidents = 0
    while current is not None:
        with closing(Session(SOCKET)) as job:
            job.socket.settimeout(120)
            for _ in range(128):
                try:
                    operation(job, *current)
                except UnexpectedResponse as error:
                    if not reconcile_writes or not write_timeout(error) or incidents >= 3:
                        raise
                    interrupted = job.info["job_id"]
                    incidents += 1
                    break
                current = next(batches, None)
                if current is None:
                    return
            else:
                continue
        # Never reissue an uncertain statement. If both stores independently
        # prove absence, finish smaller ranges from a new authenticated job.
        start, end = current
        if confirmed_write(interrupted, start, end):
            current = next(batches, None)
        else:
            if start == end:
                raise RuntimeError("N06 single-row timeout")
            middle = (start + end) // 2
            batches = chain([(middle + 1, end)], batches)
            current = (start, middle)


def scan():
    # Check the ordered digest of every byte on both systems, in bounded
    # requests. The unique PF index and validated endpoints cover every key.
    digest = hashlib.sha256()

    def inspect(job, start, end):
        statement = ("SELECT min(k), max(k), count(*), min(octet_length(payload)), max(octet_length(payload)),"
                     " encode(sha256(convert_to(string_agg(encode(sha256(convert_to(payload,'UTF8')), 'hex'), "
                     f"'' ORDER BY k),'UTF8')),'hex') FROM qgpl.drfiles WHERE k BETWEEN {start} AND {end}")
        row, = rows(job, statement)
        if (list(map(int, row[:5])) != [start, end, end-start+1, PAYLOAD, PAYLOAD]
                or not re.fullmatch('[a-f0-9]{64}', row[5])):
            raise RuntimeError(f"Incomplete PF batch {start}..{end}")
        digest.update(bytes.fromhex(row[5]))
        if end % 16384 == 0:
            print("N06 READ", end * PAYLOAD, flush=True)

    apply_ranges(READ_ROWS, inspect)
    with closing(Session(SOCKET)) as job:
        if rows(job, "SELECT count(*) FROM qgpl.drfiles") != [[str(COUNT)]]:
            raise RuntimeError("Unexpected PF record count")
    return digest.hexdigest()


def check_volume(usage):
    # Reject stale fixed-size (6 GiB) installers before writing any reference PF.
    if usage.total < 20 * 1024**3 or usage.free < 16 * 1024**3:
        raise RuntimeError(f"Insufficient reference volume before preparation {usage}")
    print("N06 DATA VOLUME", usage.total, "AVAILABLE", usage.free, flush=True)


def materialize(prepare):
    if prepare:
        check_volume(shutil.disk_usage("/var/lib/l400"))
        with closing(Session(SOCKET)) as job:
            job.call("CRTPF", "FILE(QGPL/DRFILES)", f"FIELDS(K:INT,PAYLOAD:CHAR:{PAYLOAD})",
                     "KEY(K)", "UNIQUE(*YES)")
            job.call("CRTPF", "FILE(QGPL/DRLAST)", "FIELDS(K:INT,STAMP:CHAR:20,SHA:CHAR:64)",
                     "KEY(K)", "UNIQUE(*YES)")

        def insert(job, start, end):
            if shutil.disk_usage("/var/lib/l400").free < 1024**3:
                raise RuntimeError("Insufficient guest space for the recovery dataset")
            job.call("STRSQL", statement(start, end))
            if end % 8192 == 0:
                print("N06 WRITE", end * PAYLOAD, "AVAILABLE", shutil.disk_usage("/var/lib/l400").free, flush=True)

        apply_ranges(WRITE_ROWS, insert, reconcile_writes=True)
    return scan()


def dataset(prepare):
    with runtime():
        checksum = materialize(prepare)
        # The independent journal scan may exceed the idle timeout. Open a
        # fresh authenticated job after it for the last committed marker.
        print("N06 JOURNAL", COUNT, flush=True)
        journal, database = inspect_journal()
        with closing(Session(SOCKET)) as job:
            if prepare:
                job.call("STRCMTCTL")
                job.call("STRSQL", "INSERT INTO qgpl.drlast(k,stamp,sha) VALUES (1, "
                         f"(extract(epoch FROM clock_timestamp())*1000000)::bigint::text, '{checksum}')")
                job.call("COMMIT")
            row, = rows(job, "SELECT k,stamp,sha FROM qgpl.drlast")
            if row[0] != "1" or row[2] != checksum or not row[1].strip().isdecimal():
                raise RuntimeError("Missing last committed marker")
            return dict(records=COUNT, bytes=COUNT*PAYLOAD, sha256=checksum, last_us=int(row[1]),
                        database_bytes=database, journal=journal, cpu=os.cpu_count(),
                        memory_kib=int(re.search(r'^MemTotal:\s+(\d+)', Path('/proc/meminfo').read_text(), re.M)[1]))
