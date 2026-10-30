"""Targeted current-UID PG/PF/SQL/CL CALL vectors; not complete G06 or crash tests.

The caller owns the disposable SCRAM fixture, lifecycle, budgets and redaction.
This module only uses the existing authenticated Session API.
The classic ELF producer is rejected by bound resource CALL. The explicit
integrated preflight requires a runtime qualified with CLJOB1/L400CTX(*JOB).
Full PG/CALL assertions remain unqualified until a newly approved live window.
"""

CL_SOURCE = """PGM
RUNSQL SQL('UPDATE qgpl.g06data SET amount=amount+0.01 WHERE id=1')
SNDPGMMSG MSG('G06CALL')
ENDPGM
"""


def prepare_cl(first, check, *, integrated=False):
    """Publish own source on a fresh job before any data/SQL facade is parked."""
    first.call("CRTSRCPF", "FILE(QGPL/G06SRC)")
    first.call("ADDPFM", "FILE(QGPL/G06SRC)", "MBR(G06CALL)", "SRCTYPE(CLP)")
    document = first.call("L400SRC", "OP(READ)", "FILE(QGPL/G06SRC)", "MBR(G06CALL)", structured=True)
    revision = document["tables"][0]["rows"][0][1]
    quoted = "'" + CL_SOURCE.replace("'", "''") + "'"
    first.call("L400SRC", "OP(WRITE)", "FILE(QGPL/G06SRC)", "MBR(G06CALL)",
               f"CONTENT({quoted})", f"REVISION({revision})")
    options = ("L400CTX(*JOB)",) if integrated else ()
    first.call("CRTCLPGM", "PGM(QGPL/G06CALL)", "SRCFILE(QGPL/G06SRC)", "SRCMBR(G06CALL)", *options)
    check("own CL source compiles through the authenticated service", True)


def exercise(first, second, check):
    prepare_cl(first, check)
    exercise_prepared(first, second, check)


def exercise_prepared(first, second, check):
    def rows(session, sql):
        return session.call("STRSQL", sql, structured=True)["tables"][0]["rows"]

    def amount(session):
        return rows(session, "SELECT amount FROM qgpl.g06data WHERE id=1")[0][0]

    def record(op, **parameters):
        arguments = [f"OP({op})", "ID(G06CUR)"]
        arguments += [f"{key}({value})" for key, value in parameters.items()]
        result = first.call("L400RCD", *arguments, structured=True)
        check("record " + op + " succeeds", result["tables"][0]["rows"][0][0], "00")
        return result

    before = first.call("SESSION")["session"]["job_id"]
    other = second.call("SESSION")["session"]["job_id"]
    check("two authenticated jobs have distinct identities", before != other)
    typed = rows(first, "SELECT E'a\\tb\\nc'::text, NULL::text, 9007199254740992.01::numeric(20,2)")
    check("structured SQL preserves separators NULL and exact decimal", typed,
          [["a\tb\nc", None, "9007199254740992.01"]])

    first.call("CRTPF", "FILE(QGPL/G06DATA)",
               "FIELDS(ID:INT,AMOUNT:DEC:20:2,LABEL:CHAR:32)", "KEY(ID)", "UNIQUE(*YES)")
    first.write("QGPL/G06DATA", {"ID": "1", "AMOUNT": "9007199254740992.01", "LABEL": "O'Brien"})
    first.write("QGPL/G06DATA", {"ID": "2", "AMOUNT": "0.00", "LABEL": "second"})
    check("PF write is visible through SQL exactly", amount(first), "9007199254740992.01")
    check("PF text survives SQL quoting", rows(first, "SELECT label FROM qgpl.g06data WHERE id=1"), [["O'Brien"]])
    first.sql("UPDATE qgpl.g06data SET amount=9007199254740992.02 WHERE id=1")
    view = first.call("DSPPFM", "FILE(QGPL/G06DATA)", structured=True)
    check("SQL update is visible through PF", any("9007199254740992.02" in row for row in view["tables"][0]["rows"]))
    first.call("ADDPFM", "FILE(QGPL/G06DATA)", "MBR(SECOND)")
    first.write("QGPL/G06DATA", {"ID": "1", "AMOUNT": "7.77", "LABEL": "member"}, "MBR(SECOND)")
    check("default SQL view excludes the other member", rows(first, "SELECT id FROM qgpl.g06data ORDER BY id"), [["1"], ["2"]])
    member = first.call("DSPPFM", "FILE(QGPL/G06DATA)", "MBR(SECOND)", structured=True)
    check("explicit PF member retains its own data", any("7.77" in row for row in member["tables"][0]["rows"]))

    first.call("STRCMTCTL")
    first.sql("UPDATE qgpl.g06data SET amount=9007199254740992.09 WHERE id=1")
    check("standalone update stays private before rollback", amount(second), "9007199254740992.02")
    first.call("ROLLBACK")
    check("standalone rollback restores the original record", amount(first), "9007199254740992.02")
    first.call("STRCMTCTL")
    first.sql("UPDATE qgpl.g06data SET amount=9007199254740992.08 WHERE id=1")
    check("standalone update stays private before commit", amount(second), "9007199254740992.02")
    first.call("COMMIT")
    check("standalone commit publishes to the second job", amount(second), "9007199254740992.08")
    first.sql("UPDATE qgpl.g06data SET amount=9007199254740992.02 WHERE id=1")
    check("committed baseline restored before CALL", amount(second), "9007199254740992.02")
    failed = first.call("STRSQL", "UPDATE qgpl.g06data SET amount=1/0 WHERE id=1", succeeds=False, structured=True)
    check("SQL error preserves SQLSTATE", "22012" in failed["message"])
    check("failed SQL publishes no result rows", failed.get("tables", []), [])
    check("failed SQL does not mutate committed record", amount(second), "9007199254740992.02")
    check("job remains usable with the same identity after SQL error", first.call("SESSION")["session"]["job_id"], before)

    first.call("STRCMTCTL")
    failed = first.call("STRSQL", "SELECT 1/0", succeeds=False)
    check("failed transaction retains division SQLSTATE", "22012" in failed["message"])
    rejected = first.call("COMMIT", succeeds=False)
    check("failed transaction rejects COMMIT explicitly", "25P02" in rejected["message"])
    first.call("ROLLBACK")
    check("explicit rollback recovers the same job", rows(first, "SELECT 42"), [["42"]])

    record("OPEN", FILE="QGPL/G06DATA")
    initial = record("READ")["tables"][1]["rows"][0]
    check("named cursor starts on first key", initial[1], "1")
    first.call("STRCMTCTL")
    called = first.call("CALL", "PGM(QGPL/G06CALL)")
    check("CL CALL reports its message", "G06CALL" in called["message"])
    check("CL CALL preserves caller job", called["session"]["job_id"], before)
    check("called SQL participates in caller transaction", amount(first), "9007199254740992.03")
    check("CALL return does not commit", amount(second), "9007199254740992.02")
    following = record("READ")["tables"][1]["rows"][0]
    check("CALL preserves named cursor and its position", following[1], "2")
    record("CLOSE")
    first.call("ROLLBACK")
    check("caller rollback undoes called SQL", amount(first), "9007199254740992.02")
    check("other job remains on committed value after rollback", amount(second), "9007199254740992.02")
    first.call("STRCMTCTL")
    first.call("CALL", "PGM(QGPL/G06CALL)")
    check("second called update remains private before commit", amount(second), "9007199254740992.02")
    first.call("COMMIT")
    check("explicit caller commit publishes called SQL", amount(second), "9007199254740992.03")
