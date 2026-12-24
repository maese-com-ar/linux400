"""Materialize and re-read N06 PF data through the isolated installed runtime."""
from contextlib import closing
import hashlib
import os
from pathlib import Path
import re
import shutil
import subprocess

from installed_order_probe import runtime, SOCKET
from order_report_probe import rows
from test_runtime_database import Session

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


def inspect_journal():
    # Use a read-only independent observation to verify every journal after
    # image and the underlying physical footprint, not just the view count.
    sql = """BEGIN READ ONLY;
        SELECT count(*), sum(octet_length(image.payload)), count(DISTINCT image.k),
               count(*) FILTER (WHERE j.operation <> 'INSERT' OR j.before_image IS NOT NULL
                            OR f.k IS NULL OR image.payload IS DISTINCT FROM f.payload),
               pg_database_size(current_database())
        FROM l400_catalog.journal j
        JOIN l400_catalog.objects o ON o.id=j.object_id
        LEFT JOIN LATERAL jsonb_to_record(j.after_image) AS image(k int, payload text) ON true
        LEFT JOIN qgpl.drfiles f ON f.k=image.k
        WHERE o.library='QGPL' AND o.name='DRFILES' AND o.scope='';
        COMMIT;"""
    result = subprocess.check_output([
        '/usr/libexec/postgresql19/psql', '-XqAt', '-h', '/run/l400/pg',
        '-U', 'postgres', '-d', 'linux400', '-v', 'ON_ERROR_STOP=1', '-c', sql
    ], timeout=1800, text=True).strip()
    count, size, keys, errors, database = map(int, result.split("|"))
    if (count, size, keys, errors) != (COUNT, COUNT * PAYLOAD, COUNT, 0):
        raise RuntimeError(f"Unexpected journal inventory {result}")
    return count, database


def apply_ranges(limit, operation):
    # Each request is its own transaction. Rotate only at confirmed
    # boundaries so one bulk load never exhausts a terminal's durable log.
    batches = iter(ranges(limit))
    while (first := next(batches, None)) is not None:
        with closing(Session(SOCKET)) as job:
            job.socket.settimeout(120)
            operation(job, *first)
            for _ in range(127):
                pair = next(batches, None)
                if pair is None:
                    return
                operation(job, *pair)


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

        apply_ranges(WRITE_ROWS, insert)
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
