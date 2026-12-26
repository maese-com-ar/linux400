"""Recover a disposable PostgreSQL file set under concurrent authenticated work."""
from contextlib import closing
from hashlib import sha256
import json
from pathlib import Path

from order_report_probe import records, rows


LIB = "LIB(SAVDATA)"
PF = "FILE(SAVDATA/BALANCES)"
SAVE = "SAVF(DATASET)"
BASE = Path("/l400/.save-files")
TYPE = "OBJTYPE(*FILE)"
AMOUNT = "12345678901234567890123456789.07"
QUERY = "SELECT rrn,k,amount FROM savdata.balances ORDER BY k"
EXPECTED = [["1", "1", AMOUNT], ["3", "3", "0.10"]]


def args(name):
    return [f"OBJ(SAVDATA/{name})", TYPE]


def fault(name, edit):
    # Only in the isolated test snapshot. Produce a new, locally pinned file
    # to exercise the restore validator beyond the outer digest comparison.
    source = (BASE / "DATASET.savf").read_bytes()
    header, payload = source.split(b"\n", 1)
    record = json.loads(payload)
    edit(record)
    content = header + b"\n" + json.dumps(record, ensure_ascii=False, separators=(",", ":")).encode()
    with (BASE / f"{name}.savf").open("xb") as output:
        output.write(content)
        (BASE / f"{name}.savf").chmod(0o600)
    return (f"SAVF({name})", "SHA256(" + sha256(content).hexdigest() + ")")


def setup(admin, terminal):
    admin.call("CRTLIB", LIB)
    admin.call("GRTOBJAUT", "OBJ(QSYS/SAVDATA)", "OBJTYPE(*LIB)", "USER(*PUBLIC)", "AUT(*USE)")
    with closing(terminal()) as sql:
        sql.call("CRTPF", PF, "FIELDS(K:INT,AMOUNT:DEC:31:2)", "KEY(K)", "UNIQUE(*YES)")
        sql.call("ADDPFM", PF, "MBR(SECOND)")
        sql.call("WRTPFM", PF, "VALUES('{\"K\":\"8\",\"AMOUNT\":\"11.33\"}')", "MBR(SECOND)")
        sql.call("CRTPF", "FILE(SAVDATA/OTHER)", "FIELDS(K:INT)", "KEY(K)", "UNIQUE(*YES)")
        sql.call("CRTLF", "FILE(SAVDATA/BYAMOUNT)", "SRCFILE(SAVDATA/BALANCES)", "KEY(AMOUNT)")
        sql.call("STRSQL", f"INSERT INTO savdata.balances(k,amount) VALUES (1,{AMOUNT}),(2,1.00),(3,0.10)")
        sql.call("STRSQL", "DELETE FROM savdata.balances WHERE k=2")
        sql.call("STRSQL", "INSERT INTO savdata.other(k) VALUES (4)")
    for item in ("BALANCES", "BYAMOUNT"):
        admin.call("GRTOBJAUT", *args(item), "USER(OPERONE)", "AUT(*USE)")
        admin.call("GRTOBJAUT", *args(item), "USER(OPERTWO)", "AUT(*EXCLUDE)")


