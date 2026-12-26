"""ORDAPP close-report observations shared by local and installed-system probes."""
import time

QUEUE = "OUTQ(ORDAPP/ORDOUT)"
EXPECTED = ("ORDER RCP01 REV 2 CUSTOMER C1\n"
            "ITEM TAPE QTY 7 PRICE 0.10 NET 0.70\n"
            "LINES 1 NET 0.70\n")


def records(session, command, *arguments):
    # WRKJOB also returns a second table with retention/resource detail.
    table = session.call(command, *arguments, structured=True)["tables"][0]
    return [dict(zip(table["columns"], row, strict=True)) for row in table["rows"]]


def rows(session, statement):
    return session.call("STRSQL", statement, structured=True)["tables"][0]["rows"]


def job(session, number):
    current, = records(session, "WRKJOB", f"JOB({number})")
    if current["NUMBER"] != number:
        raise AssertionError("Wrong job returned")
    return current


def wait_job(session, number, state="Completed", seconds=90):
    deadline = time.monotonic() + seconds
    while True:
        current = job(session, number)
        if current["STATE"] == state:
            return current
        if (current["STATE"] in {"Failed", "Cancelled", "Interrupted", "Ended", "Completed"}
                or time.monotonic() >= deadline):
            log = session.call("DSPJOBLOG", f"JOB({number})")["message"]
            raise AssertionError(f"Job {number}: expected {state}, observed {current}: {log[-2000:]}")
        time.sleep(.1)


def submit(session):
    message = session.call("SBMJOB", "CMD(CALL PGM(ORDAPP/ENDRUN) PARM(REPORT RCP01 1))",
                           "JOB(ORDPRINT)", "JOBQ(QBATCH)")["message"]
    number = message.split()[1]
    if not number.isdecimal() or int(number) < 1:
        raise AssertionError("No durable job number")
    return number


def plan_close(owner, app, check, create=True):
    if create:
        app.call("CALL", "PGM(ORDAPP/ORDRUN)", "PARM(RCP01 C1 0 'TAPE:7')")
    check("the confirmed detail has the original exact price",
          rows(app, "SELECT sku,qty,price,amount FROM ordapp.ordline WHERE oid='RCP01'") ==
          [["TAPE", "7", "0.10", "0.70"]])
    owner.call("HLDJOBQ", "JOBQ(QBATCH)")
    number = submit(owner)
    check("held queue retains the real close request with no report",
          job(owner, number)["STATE"] == "Queued" and not records(owner, "WRKSPLF", QUEUE))
    return number


def snapshot(session):
    return {
        "ledger": rows(session, "SELECT oid,rev,origin,queueid,payload,receipt FROM ordapp.ordprint ORDER BY oid"),
        "headers": rows(session, "SELECT oid,rev,state,net FROM ordapp.ordhdr WHERE oid='RCP01'"),
        "terminal": rows(session, "SELECT oid,action,base,rev,net FROM ordapp.ordend WHERE oid='RCP01'"),
        "stock": rows(session, "SELECT qty FROM ordapp.stock WHERE sku='TAPE'"),
        "moves": rows(session, "SELECT delta,balance FROM ordapp.ordmove WHERE oid='RCP01'"),
        "outputs": records(session, "WRKSPLF", QUEUE),
    }


def finish_close(owner, app, number, check):
    check("restart did not release the queue or run the close", job(owner, number)["STATE"] == "Queued"
          and not records(owner, "WRKSPLF", QUEUE))
    before = snapshot(app)
    queue, = records(owner, "DSPOUTQ", QUEUE)
    # An outdated binding and an open SQL transaction must never create output.
    owner.call("L400SPOOL", QUEUE, "OUTQID(wrong)", "KEY(stale)", "TEXT(ignored)", succeeds=False)
    app.call("STRCMTCTL")
    try:
        app.call("L400SPOOL", QUEUE, "KEY(pending)", "TEXT(ignored)", succeeds=False)
    finally:
        app.call("ROLLBACK")
    check("rejected output queue and uncommitted job leave no effects", snapshot(app) == before)
    owner.call("RLSJOBQ", "JOBQ(QBATCH)")
    completed = wait_job(owner, number)
    closed = snapshot(app)
    check("batch closed the same order without a second stock debit or movement",
          completed["DATABASE_CONTEXT"] == "POSTGRESQL" and
          closed["headers"] == [["RCP01", "2", "CLOSED", "0.70"]] and
          closed["terminal"] == [["RCP01", "CLOSE", "1", "2", "0.70"]] and
          closed["stock"] == before["stock"] and closed["moves"] == before["moves"])
    output, = closed["outputs"]
    receipt = output["NUMBER"]
    actor = f'{owner.info["uid"]}:{owner.info["profile"]}'
    check("one bound report, original job, original operator, exact lines and total",
          closed["ledger"] == [["RCP01","2",actor,queue["QUEUE_ID"],EXPECTED,receipt]]
          and output["JOB"] == number and output["NAME"] == "ORDCLOSE"
          and records(owner, "DSPSPLF", f"SPLF({receipt})")[0]["CONTENT"] == EXPECTED)
    # Inject the durable boundary after successful spool admission, before
    # recording the number. Reissue the same business request on a fresh job.
    app.call("STRSQL", "UPDATE ordapp.ordprint SET receipt='' WHERE oid='RCP01'")
    second = submit(owner)
    wait_job(owner, second)
    check("recovering a missing SQL receipt reuses the original spool and producer",
          second != number and snapshot(app) == closed)
    third = submit(owner)
    wait_job(owner, third)
    check("a confirmed retry does not replace the output or the close ledger",
          third not in [number, second] and snapshot(app) == closed)
    return closed
