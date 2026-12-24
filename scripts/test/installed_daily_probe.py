"""GnuCOBOL and typed PRTF batch on orders closed in the installed catalog."""
from contextlib import closing
import hashlib
import re

from order_report_probe import records, rows, wait_job

OUTQ = "OUTQ(ORDAPP/DAYOUT)"


def submit(owner, key="DAILY01", expected="Completed"):
    response = owner.call("SBMJOB", f"CMD(CALL PGM(ORDAPP/DAYRUN) PARM({key}))",
                          "JOB(DAYCLOSE)", "JOBQ(QBATCH)")
    number = response["message"].split()[1]
    if not number.isdecimal() or int(number) < 1:
        raise AssertionError("Missing daily job number")
    wait_job(owner, number, state=expected)
    return number


def inspect(operator, number):
    report, = records(operator, "DSPSPLF", f"SPLF({number})")
    text = report["CONTENT"]
    pages = text.split("\f\n")
    if (report["SHA256"] != hashlib.sha256(text.encode()).hexdigest() or len(pages) != 2
            or sum(p.count("TOTAL CLOSED") for p in pages) != 1):
        raise AssertionError(f"Missing page or changed report {text!r}")
    for index, (page, oid, cid, net) in enumerate(zip(pages, ["RCP01", "RCP02"], ["C1", "C2"],
                                                     ["0.70", "0.50"], strict=True), 1):
        lines = page.splitlines()
        if (len(lines) != 5 or "ORDAPP / CLOSED ORDERS" not in lines[0]
                or not re.search(rf"Page\s+0*{index}$", lines[0])
                or lines[1].split() != ["Order", "Customer", "Lines", "Net"]
                or lines[2].split() != [oid, cid, "1", net]
                or lines[3].split() != ["Revision", "2"]
                or lines[4].split() != ([] if index == 1 else ["TOTAL", "CLOSED", "1.20"])):
            raise AssertionError(f"Unexpected PRTF layout {page!r}")
    return report


def daily(terminal, other, check):
    with closing(terminal()) as owner, closing(terminal()) as app:
        app.call("CALL", "PGM(ORDAPP/ENDRUN)", "PARM(CLOSE RCP02 1)")
        check("closed orders match one SQL snapshot", rows(app,
              "SELECT oid,rev,state,net FROM ordapp.ordhdr ORDER BY oid") ==
              [["RCP01", "2", "CLOSED", "0.70"], ["RCP02", "2", "CLOSED", "0.50"]])
        app.call("STRCMTCTL")
        try:
            app.call("L400DSPPRT", "PRTF(ORDAPP/DAYPRT)", succeeds=False)
            app.call("CALL", "PGM(ORDAPP/DAYRUN)", "PARM(UNCONF)", succeeds=False)
        finally:
            app.call("ROLLBACK")
        check("cataloged printer rejects an open unit without taking ownership",
              not records(owner, "WRKSPLF", OUTQ))
        # In this disposable installation, make the last detail disagree with
        # its header. An invalid last row must not publish the first page.
        app.call("STRSQL", "UPDATE ordapp.ordline SET amount=0.51 WHERE oid='RCP02'")
        try:
            submit(owner, "DAMAGED", "Failed")
            check("inconsistent detail rejects the whole batch before admission",
                  not records(owner, "WRKSPLF", OUTQ))
        finally:
            app.call("STRSQL", "UPDATE ordapp.ordline SET amount=0.50 WHERE oid='RCP02'")
        number = submit(owner)
        file, = records(owner, "WRKSPLF", OUTQ)
        receipt = file["NUMBER"]
        report = inspect(owner, receipt)
        check("GnuCOBOL batch, PRTF pages and aggregate agree with the original two orders",
              file["NAME"] == "DAYCLOSE" and file["JOB"] == number)
        repeated = submit(owner)
        check("report retry retains the first spooled file and job",
              number != repeated and records(owner, "WRKSPLF", OUTQ) == [file])
        with closing(terminal(other)) as excluded:
            excluded.call("L400DSPPRT", "PRTF(ORDAPP/DAYPRT)", succeeds=False)
            excluded.call("DSPSPLF", f"SPLF({receipt})", succeeds=False)
            excluded.call("RLSSPOOL", f"SPLF({receipt})", succeeds=False)
            excluded.call("CALL", "PGM(ORDAPP/DAYRUN)", "PARM(DENIED)", succeeds=False)
            check("other user cannot access the printer, producer or report", True)
        spec = f"SPLF({receipt})"
        owner.call("RLSSPOOL", spec)
        owner.call("HLDSPOOL", spec)
        owner.call("CRTOUTQ", "OUTQ(ORDAPP/DAYFILE)")
        owner.call("CHGSPLFA", spec, "OUTQ(ORDAPP/DAYFILE)")
        moved, = records(owner, "WRKSPLF", "OUTQ(ORDAPP/DAYFILE)")
        check("held report changes queue without changing its identity or data",
              moved["STATE"] == "Held" and moved["NUMBER"] == receipt and moved["JOB"] == number
              and inspect(owner, receipt)["CONTENT"] == report["CONTENT"]
              and not records(owner, "WRKSPLF", OUTQ))
        owner.call("RLSSPOOL", spec)
        check("released report remains readable in the destination", inspect(owner, receipt)["STATE"] == "Ready")
        submit(owner, expected="Failed")
        check("a moved report cannot be reissued under its original key",
              not records(owner, "WRKSPLF", OUTQ)
              and records(owner, "WRKSPLF", "OUTQ(ORDAPP/DAYFILE)") == [dict(moved, STATE="Ready")])
        return receipt
