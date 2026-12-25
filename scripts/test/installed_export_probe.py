"""Retention, authorized catalog export and transaction boundaries on real output."""
from contextlib import closing
import time

from installed_daily_probe import inspect
from order_report_probe import records, rows

TARGET = "TOFILE(ORDAPP/DAYCOPY)"
SCHEMA = "FIELDS(SPLF:CHAR:20,SHA256:CHAR:64,PAYLOAD:CHAR:65536)"
QUERY = "SELECT splf,sha256,payload FROM ordapp.daycopy ORDER BY splf"


def retention(operator, number):
    status, = records(operator, "DSPSPLF", f"SPLF({number})", "DETAIL(*RETENTION)")
    if status["NUMBER"] != number or status["PROTECTED"] != "*YES" or int(status["RETAIN_UNTIL_UTC"]) <= time.time():
        raise AssertionError("Preservation deadline missing or no longer enforced")
    return status


def verify_copy(operator, number, report):
    record = rows(operator, QUERY)
    if record != [[number, report["SHA256"], report["CONTENT"]]]:
        raise AssertionError("Expected one byte-exact export including padding and form feed")
    return record


def export(terminal, other, check, number):
    spec = f"SPLF({number})"
    with closing(terminal()) as owner, closing(terminal()) as app, closing(terminal(other)) as excluded:
        report = inspect(owner, number)
        created = int(time.time())
        status, = records(owner, "CHGSPLFA", spec, "RTNDAYS(7)")
        owner.call("CHGSPLFA", spec, "RTNDAYS(1)", succeeds=False)
        owner.call("DLTSPLF", spec, "CONFIRM(*YES)", succeeds=False)
        check("retention blocks early deletion and shortening without changing report data",
              retention(owner, number) == status and inspect(owner, number) == report
              and created <= int(status["RETAIN_UNTIL_UTC"]) - 7 * 86400 <= time.time())
        app.call("CRTPF", "FILE(ORDAPP/DAYCOPY)", SCHEMA, "KEY(SPLF)", "UNIQUE(*YES)")
        app.call("CRTPF", "FILE(ORDAPP/DAYBAD)", SCHEMA, "KEY(SPLF)")
        for invalid in ["TOFILE(ORDAPP/DAYBAD)", "TOFILE(ORDAPP/ORDPRINT)", "TOFILE(*LIBL/DAYCOPY)"]:
            app.call("CPYSPLF", spec, invalid, succeeds=False)
        check("export rejects an ambiguous target and a file without the unique number key",
              not rows(app, "SELECT * FROM ordapp.daybad"))
        excluded.call("DSPSPLF", spec, "DETAIL(*RETENTION)", succeeds=False)
        excluded.call("CHGSPLFA", spec, "RTNDAYS(30)", succeeds=False)
        excluded.call("CPYSPLF", spec, TARGET, succeeds=False)
        excluded.call("STRSQL", QUERY, succeeds=False)
        check("another user cannot read, extend retention or copy a private report",
              not rows(app, QUERY) and retention(owner, number) == status)
        with closing(terminal()) as observer:
            app.call("STRCMTCTL")
            app.call("CPYSPLF", spec, TARGET)
            app.call("HLDSPOOL", spec, succeeds=False)
            check("spool copy participates in the caller transaction",
                  verify_copy(app, number, report) and not rows(observer, QUERY)
                  and inspect(owner, number) == report)
            app.call("ROLLBACK")
            check("rollback leaves the queue intact and the target empty",
                  not rows(app, QUERY) and inspect(owner, number) == report)
            app.call("STRCMTCTL")
            app.call("CPYSPLF", spec, TARGET)
            app.call("COMMIT")
            app.call("HLDSPOOL", spec)
            check("an idle SQL job may hold its file without losing retention",
                  inspect(owner, number)["STATE"] == "Held" and retention(app, number) == status)
            app.call("RLSSPOOL", spec)
            app.call("CPYSPLF", spec, TARGET, succeeds=False)
            check("a committed PF export preserves exact pages and refuses duplicate copies",
                  verify_copy(observer, number, report) and inspect(owner, number) == report)
