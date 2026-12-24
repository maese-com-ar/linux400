"""Authenticated editor RPC and actual installed compilers, in a disposable catalog."""
from contextlib import closing
from pathlib import Path

from order_report_probe import records, rows
from test_runtime_database import Session


def source(session, member, kind, text, *, replace=False, file="DEVSRC"):
    spec = (f"FILE(QGPL/{file})", f"MBR({member})")
    if not replace:
        session.call("ADDPFM", *spec, f"SRCTYPE({kind})")
    revision = session.call("L400SRC", "OP(READ)", *spec, structured=True)["tables"][0]["rows"][0][1]
    value = "CONTENT('" + text.replace("'", "''") + "')"
    session.call("L400SRC", "OP(WRITE)", *spec, value, f"REVISION({revision})")
    session.call("L400SRC", "OP(WRITE)", *spec, value, f"REVISION({revision})", succeeds=False)


def development(endpoint, check):
    with closing(Session(endpoint)) as session:
        session.socket.settimeout(150)
        session.call("CRTSRCPF", "FILE(QGPL/DEVSRC)")
        session.call("CRTOUTQ", "OUTQ(QGPL/DEVLIST)")

        def compile(command, name, *options, succeeds=True):
            return session.call(command, f"PGM(QGPL/{name})", "SRCFILE(QGPL/DEVSRC)", f"SRCMBR({name})",
                                "OUTPUT(*PRINT)", "OUTQ(QGPL/DEVLIST)", *options, succeeds=succeeds)

        source(session, "BADFIX", "C", "int main(void) { return missing; }\n")
        error = compile("CRTPGM", "BADFIX", succeeds=False)
        check("diagnostics point at the invalid C member", "missing" in error["message"])
        session.call("CALL", "PGM(QGPL/BADFIX)", succeeds=False)
        source(session, "BADFIX", "C", '#include <stdio.h>\nint main(void) { puts("EDITED-C"); return 0; }\n',
               replace=True)
        compile("CRTPGM", "BADFIX")
        check("corrected member runs after revision check",
              "EDITED-C" in session.call("CALL", "PGM(QGPL/BADFIX)")["message"])
        source(session, "COBCHILD", "CBL", """identification division.
program-id. cob-child.
procedure division.
 display "COB-INSTALLED"
 stop run.
""")
        compile("CRTCBLPGM", "COBCHILD")
        source(session, "DEVCL", "CLP", "PGM\nCALL PGM(QGPL/BADFIX)\nCALL PGM(QGPL/COBCHILD)\nENDPGM\n")
        compile("CRTCLPGM", "DEVCL")
        output = session.call("CALL", "PGM(QGPL/DEVCL)")["message"]
        check("installed CL calls corrected C and COBOL in sequence",
              "EDITED-C" in output and "COB-INSTALLED" in output)
        for member, fmt, params, args, expected in [
            ("FREE", "FREE", "PRICE QTY", "12.50 3", "37.50"),
            ("COLUMN", "COLUMN", "PHASE", "0", "0.40"),
        ]:
            text = Path("/opt/l400/rpg/probes", member.lower() + ".rpgle").read_text()
            source(session, member, "RPGLE", text)
            compile("CRTRPGPGM", member, f"SRCFMT(*{fmt})", f"PARMVAR({params})", "RESULTVAR(TOTAL)")
            description = records(session, "DSPPGM", f"PGM(QGPL/{member})", "DETAIL(*BINDING)")[0]
            check("catalog retains the " + fmt + " RPG source and compiler",
                  description["TOOLCHAIN"] == "rpg400c" and description["ATTRIBUTE"] == "RPGLE"
                  and description["INPUT_COUNT"] == "1")
            output = session.call("CALL", f"PGM(QGPL/{member})", f"PARM({args})")["message"]
            check("installed RPG " + fmt + " computes exact decimal result", expected in output)
            session.call("CALL", f"PGM(QGPL/{member})", "PARM(bad extra argument)", succeeds=False)
            with closing(Session(endpoint)) as caller:
                caller.call("STRCMTCTL")
                initial = caller.call("STRSQL", "SELECT pg_backend_pid()", structured=True)["tables"]
                retained = caller.call("CALL", f"PGM(QGPL/{member})", f"PARM({args})")
                check("retained PostgreSQL job calls RPG " + fmt + " without a second connection",
                      expected in retained["message"] and
                      initial == caller.call("STRSQL", "SELECT pg_backend_pid()", structured=True)["tables"])
                caller.call("ROLLBACK")
        listings = records(session, "WRKSPLF", "OUTQ(QGPL/DEVLIST)")
        check("six private compiler listings, including the failed build, held for review",
              len(listings) == 6 and all(r["NAME"] == "L4COMPILE" and r["STATE"] == "Held" for r in listings))
    binding_and_sql(endpoint, check)


