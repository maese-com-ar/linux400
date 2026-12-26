"""Copy invariants exercised through the daemon and real PostgreSQL."""
def exercise(owner, other, admin, check):
    def command(name, *args, succeeds=True):
        return owner.call(name, *args, succeeds=succeeds, structured=True)

    def identity(spec):
        table = command("DSPOBJD", f"OBJ({spec})")["tables"][0]
        return dict(zip(table["columns"], table["rows"][0]))["ID"]

    def copy(source, target, *args, succeeds=True):
        return command("CPYOBJ", f"OBJ({source})", f"TOOBJ({target})", *args, succeeds=succeeds)

    command("CRTPF", "FILE(QGPL/COPYSRC)", "FIELDS(ID:CHAR:8,BAL:DEC:12:2)", "KEY(ID)", "UNIQUE(*YES)")
    command("ADDPFM", "FILE(QGPL/COPYSRC)", "MBR(SECOND)")
    for key in ["A", "B", "C"]:
        owner.write("QGPL/COPYSRC", {"ID":key,"BAL":"1234567890.12"})
    owner.write("QGPL/COPYSRC", {"ID":"A","BAL":"-0.01"}, "MBR(SECOND)")
    owner.sql("DELETE FROM qgpl.copysrc WHERE id='B'")
    command("CRTLF", "FILE(QGPL/COPYLF)", "SRCFILE(QGPL/COPYSRC)", "KEY(BAL)")
    command("CHGOBJD", "OBJ(QGPL/COPYSRC)", "TEXT('Copy source área')")
    source = identity("QGPL/COPYSRC")
    # A pending update in another job must not leak into the snapshot.
    other.call("STRCMTCTL")
    other.sql("UPDATE qgpl.copysrc SET bal=9.99 WHERE id='A'")
    copy("QGPL/COPYSRC", "QGPL/COPYFULL", f"OBJID({source})")
    other.call("ROLLBACK")
    target = identity("QGPL/COPYFULL")
    check("copy assigns new identity and preserves committed members RRNs decimals", source != target and admin(f"SELECT (SELECT jsonb_agg(p ORDER BY _member,_rrn) FROM l400_data.pf_{source} p)=(SELECT jsonb_agg(p ORDER BY _member,_rrn) FROM l400_data.pf_{target} p)") == "t")
    check("PF copy recreates its keys without source LF indexes", admin(f"SELECT count(*) FROM pg_indexes WHERE schemaname='l400_data' AND tablename='pf_{target}'"), "2")
    owner.write("QGPL/COPYFULL", {"ID":"D","BAL":"1.00"})
    check("copy preserves next RRN after gaps", admin(f"SELECT _rrn FROM l400_data.pf_{target} WHERE id='D'"), "4")
    owner.write("QGPL/COPYFULL", {"ID":"D","BAL":"1.00"}, succeeds=False)
    owner.sql("INSERT INTO qgpl.copyfull(id,bal) VALUES('TOO-LONG-ID',1)", succeeds=False)
    owner.sql("INSERT INTO qgpl.copyfull(id,bal) VALUES('BIG',99999999999)", succeeds=False)
    owner.sql("UPDATE qgpl.copyfull SET bal=1 WHERE id='A'")
    check("copy constraints apply and data is independent", admin(f"SELECT bal FROM l400_data.pf_{source} WHERE _member='PF_MEMBER' AND id='A'"), "1234567890.12")
    copy("QGPL/COPYSRC", "QGPL/COPYEMPTY", "DATA(*NO)")
    empty = identity("QGPL/COPYEMPTY")
    check("DATA NO preserves members and resets counters", admin(f"SELECT count(*) FROM l400_catalog.members WHERE object_id={empty} AND next_rrn=1") == "2" and admin(f"SELECT count(*) FROM l400_data.pf_{empty}") == "0")
    owner.write("QGPL/COPYEMPTY", {"ID":"A","BAL":"0.01"}, "MBR(SECOND)")
    check("empty copy assigns first RRN within each member", admin(f"SELECT _rrn FROM l400_data.pf_{empty}"), "1")
    copy("QGPL/COPYLF", "QGPL/COPYLF2")
    logical = identity("QGPL/COPYLF2")
    owner.sql("UPDATE qgpl.copysrc SET bal=2 WHERE id='A'")
    check("LF copy retains base and creates its own access path", admin(f"SELECT base_id FROM l400_catalog.objects WHERE id={logical}") == source and admin(f"SELECT count(*) FROM pg_indexes WHERE indexname='lf_{logical}'") == "1" and "2.00" in owner.sql("SELECT * FROM qgpl.copylf2"))
    command("CRTPF", "FILE(QTEMP/COPYTEMP)")
    command("CRTLF", "FILE(QTEMP/COPYTLF)", "SRCFILE(QTEMP/COPYTEMP)", "KEY(KEY)")
    copy("QTEMP/COPYTLF", "QGPL/COPYBAD", succeeds=False)
    copy("QGPL/COPYSRC", "QTEMP/COPYLOCAL")
    other.call("DSPOBJD", "OBJ(QTEMP/COPYLOCAL)", succeeds=False)
    command("STRCMTCTL")
    copy("QGPL/COPYSRC", "QGPL/COPYBAD", succeeds=False)
    command("ROLLBACK")
    copy("QGPL/COPYSRC", "QGPL/COPYFULL", succeeds=False)
    command("CRTDTAQ", "DTAQ(QGPL/COPYQUEUE)")
    copy("QGPL/COPYSRC", "QGPL/COPYQUEUE", succeeds=False)
    copy("QGPL/COPYQUEUE", "QGPL/COPYBAD", succeeds=False)
    for args in [("OBJID(0)",), ("DATA(INVALID)",), ("TOLIB(QGPL)",)]:
        copy("QGPL/COPYSRC", "QGPL/COPYBAD", *args, succeeds=False)
    copy("QGPL/COPYSRC", "*LIBL/COPYBAD", succeeds=False)
    # Force a late SQL-view collision, after catalog/table/record staging.
    admin("CREATE TABLE qgpl.copybad(unrelated integer)")
    copy("QGPL/COPYSRC", "QGPL/COPYBAD", succeeds=False)
    admin("DROP TABLE qgpl.copybad")
    check("rejected copies leave no destination or audit", admin("SELECT count(*) FROM l400_catalog.objects WHERE name='COPYBAD'") == "0" and admin("SELECT count(*) FROM l400_catalog.object_audit WHERE after_object->>'name'='COPYBAD'") == "0")
    check("copy audit records authenticated actor and initial journal", admin(f"SELECT count(*) FROM l400_catalog.object_audit WHERE object_id={target} AND operation='CPYOBJ' AND actor_uid={owner.info['uid']} AND job_id='{owner.info['job_id']}' AND before_object->>'name'='COPYSRC'") == "1" and admin(f"SELECT count(*) FROM l400_catalog.journal WHERE object_id={target} AND operation='INSERT' AND actor LIKE '%{owner.info['job_id']}%'") == "4")
    command("CRTPF", "FILE(QGPL/COPYDUPS)", "KEY(KEY)")
    owner.write("QGPL/COPYDUPS", {"KEY":"A","DATA":"one"})
    owner.write("QGPL/COPYDUPS", {"KEY":"A","DATA":"two"})
    copy("QGPL/COPYDUPS", "QGPL/COPYDUP2")
    check("nonunique keyed PF copy retains duplicates", "2 row(s)" in owner.sql("SELECT * FROM qgpl.copydup2"))
