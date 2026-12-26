"""Record-cursor semantics against the real job connection and PostgreSQL."""


def exercise(first, second, connect, admin, check):
    def record(session, op, cursor="C", status="00", succeeds=True, **parameters):
        fields = {"OP": op, "ID": cursor, **parameters}
        arguments = [f"{key}('{str(value).replace(chr(39), chr(39)*2)}')" for key, value in fields.items()]
        response = session.call("L400RCD", *arguments, structured=True, succeeds=succeeds)
        if not succeeds:
            return response
        actual = response["tables"][0]["rows"][0][0]
        if actual != status:
            raise AssertionError(f"{op}: record status {actual}, expected {status}")
        return response["tables"][1]["rows"][0] if len(response["tables"]) > 1 else None

    first.call("CRTPF", "FILE(QGPL/CURDATA)", "FIELDS(GRP:CHAR:4,SEQ:INT,AMOUNT:DEC:20:2)", "KEY(GRP,SEQ)")
    # The public creation grammar has no nullable field option yet. Prepare a
    # nullable definition as the catalog owner to exercise that backend contract.
    oid = admin("SELECT id FROM l400_catalog.objects WHERE library='QGPL' AND name='CURDATA'")
    admin(f"ALTER TABLE l400_data.pf_{oid} ALTER COLUMN grp DROP NOT NULL, ALTER COLUMN seq DROP NOT NULL; "
          "UPDATE l400_catalog.objects SET fields_json=(SELECT jsonb_agg(CASE WHEN f->>'name' IN ('GRP','SEQ') "
          "THEN f || '{\"nullable\":true}'::jsonb ELSE f END)::text FROM jsonb_array_elements(fields_json::jsonb) f) "
          f"WHERE id={oid}")
    first.sql("INSERT INTO qgpl.curdata(grp,seq,amount) VALUES ('A',2,10),('A',1,2),('A',1,3),('B',1,4),('A',NULL,5),(NULL,NULL,6)")
    record(first, "OPEN", FILE="QGPL/CURDATA")
    record(second, "READ", succeeds=False)
    check("record cursor identifiers are private to each job", True)
    rows = [record(first, "READ") for _ in range(6)]
    check("composite cursor order preserves duplicates and NULLS LAST", [row[0] for row in rows], ["2", "3", "1", "5", "4", "6"])
    record(first, "READ", status="10")
    first.sql("INSERT INTO qgpl.curdata(grp,seq,amount) VALUES('Z',1,7)")
    record(first, "READ", status="10")
    record(first, "SETLL", KEYS='["A","1"]')
    check("SETLL does not consume the first duplicate", record(first, "READ")[0], "2")
    check("CHAIN selects first matching duplicate", record(first, "CHAIN", KEYS='["A","1"]')[0], "2")
    check("READE advances through equal keys", record(first, "READE", KEYS='["A","1"]')[0], "3")
    record(first, "READE", KEYS='["A","1"]', status="10")
    record(first, "SETLL", KEYS='["A","2"]')
    check("typed lower bound finds the next key", record(first, "READ")[0], "1")
    check("partial-key READE retains NULL-valued suffix", record(first, "READE", KEYS='["A"]')[0], "5")
    check("CHAIN matches a NULL composite key", record(first, "CHAIN", KEYS='[null,null]')[0], "6")
    record(first, "CHAIN", KEYS='["NONE"]', status="23")
    record(first, "SETLL", KEYS='["TOO-LONG"]', succeeds=False)
    record(first, "SETLL", KEYS='["A","1","extra"]', succeeds=False)
    record(first, "CHAIN", KEYS='[]', succeeds=False)
    check("invalid record keys are rejected without silent character truncation", True)
    record(first, "SETLL", KEYS='[]')
    check("empty lower bound rewinds a cursor after EOF", record(first, "READ")[0], "2")
    record(first, "SETLL", KEYS='[]')
    record(first, "READE", KEYS='["B"]', status="10")
    check("READE does not skip intervening keys to find a later match", True)
    record(first, "WRITE", VALUES='{"GRP":"X","SEQ":"1","AMOUNT":"1"}', succeeds=False)
    record(first, "DELETE", succeeds=False)
    check("input cursor cannot mutate records", True)

    record(first, "SETLL", KEYS="*END")
    reverse_rows = [record(first, "READP")[0] for _ in range(7)]
    check("READP reverses composite keys, duplicates and NULL ordering",
          reverse_rows, ["6", "7", "4", "5", "1", "3", "2"])
    record(first, "READP", status="10")
    record(first, "READ", status="10")
    record(first, "SETLL", KEYS="*START")
    record(first, "READP", status="10")
    record(first, "SETGT", KEYS='["A","1"]')
    check("SETGT READPE starts at the last equal duplicate",
          record(first, "READPE", KEYS='["A","1"]')[0], "3")
    check("READPE visits equal duplicates in reverse RRN order",
          record(first, "READPE", KEYS='["A","1"]')[0], "2")
    record(first, "READPE", KEYS='["A","1"]', status="10")
    record(first, "SETGT", KEYS='["A"]')
    check("SETGT skips the whole matching key prefix", record(first, "READ")[0], "4")
    record(first, "SETGT", KEYS='["A"]')
    check("reverse prefix bound includes NULL suffix", record(first, "READPE", KEYS='["A"]')[0], "5")
    record(first, "SETLL", KEYS='["B"]')
    check("READP after SETLL excludes the matching prefix", record(first, "READP")[0], "5")
    record(first, "SETGT", KEYS='[null]')
    check("inclusive reverse NULL bound reaches the final group", record(first, "READP")[0], "6")
    record(first, "SETLL", KEYS='[null]')
    check("exclusive reverse NULL bound reaches the last non-NULL key", record(first, "READP")[0], "7")
    record(first, "SETLL", KEYS="*END")
    record(first, "READPE", KEYS='["A"]', status="10")
    check("READPE does not skip intervening keys", True)
    check("CHAIN by RRN selects a duplicate exactly", record(first, "CHAIN", RRN="3")[0], "3")
    check("READP after CHAIN returns the preceding duplicate", record(first, "READP")[0], "2")
    check("direction change advances from the current record", record(first, "READ")[0], "3")
    check("RRN lookup resumes keyed traversal", record(first, "READ")[0], "1")
    record(first, "CHAIN", RRN="999", status="23")
    for rrn in ("0", "-1", "1.5", "9223372036854775808", "1 OR TRUE"):
        record(first, "CHAIN", RRN=rrn, succeeds=False)
    record(first, "CHAIN", RRN="1", KEYS='["A"]', succeeds=False)
    record(first, "SETLL", RRN="1", succeeds=False)
    check("RRN validation rejects invalid, ambiguous and keyed positioning requests", True)

    first.call("ADDPFM", "FILE(QGPL/CURDATA)", "MBR(SECOND)")
    first.write("QGPL/CURDATA", {"GRP": "M", "SEQ": "1", "AMOUNT": "9"}, "MBR(SECOND)")
    record(first, "OPEN", "M", FILE="QGPL/CURDATA", MBR="SECOND")
    check("record cursor is confined to its selected member", record(first, "READ", "M"), ["1", "M", "1", "9.00"])
    record(first, "READ", "M", status="10")
    check("RRN lookup is member-local", record(first, "CHAIN", "M", RRN="1")[1], "M")
    record(first, "CHAIN", "M", RRN="2", status="23")
    record(first, "CLOSE", "M")
    first.call("CRTLF", "FILE(QGPL/CURINDEX)", "SRCFILE(QGPL/CURDATA)", "KEY(AMOUNT)")
    record(first, "OPEN", "L", FILE="QGPL/CURINDEX")
    record(first, "SETLL", "L", KEYS='["6.50"]')
    check("LF record positioning compares decimals numerically", record(first, "READ", "L")[3], "7.00")
    check("LF order sees shared SQL and PF data", record(first, "READ", "L")[3], "10.00")
    listed = first.call("DSPPFM", "FILE(QGPL/CURINDEX)", structured=True)["tables"][0]["rows"]
    check("record display orders numeric keys before converting to text", [r[3] for r in listed], ["2.00", "3.00", "4.00", "5.00", "6.00", "7.00", "10.00"])
    record(first, "SETLL", "L", KEYS="*END")
    check("LF reverse order uses typed decimals",
          [record(first, "READP", "L")[3] for _ in range(7)],
          ["10.00", "7.00", "6.00", "5.00", "4.00", "3.00", "2.00"])
    record(first, "CHAIN", "L", RRN="1", succeeds=False)
    record(first, "CLOSE", "L")

    record(first, "OPEN", "U", FILE="QGPL/CURDATA", MODE="*UPDATE")
    record(first, "READ", "U", succeeds=False)
    first.call("STRCMTCTL")
    record(first, "SETLL", "U", KEYS="*END")
    record(first, "READPE", "U", KEYS='["A"]', status="10")
    second.write("QGPL/CURDATA", {"AMOUNT": "6"}, "RRN(6)")
    check("mismatching READPE does not lock a different key", True)
    first.call("ROLLBACK")
    first.call("STRCMTCTL")
    record(first, "SETGT", "U", KEYS='["A","1"]')
    check("reverse update read chooses the last duplicate", record(first, "READPE", "U", KEYS='["A","1"]')[0], "3")
    error = second.write("QGPL/CURDATA", {"AMOUNT": "99"}, "RRN(3)", succeeds=False)
    check("reverse read holds the selected row lock", "55P03" in error["message"])
    record(first, "UPDATE", "U", VALUES='{"AMOUNT":"77"}')
    first.call("ROLLBACK")
    first.call("STRCMTCTL")
    record(first, "CHAIN", "U", RRN="3")
    record(first, "DELETE", "U")
    check("RRN update cursor deletes only the selected duplicate", "0 row(s)" in first.sql("SELECT * FROM qgpl.curdata WHERE rrn=3"))
    first.call("ROLLBACK")
    first.call("STRCMTCTL")
    record(first, "CHAIN", "U", RRN="3")
    record(first, "CHAIN", "U", RRN="0", succeeds=False)
    record(first, "DELETE", "U", succeeds=False)
    check("failed RRN selection invalidates the previous update target", True)
    first.call("ROLLBACK")
    first.call("STRCMTCTL")
    record(first, "CHAIN", "U", KEYS='["A","1"]')
    error = second.write("QGPL/CURDATA", {"AMOUNT": "99"}, "RRN(2)", succeeds=False)
    check("update cursor locks the selected record against another job", "55P03" in error["message"])
    record(first, "UPDATE", "U", VALUES='{"AMOUNT":"9007199254740992.03"}')
    check("cursor update participates in the job SQL transaction", "9007199254740992.03" in first.sql("SELECT amount FROM qgpl.curdata WHERE rrn=2") and "2.00" in second.sql("SELECT amount FROM qgpl.curdata WHERE rrn=2"))
    first.call("ROLLBACK")
    check("cursor update rollback restores exact data", "2.00" in first.sql("SELECT amount FROM qgpl.curdata WHERE rrn=2"))
    first.call("STRCMTCTL")
    record(first, "CHAIN", "U", KEYS='["A","1"]')
    first.sql("COMMIT")
    first.sql("BEGIN")
    error = record(first, "DELETE", "U", succeeds=False)
    check("SQL commit and new transaction invalidate the previously read lock", "ended transaction" in error["message"])
    record(first, "CHAIN", "U", KEYS='["A","1"]')
    record(first, "DELETE", "U")
    check("cursor delete affects the current record only", "0 row(s)" in first.sql("SELECT * FROM qgpl.curdata WHERE rrn=2") and "9.00" in first.call("DSPPFM", "FILE(QGPL/CURDATA)", "MBR(SECOND)")["message"])
    first.call("ROLLBACK")
    check("cursor delete rollback restores the record", "2.00" in first.sql("SELECT amount FROM qgpl.curdata WHERE rrn=2"))
    first.call("STRCMTCTL")
    first.sql("SAVEPOINT record_probe")
    record(first, "CHAIN", "U", KEYS='["A","1"]')
    first.sql("ROLLBACK TO SAVEPOINT record_probe")
    second.write("QGPL/CURDATA", {"AMOUNT": "99"}, "RRN(2)")
    error = record(first, "UPDATE", "U", VALUES='{"AMOUNT":"88"}', succeeds=False)
    # The refused cursor operation must leave the replacement unlocked.
    second.write("QGPL/CURDATA", {"AMOUNT": "98"}, "RRN(2)")
    check("savepoint rollback cannot turn a stale cursor read into a lost update",
          "changed since read" in error["message"] and "98.00" in first.sql("SELECT amount FROM qgpl.curdata WHERE rrn=2"))
    first.call("ROLLBACK")
    first.sql("UPDATE qgpl.curdata SET amount=2 WHERE rrn=2")
    record(first, "WRITE", "U", VALUES='{"GRP":"W","SEQ":"1","AMOUNT":"8.88"}')
    check("cursor write is visible from SQL", "8.88" in second.sql("SELECT amount FROM qgpl.curdata WHERE grp='W'"))
    record(first, "CLOSE", "U")
    record(first, "READ", "U", succeeds=False)
    check("closed cursor cannot be reused", True)
    record(first, "CLOSE")

    first.call("CRTPF", "FILE(QGPL/CURSTALE)")
    record(first, "OPEN", FILE="QGPL/CURSTALE")
    first.call("RNMOBJ", "OBJ(QGPL/CURSTALE)", "NEWNAME(CURMOVED)")
    first.call("CRTPF", "FILE(QGPL/CURSTALE)")
    first.write("QGPL/CURSTALE", {"KEY": "BAD", "DATA": "replacement"})
    stale = record(first, "READ", succeeds=False)
    check("cursor cannot switch to a replacement object with the same name",
          "NotSent" in stale["message"] and "another job or object" in stale["message"])
    record(first, "CLOSE")

    first.call("CRTPF", "FILE(QGPL/CURMANY)")
    first.sql("INSERT INTO qgpl.curmany(key,data) SELECT i::text,'record' FROM generate_series(1,1005) i")
    record(first, "OPEN", FILE="QGPL/CURMANY")
    def scan(direction):
        # A slow instrumented scan can outlast the second job's 300 s
        # idle timeout. Exercise its independent SQL view throughout.
        rrns = []
        for _ in range(0, 1005, 100):
            report = second.call("STRSQL", "SELECT count(*),min(rrn),max(rrn) FROM qgpl.curmany",
                                 structured=True)
            if report["tables"][0]["rows"] != [["1005", "1", "1005"]]:
                raise AssertionError("The concurrent observer saw a partial record stream")
            rrns.extend(int(record(first, direction)[0]) for _ in range(min(100, 1005-len(rrns))))
        return rrns

    rrns = scan("READ")
    record(first, "READ", status="10")
    check("sequential cursor streams beyond the display limit without skips", rrns, list(range(1,1006)))
    record(first, "SETLL", KEYS="*END")
    check("reverse cursor streams beyond the presentation limit",
          scan("READP"), list(range(1005, 0, -1)))
    record(first, "READP", status="10")
    record(first, "SETLL", RRN="500")
    check("RRN lower bound is inclusive", record(first, "READ")[0], "500")
    record(first, "SETLL", RRN="500")
    check("RRN reverse lower bound is exclusive", record(first, "READP")[0], "499")
    record(first, "SETGT", RRN="500")
    check("RRN greater bound is exclusive", record(first, "READ")[0], "501")
    record(first, "SETGT", RRN="500")
    check("RRN reverse greater bound is inclusive", record(first, "READP")[0], "500")
    first.sql("DELETE FROM qgpl.curmany WHERE rrn=500")
    record(first, "CHAIN", RRN="500", status="23")
    record(first, "SETLL", RRN="500")
    check("RRN positioning handles deleted slots", record(first, "READ")[0], "501")
    record(first, "CLOSE")
    bounded = connect()
    try:
        for index in range(64):
            record(bounded, "OPEN", f"C{index}", FILE="QGPL/CURMANY")
        record(bounded, "OPEN", "OVER", FILE="QGPL/CURMANY", succeeds=False)
        record(bounded, "CLOSE", "C0")
        record(bounded, "OPEN", "OVER", FILE="QGPL/CURMANY")
        check("per-job cursor limit is enforced and close frees a slot", True)
    finally:
        bounded.close()