def binding_and_sql(endpoint, check):
    """Use the same job before and after its first physical PostgreSQL query."""
    with closing(Session(endpoint)) as dev, closing(Session(endpoint)) as observer:
        dev.socket.settimeout(150)
        dev.call("CRTSRCPF", "FILE(QGPL/DEVSQL)")
        dev.call("CRTPF", "FILE(QGPL/EDTOTAL)", "FIELDS(AMOUNT:DEC:18:2)", "KEY(AMOUNT)", "UNIQUE(*YES)")
        backend = rows(dev, "SELECT pg_backend_pid()")
        for name, function in (("OTHER", "wrong"), ("CORRECT", "answer")):
            source(dev, name, "C", f"int {function}(void) {{return 42;}}\n", file="DEVSQL")
            dev.call("CRTCMOD", f"MODULE(QGPL/{name})", "SRCFILE(QGPL/DEVSQL)", f"SRCMBR({name})")
        source(dev, "BOUND", "C", '#include <stdio.h>\nextern int answer(void);\n'
               'int main(void) {printf("BOUND=%d\\n",answer());return 0;}\n', file="DEVSQL")
        target = ("PGM(QGPL/BOUND)", "SRCFILE(QGPL/DEVSQL)", "SRCMBR(BOUND)")
        failure = dev.call("CRTPGM", *target, "MODULE(QGPL/OTHER)", succeeds=False)
        dev.call("CALL", "PGM(QGPL/BOUND)", succeeds=False)
        dev.call("CRTPGM", *target, "MODULE(QGPL/CORRECT)")
        check("a real unresolved module fails before publication and the corrected binding executes",
              "answer" in failure["message"] and "BOUND=42" in dev.call("CALL", "PGM(QGPL/BOUND)")["message"])
        source(dev, "ADDAMT", "CBL", """identification division.
program-id. COBAMOUNT.
data division.
working-storage section.
exec sql begin declare section end-exec.
01 AMOUNT pic s9(16)v9(2) comp-3.
01 SQLSTATE pic x(5).
exec sql end declare section end-exec.
procedure division.
    move 9007199254740992.03 to AMOUNT
    add 0.10 to AMOUNT end-add
    move '00000' to SQLSTATE
    exec sql insert into qgpl.edtotal(amount) values(:AMOUNT) end-exec
    if CPROD-STATUS not = 0 goback returning 7 end-if
    if SQLSTATE not = '00000' goback returning 8 end-if
    goback returning 0.
end program COBAMOUNT.
""", file="DEVSQL")
        inputs = ("SRCFILE(QGPL/DEVSQL)", "SRCMBR(ADDAMT)", "SRCFMT(*FREE)", "SQLPREFIX(CPROD)")
        dev.call("CRTCBLMOD", "MODULE(QGPL/ADDMOD)", *inputs)
        dev.call("CRTCBLPGM", "PGM(QGPL/ADDAMT)", *inputs)
        query = "SELECT amount FROM qgpl.edtotal"
        amount = [["9007199254740992.13"]]
        for action in ("ROLLBACK", "COMMIT"):
            dev.call("STRCMTCTL")
            dev.call("CALL", "PGM(QGPL/ADDAMT)")
            dev.call("WRKMBRPDM", "FILE(QGPL/DEVSQL)")
            dev.call("WRKJOBQ", "JOBQ(QBATCH)")
            dev.call("ADDPFM", "FILE(QGPL/DEVSQL)", "MBR(REJECT)", succeeds=False)
            dev.call("CRTCBLPGM", "PGM(QGPL/REJECT)", *inputs, succeeds=False)
            check("COBSQL2 runs in the original transaction before " + action,
                  rows(dev, query) == amount and rows(observer, query) == []
                  and rows(dev, "SELECT pg_backend_pid()") == backend)
            dev.call(action)
            check("exact COBOL decimal is visible only after COMMIT (" + action + ")",
                  rows(observer, query) == (amount if action == "COMMIT" else []))
        dev.call("STRCMTCTL")
        dev.call("CALL", "PGM(QGPL/ADDAMT)", succeeds=False)
        dev.call("ROLLBACK")
        check("duplicate COBOL key leaves the committed row and physical session intact",
              rows(dev, query) == amount and rows(dev, "SELECT pg_backend_pid()") == backend
              and all(row["MEMBER"] != "REJECT" for row in records(dev, "WRKMBRPDM", "FILE(QGPL/DEVSQL)")))
