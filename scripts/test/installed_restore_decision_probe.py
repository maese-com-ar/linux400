"""Exercise a deferred commit only in the disposable, networkless installation suites."""
from concurrent.futures import ThreadPoolExecutor
from contextlib import closing, contextmanager
import json
from pathlib import Path
import subprocess
import time

from order_report_probe import records, rows


LIB = "LIB(XACTLIB)"
AREA = "DTAARA(XACTLIB/CHECK)"
SAVE = "SAVF(XACTSAVE)"
CONFIRM = "CONFIRM(*YES)"
QUERY = "SELECT k FROM xactlib.valueset"
PENDING = Path("/l400/.restore-library")


def sql(statement):
    return subprocess.check_output([
        "/usr/libexec/postgresql19/psql", "-XqAtw", "-v", "ON_ERROR_STOP=1", "-h", "/run/l400/pg",
        "-U", "postgres", "-d", "linux400", "-c", statement
    ], text=True, timeout=20, stdin=subprocess.DEVNULL).strip()


@contextmanager
def deferred_commit(abort, sql=sql):
    # Only in the disposable test database. Exercise the actual PostgreSQL
    # decision after the service has sealed the new directory and its XID.
    action = "RAISE EXCEPTION 'synthetic rollback';" if abort else "PERFORM pg_sleep(4);"
    sql(f"""CREATE FUNCTION public.test_restore_vote() RETURNS trigger LANGUAGE plpgsql
             AS $$ BEGIN {action} RETURN NEW; END $$;
             CREATE CONSTRAINT TRIGGER test_restore_vote AFTER INSERT ON l400_catalog.object_audit
             DEFERRABLE INITIALLY DEFERRED FOR EACH ROW WHEN (NEW.operation = 'RSTLIB')
             EXECUTE FUNCTION public.test_restore_vote()""")
    try:
        yield
    finally:
        sql("""DROP TRIGGER test_restore_vote ON l400_catalog.object_audit;
               DROP FUNCTION public.test_restore_vote()""")


def state(pending=PENDING, sql=sql):
    tx = json.loads((pending / ".transaction").read_bytes().split(b"\n", 1)[1])["transaction"]
    if type(tx["xid"]) is not int:
        raise ValueError("Missing XID")
    return sql(f"SELECT pg_xact_status('{tx['xid']}'::xid8)")


def prepare(admin):
    admin.call("CRTLIB", LIB)
    admin.call("CRTPF", "FILE(XACTLIB/VALUESET)", "FIELDS(K:INT)", "KEY(K)")
    admin.call("STRSQL", "INSERT INTO xactlib.valueset(k) VALUES(456)")
    admin.call("CRTDTAARA", AREA, "TYPE(*DEC)", "LEN(12 2)", "VALUE(123.45)")
    saved, = records(admin, "SAVLIB", LIB, SAVE)
    admin.call("DLTOBJ", "OBJ(XACTLIB/VALUESET)", "OBJTYPE(*FILE)", CONFIRM)
    admin.call("DLTOBJ", "OBJ(XACTLIB/CHECK)", "OBJTYPE(*DTAARA)", CONFIRM)
    return f"SHA256({saved['SHA256']})"


def decisions(runtime, terminal, check):
    with runtime(), closing(terminal()) as admin:
        pin = prepare(admin)
        with deferred_commit(True):
            admin.call("RSTLIB", LIB, SAVE, pin, CONFIRM, succeeds=False)
        check("deferred SQL rollback retains the old generation and an aborted receipt",
              state() == "aborted" and not Path("/l400/XACTLIB/CHECK").exists())
    with runtime(), closing(terminal()) as admin:
        admin.call("STRSQL", QUERY, succeeds=False)
        admin.call("RTVDTAARA", AREA, succeeds=False)
        check("restart resolves the exact rollback without publishing any member", not PENDING.exists())
        with deferred_commit(False), ThreadPoolExecutor(max_workers=1) as executor:
            result = executor.submit(admin.call, "RSTLIB", LIB, SAVE, pin, CONFIRM, succeeds=False)
            deadline = time.monotonic() + 40
            while not PENDING.is_dir() and time.monotonic() < deadline and not result.done():
                time.sleep(0.02)
            # An unknown entry at finalization must retain the decision, even
            # with a positive commit. Only this test-owned entry is removed.
            marker = PENDING / ".synthetic-hold"
            with marker.open("xb") as stream:
                stream.write(b"test")
            result.result(timeout=30)
            admin.call("STRSQL", QUERY, succeeds=False)
            check("committed files remain inaccessible while publication is interrupted",
                  state() == "committed" and not Path("/l400/XACTLIB/CHECK").exists())
        if marker.read_bytes() != b"test":
            raise AssertionError("Unexpected hold marker")
        marker.unlink()
    for n in range(2):
        with runtime(), closing(terminal()) as admin:
            check(f"restart {n+1} retains exactly one generation of both stores",
                  not PENDING.exists() and rows(admin, QUERY) == [["456"]]
                  and admin.call("RTVDTAARA", AREA)["message"] == "123.45"
                  and sql("SELECT count(*) FROM l400_catalog.object_audit "
                          "WHERE operation='RSTLIB' AND after_object->>'library'='XACTLIB'") == "1")


if __name__ == "__main__":
    import installed_order_probe as probe
    probe.provision()
    decisions(probe.runtime, probe.Terminal, probe.check)
    print(json.dumps(dict(result="PASS", checks=probe.CHECKS)))
