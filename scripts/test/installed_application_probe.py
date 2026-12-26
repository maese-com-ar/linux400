"""Rebuild a mixed library through the authenticated command interface."""
from contextlib import closing
import json

from order_report_probe import records, rows

LIB = "LIB(RECVAPP)"
SRC = "FILE(RECVAPP/SOURCE)"
MEMBER = "MBR(MAIN)"
TEXT = 'extern int puts(const char *); int main(void){puts("RESTORED-C");return 0;}'
PGM = "PGM(RECVAPP/RUN)"
FILE = "FILE(RECVAPP/RUN)"
MENU = "MENU(RECVAPP/TOOLS)"
SAVE = "SAVF(RECVAPP)"
CONFIRM = "CONFIRM(*YES)"
QUERY = "SELECT k,amount FROM recvapp.bykey"


def inventory(admin):
    objects = records(admin, "WRKOBJ", "OBJ(RECVAPP/*ALL)")
    result = {(r["NAME"], r["TYPE"]): r["ID"] for r in objects}
    if len(objects) != len(result) or len(objects) != len(set(result.values())):
        raise ValueError("Ambiguous object inventory")
    return result


def callers(admin, other, check):
    live = records(admin, "WRKACTJOB", "TYPE(*INTERACT)", "USER(*CURRENT)")
    sibling, = [r for r in live if r["SESSION_ID"] == other.info["job_id"]]
    target = [f"JOB({sibling['NUMBER']}/{sibling['USER']}/{sibling['NAME']})",
              "TYPE(*INTERACT)", f"SESSION('{sibling['SESSION_ID']}')"]
    detail, = records(admin, "WRKJOB", *target)
    check("two installed jobs have distinct numbers and a qualified session reference",
          detail["SESSION_ID"] == other.info["job_id"] and sibling["CURRENT"] == "*NO"
          and records(admin, "WRKJOB", "JOB(*)")[0]["NUMBER"] != sibling["NUMBER"])
    current, = records(admin, "DSPPFM", FILE, "DETAIL(*EDIT)")
    change = (f"RRN({current['RRN']})", f"REVISION('{current['*REVISION']}')")
    other.call("WRTPFM", FILE, *change, """VALUES('{"AMOUNT":"17.35"}')""")
    admin.call("WRTPFM", FILE, *change, """VALUES('{"AMOUNT":"0.01"}')""", succeeds=False)
    history = records(admin, "DSPJOBLOG", *target)
    check("a second writer invalidates the previous edit without exposing values in the job log",
          rows(admin, QUERY) == [["1", "17.35"]] and "WRTPFM" in json.dumps(history)
          and "17.35" not in json.dumps(history))


def exercise(online, check):
    with online() as connect, closing(connect()) as admin:
        admin.call("CRTLIB", LIB)
        admin.call("CRTSRCPF", SRC)
        admin.call("ADDPFM", SRC, MEMBER, "SRCTYPE(C)")
        doc, = records(admin, "L400SRC", "OP(READ)", SRC, MEMBER)
        admin.call("L400SRC", "OP(WRITE)", SRC, MEMBER, f"CONTENT('{TEXT}')", f"REVISION({doc['REVISION']})")
        admin.call("CRTPGM", PGM, "SRCFILE(RECVAPP/SOURCE)", "SRCMBR(MAIN)")
        admin.call("CRTCMD", "CMD(RECVAPP/REPORT)", PGM)
        options = json.dumps([dict(number=1, label="Run report", command="CALL " + PGM)])
        admin.call("CRTMNU", MENU, "TEXT('Reports')", f"OPTIONS('{options}')")
        admin.call("CRTPF", FILE, "FIELDS(K:INT,AMOUNT:DEC:12:2)", "KEY(K)")
        admin.call("WRTPFM", FILE, """VALUES('{"K":"1","AMOUNT":"12.50"}')""")
        admin.call("CRTLF", "FILE(RECVAPP/BYKEY)", "SRCFILE(RECVAPP/RUN)", "KEY(K)")
        before = inventory(admin)
        check("a compiled program and its physical file share a name in the application library",
              len(before) == 6 and before["RUN", "*FILE"] != before["RUN", "*PGM"]
              and "RESTORED-C" in admin.call("RECVAPP/REPORT")["message"])
        with closing(connect()) as other:
            callers(admin, other, check)
        saved, = records(admin, "SAVLIB", LIB, SAVE)
        pin = f"SHA256({saved['SHA256']})"
        check("the private save inventory and pinned receipt describe the mixed library",
              records(admin, "WRKSAVF", SAVE)[0]["SAVF"] == "RECVAPP"
              and records(admin, "DSPSAVF", SAVE, pin) == [saved])
        admin.call("RSTLIB", LIB, SAVE, pin, CONFIRM, succeeds=False)
        admin.call("DLTOBJ", "OBJ(RECVAPP/RUN)", CONFIRM, succeeds=False)
        source = ("OBJ(RECVAPP/SOURCE)", "OBJTYPE(*FILE)", f"OBJID({before['SOURCE', '*FILE']})")
        admin.call("DLTOBJ", *source, CONFIRM, succeeds=False)
        doc, = records(admin, "L400SRC", "OP(READ)", SRC, MEMBER)
        check("ambiguous deletion and nonempty source removal leave the original application intact",
              inventory(admin) == before and doc["CONTENT"] == TEXT)
        for name, kind in (("REPORT", "*CMD"), ("TOOLS", "*MENU"), ("RUN", "*PGM"),
                           ("BYKEY", "*FILE"), ("RUN", "*FILE")):
            admin.call("DLTOBJ", f"OBJ(RECVAPP/{name})", f"OBJTYPE({kind})",
                       f"OBJID({before[name, kind]})", CONFIRM)
        admin.call("DLTMBR", SRC, MEMBER, f"REVISION({doc['REVISION']})", CONFIRM)
        admin.call("DLTOBJ", *source, CONFIRM)
        admin.call("RSTLIB", LIB, SAVE, f"SHA256({'0'*64})", CONFIRM, succeeds=False)
        admin.call("RSTLIB", LIB, SAVE, pin, succeeds=False)
        check("a wrong digest or missing confirmation leaves the emptied library untouched", not inventory(admin))
        check("the restore command returns the original save receipt",
              records(admin, "RSTLIB", LIB, SAVE, pin, CONFIRM) == [saved])
    with online() as connect, closing(connect()) as admin:
        after = inventory(admin)
        check("the restored application preserves file relationships and object identities across restart",
              before.keys() == after.keys() and all((after[key] != value) == (key in {
                  ("RUN", "*FILE"), ("BYKEY", "*FILE")}) for key, value in before.items())
              and rows(admin, QUERY) == [["1", "17.35"]])
        check("the restored menu, command and compiled target remain bound",
              records(admin, "GO", MENU)[0]["COMMAND"] == "CALL " + PGM
              and "RESTORED-C" in admin.call("RECVAPP/REPORT")["message"])
        restored, = records(admin, "L400SRC", "OP(READ)", SRC, MEMBER)
        admin.call("CRTPGM", "PGM(RECVAPP/NEW)", "SRCFILE(RECVAPP/SOURCE)", "SRCMBR(MAIN)")
        check("the recovered source builds and runs a second native program",
              restored["CONTENT"] == TEXT and restored["SRCTYPE"] == "C"
              and "RESTORED-C" in admin.call("CALL", "PGM(RECVAPP/NEW)")["message"])