def file_saves(runtime, terminal, check):
    confirm = "CONFIRM(*YES)"
    with runtime(), closing(terminal()) as admin, closing(terminal("operone")) as peer:
        setup(admin, terminal)
        admin.call("CRTDTAARA", "DTAARA(SAVDATA/MIXED)", "TYPE(*CHAR)", "LEN(8)")
        admin.call("SAVLIB", LIB, "SAVF(MIXAREA)")
        admin.call("DLTOBJ", "OBJ(SAVDATA/MIXED)", "OBJTYPE(*DTAARA)", confirm)
        peer.call("SAVLIB", LIB, SAVE, succeeds=False)
        admin.call("SAVOBJ", *args("BYAMOUNT"), SAVE, succeeds=False)
        assert not (BASE / "DATASET.savf").exists()
        ids = {n: records(admin, "DSPOBJD", *args(n))[0]["ID"] for n in ("BALANCES", "BYAMOUNT", "OTHER")}
        grants = records(admin, "DSPOBJAUT", *args("BALANCES"))
        with closing(terminal()) as writer:
            writer.call("STRCMTCTL")
            writer.call("STRSQL", "UPDATE savdata.balances SET amount=0 WHERE k=1")
            writer.call("SAVLIB", LIB, SAVE, succeeds=False)
            saved, = records(admin, "SAVLIB", LIB, SAVE)
            writer.call("ROLLBACK")
        single, = records(admin, "SAVOBJ", *args("OTHER"), "SAVF(SINGLE)")
        trusted = "SHA256(" + saved["SHA256"] + ")"
        check("one committed PF/LF snapshot excludes the open transaction and rejects partial libraries",
              saved["TYPE"] == "*LIB" and saved["OBJECT"] == "SAVDATA"
              and saved["DATA_TYPE"] == "3 files, 4 rows"
              and records(admin, "DSPSAVF", SAVE, trusted) == [saved])
        admin.call("SAVLIB", LIB, SAVE, succeeds=False)
        admin.call("RSTLIB", LIB, SAVE, trusted, confirm, succeeds=False)
        admin.call("RSTOBJ", *args("OTHER"), SAVE, trusted, confirm, succeeds=False)
        admin.call("DLTOBJ", *args("BALANCES"), confirm, succeeds=False)
        for key in ("BYAMOUNT", "BALANCES", "OTHER"):
            admin.call("DLTOBJ", *args(key), f"OBJID({ids[key]})", confirm)
        admin.call("RSTLIB", LIB, SAVE, trusted, succeeds=False)
        peer.call("RSTLIB", LIB, SAVE, trusted, confirm, succeeds=False)

    with runtime(), closing(terminal()) as admin, closing(terminal("operone")) as reader, \
            closing(terminal("opertwo")) as denied:
        # Keep both jobs alive across publication to verify the current ACL
        # projection for existing SQL connections as well as future jobs.
        def wrong_map(data):
            data["file_domain"]["uid_map"] = "0 1 1\n"

        def wrong_boot(data):
            data["file_domain"]["boot"] = "aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee\n"

        def bad_counter(data):
            data["snapshot"]["files"][1]["members"]["PF_MEMBER"] = 1

        remapped = fault("BADMAP", wrong_map)
        previous = fault("OLDIPL", wrong_boot)
        damaged = fault("BADCOUNT", bad_counter)
        admin.call("DSPSAVF", *previous, succeeds=False)
        admin.call("DSPSAVF", *previous, "IDENTITY(*REVALIDATE)")
        admin.call("RSTLIB", LIB, *remapped, confirm, "IDENTITY(*REVALIDATE)", succeeds=False)
        admin.call("RSTLIB", LIB, *damaged, confirm, succeeds=False)
        for key in ids:
            admin.call("DSPOBJD", *args(key), succeeds=False)
        check("invalid identity and later PF failure leave no partial library", True)
        admin.call("RSTLIB", LIB, SAVE, trusted, confirm)
        for key, old in ids.items():
            admin.call("CHKOBJINT", *args(key))
            admin.call("DLTOBJ", *args(key), f"OBJID({old})", confirm, succeeds=False)
        check("all restored files have new identities and the original authority decisions",
              records(admin, "DSPOBJAUT", *args("BALANCES")) == grants and rows(reader, QUERY) == EXPECTED
              and rows(reader, "SELECT k FROM savdata.byamount ORDER BY amount") == [["3"], ["1"]]
              and "11.33" in reader.call("DSPPFM", PF, "MBR(SECOND)")["message"])
        denied.call("STRSQL", QUERY, succeeds=False)
        denied.call("DSPPFM", PF, succeeds=False)
        single_pin = "SHA256(" + single["SHA256"] + ")"
        admin.call("DLTOBJ", *args("OTHER"), confirm)
        admin.call("RSTOBJ", *args("OTHER"), "SAVF(SINGLE)", single_pin, confirm)
        with closing(terminal()) as writer:
            writer.call("STRSQL", "INSERT INTO savdata.balances(k,amount) VALUES (3,0)", succeeds=False)
            writer.call("STRSQL", "INSERT INTO savdata.balances(k,amount) VALUES (5,0.20)")
            check("single PF restore keeps the other member and the next RRN after gaps",
                  rows(writer, "SELECT * FROM savdata.other") == [["1", "4"]]
                  and rows(writer, QUERY) == EXPECTED + [["4", "5", "0.20"]])

    with runtime(), closing(terminal("operone")) as reader, closing(terminal("opertwo")) as denied:
        denied.call("STRSQL", QUERY, succeeds=False)
        check("PF and LF retain exact decimals and filtered grants across service restart",
              rows(reader, QUERY) == EXPECTED + [["4", "5", "0.20"]]
              and rows(reader, "SELECT count(*) FROM savdata.byamount") == [["3"]])
    mixed_saves(runtime, terminal, check)


def mixed_saves(runtime, terminal, check):
    lib, save = "LIB(MIXLIB)", "SAVF(COMBINED)"
    confirm = "CONFIRM(*YES)"
    area, queue = "DTAARA(MIXLIB/BAL)", "DTAQ(MIXLIB/PAY)"
    entries = (("BYAMT", "*FILE"), ("AMT", "*FILE"), ("BAL", "*DTAARA"), ("PAY", "*DTAQ"))
    select = "SELECT k FROM mixlib.byamt ORDER BY k"
    with runtime(), closing(terminal()) as admin, closing(terminal("operone")) as peer, \
            closing(terminal()) as writer:
        admin.call("CRTLIB", lib)
        admin.call("GRTOBJAUT", "OBJ(QSYS/MIXLIB)", "OBJTYPE(*LIB)", "USER(*PUBLIC)", "AUT(*USE)")
        admin.call("CRTPF", "FILE(MIXLIB/AMT)", "FIELDS(K:INT)", "KEY(K)", "UNIQUE(*YES)")
        admin.call("CRTLF", "FILE(MIXLIB/BYAMT)", "SRCFILE(MIXLIB/AMT)", "KEY(K)")
        admin.call("STRSQL", "INSERT INTO mixlib.amt(k) VALUES(101),(102)")
        admin.call("CRTDTAARA", area, "TYPE(*DEC)", "LEN(18 2)", "VALUE(712345.87)")
        admin.call("CRTDTAQ", queue, "MAXENTRIES(3)", "MAXBYTES(12)")
        for value in ("00ff80", "cafe"):
            admin.call("SNDDTAQ", queue, f"DATAHEX('{value}')")
        for name, kind in entries:
            admin.call("GRTOBJAUT", f"OBJ(MIXLIB/{name})", f"OBJTYPE({kind})", "USER(OPERONE)", "AUT(*USE)")
            admin.call("GRTOBJAUT", f"OBJ(MIXLIB/{name})", f"OBJTYPE({kind})", "USER(OPERTWO)", "AUT(*EXCLUDE)")
        before, = records(peer, "DSPDTAQ", queue)
        peer.call("SAVLIB", lib, save, succeeds=False)
        writer.call("STRCMTCTL")
        writer.call("STRSQL", "UPDATE mixlib.amt SET k=888 WHERE k=101")
        saved, = records(admin, "SAVLIB", lib, save)
        writer.call("ROLLBACK")
        pin = f"SHA256({saved['SHA256']})"
        check("mixed library saves the matching committed files, area and binary queue without disclosure",
              saved["OBJECT"] == "MIXLIB" and saved["TYPE"] == "*LIB"
              and saved["DATA_TYPE"] == "2 objects, 2 files, 2 rows"
              and "712345" not in json.dumps(saved) and "00ff80" not in json.dumps(saved)
              and records(admin, "DSPSAVF", save, pin) == [saved]
              and records(peer, "DSPDTAQ", queue) == [before])
        admin.call("RSTLIB", lib, save, pin, confirm, succeeds=False)
        for name, kind in entries:
            admin.call("DLTOBJ", f"OBJ(MIXLIB/{name})", f"OBJTYPE({kind})", confirm)
        # A valid outer digest cannot make truncated component bytes valid.
        truncated = (BASE / "COMBINED.savf").read_bytes()[:-4]
        path = BASE / "TRUNCMIX.savf"
        with path.open("xb") as stream:
            stream.write(truncated)
        path.chmod(0o600)
        damaged = ["SAVF(TRUNCMIX)", f"SHA256({sha256(truncated).hexdigest()})"]
        admin.call("DSPSAVF", *damaged, succeeds=False)
        admin.call("RSTLIB", lib, *damaged, confirm, succeeds=False)
        admin.call("CRTPF", "FILE(MIXLIB/BUSY)", "FIELDS(K:INT)")
        admin.call("RSTLIB", lib, save, pin, confirm, succeeds=False)
        admin.call("DLTOBJ", "OBJ(MIXLIB/BUSY)", TYPE, confirm)
        admin.call("RTVDTAARA", area, succeeds=False)
        admin.call("DSPDTAQ", queue, succeeds=False)
        admin.call("STRSQL", select, succeeds=False)
        check("incomplete or conflicting mixed restore leaves both stores unchanged",
              not Path("/l400/.restore-library").exists() and not list(Path("/l400/MIXLIB").iterdir()))
        restored, = records(admin, "RSTLIB", lib, save, pin, confirm)
        if restored != saved:
            raise AssertionError("Mixed restore receipt differs")
    with runtime(), closing(terminal()) as admin, closing(terminal("operone")) as peer, \
            closing(terminal("opertwo")) as denied:
        denied.call("STRSQL", select, succeeds=False)
        denied.call("RTVDTAARA", area, succeeds=False)
        denied.call("DSPDTAQ", queue, succeeds=False)
        check("one library restore publishes exact data, queue order and rights across restart",
              rows(peer, select) == [["101"], ["102"]]
              and peer.call("RTVDTAARA", area)["message"] == "712345.87"
              and records(peer, "DSPDTAQ", queue)[0]["ID"] == before["ID"]
              and [records(admin, "RCVDTAQ", queue, "RCVFMT(*HEX)")[0]["DATA_HEX"] for _ in range(2)]
              == ["00ff80", "cafe"])
        for name, kind in entries[:2]:
            admin.call("DLTOBJ", f"OBJ(MIXLIB/{name})", f"OBJTYPE({kind})", confirm)
        only, = records(admin, "SAVLIB", lib, "SAVF(ONLYFS)")
        for name, kind in entries[2:]:
            admin.call("DLTOBJ", f"OBJ(MIXLIB/{name})", f"OBJTYPE({kind})", confirm)
        admin.call("RSTLIB", lib, "SAVF(ONLYFS)", f"SHA256({only['SHA256']})", confirm, "IDENTITY(*REVALIDATE)")
        admin.call("CRTMSGF", "MSGF(MIXLIB/EXTRA)")
        admin.call("SAVLIB", lib, "SAVF(PARTIAL)", succeeds=False)
        check("a library without SQL rows restores every supported object and rejects unknown members",
              peer.call("RTVDTAARA", area)["message"] == "712345.87"
              and records(peer, "DSPDTAQ", queue)[0]["ID"] == before["ID"]
              and not (BASE / "PARTIAL.savf").exists())
