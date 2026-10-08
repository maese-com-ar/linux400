"""Deliberate catalog/storage faults detected without repair or data changes."""
def exercise(owner, other, admin, check):
    def verify(spec="QGPL/INTPF", succeeds=True, *args):
        return owner.call("CHKOBJINT", f"OBJ({spec})", *args, succeeds=succeeds, structured=True)

    owner.call("CRTPF", "FILE(QGPL/INTPF)", "FIELDS(ID:CHAR:8,BAL:DEC:12:2)", "KEY(ID)", "UNIQUE(*YES)")
    owner.call("ADDPFM", "FILE(QGPL/INTPF)", "MBR(SECOND)")
    owner.write("QGPL/INTPF", {"ID":"A","BAL":"1.23"})
    owner.write("QGPL/INTPF", {"ID":"B","BAL":"4.56"})
    owner.write("QGPL/INTPF", {"ID":"C","BAL":"7.89"}, "MBR(SECOND)")
    owner.call("CRTLF", "FILE(QGPL/INTLF)", "SRCFILE(QGPL/INTPF)", "KEY(BAL)")
    obj=admin("SELECT id FROM l400_catalog.objects WHERE library='QGPL' AND name='INTPF'")
    logical=admin("SELECT id FROM l400_catalog.objects WHERE library='QGPL' AND name='INTLF'")
    table=f"l400_data.pf_{obj}"
    view=admin("SELECT pg_get_viewdef('qgpl.intpf'::regclass,false)")
    principal=admin(f"SELECT 'l400_'||oid::text||'_u_{owner.info['uid']}' FROM pg_database WHERE datname=current_database()")
    restore_view=f'CREATE OR REPLACE VIEW qgpl.intpf WITH (security_invoker=true,check_option=local) AS {view}; GRANT SELECT,INSERT,UPDATE,DELETE ON qgpl.intpf TO "{principal}"'
    result=verify()
    check("integrity reports actual PF components and LF dependency", len(result["tables"][0]["rows"])==8 and verify("QGPL/INTLF")["code"]=="CPF0000")
    before=admin(f"SELECT jsonb_agg(p ORDER BY _member,_rrn) FROM {table} p")
    def fault(label, damage, repair, diagnostic, spec="QGPL/INTPF"):
        admin(damage)
        try:
            response=verify(spec,False)
            if diagnostic.lower() not in response["message"].lower():
                raise AssertionError((label,response))
            check(label,True)
        finally:
            admin(repair)
        verify(spec)

    fault("integrity detects missing SQL view despite intact catalog", "DROP VIEW qgpl.intpf", restore_view, "view missing")
    fault("integrity detects redirected member view", f"CREATE OR REPLACE VIEW qgpl.intpf WITH(security_invoker=true,check_option=local) AS SELECT _rrn AS rrn,id,bal FROM {table} WHERE _member='SECOND'", restore_view, "view definition")
    fault("integrity detects SQL read privilege drift", f'REVOKE SELECT ON qgpl.intpf FROM "{principal}"', f'GRANT SELECT ON qgpl.intpf TO "{principal}"', "read privileges")
    fault("integrity detects unsafe view security", "ALTER VIEW qgpl.intpf SET(security_invoker=false)", "ALTER VIEW qgpl.intpf SET(security_invoker=true)", "security options")
    fault("integrity detects missing physical relation", f"ALTER TABLE {table} RENAME TO broken_intpf", f"ALTER TABLE l400_data.broken_intpf RENAME TO pf_{obj}", "physical table")
    fault("integrity detects extra physical columns", f"ALTER TABLE {table} ADD COLUMN unexpected bigint", f"ALTER TABLE {table} DROP COLUMN unexpected", "columns differ")
    fault("integrity detects disabled journaling", f"ALTER TABLE {table} DISABLE TRIGGER capture_record", f"ALTER TABLE {table} ENABLE TRIGGER capture_record", "trigger")
    fault("integrity detects reassigned trigger identity", f"DROP TRIGGER assign_rrn ON {table}; CREATE TRIGGER assign_rrn BEFORE INSERT OR UPDATE ON {table} FOR EACH ROW EXECUTE FUNCTION l400_catalog.assign_rrn('0')", f"DROP TRIGGER assign_rrn ON {table}; CREATE TRIGGER assign_rrn BEFORE INSERT OR UPDATE ON {table} FOR EACH ROW EXECUTE FUNCTION l400_catalog.assign_rrn('{obj}')", "trigger")
    fault("integrity detects RRN allocator behind stored data", f"UPDATE l400_catalog.members SET next_rrn=1 WHERE object_id={obj} AND name='PF_MEMBER'", f"UPDATE l400_catalog.members SET next_rrn=3 WHERE object_id={obj} AND name='PF_MEMBER'", "rrn counters")
    fault("integrity detects records without catalog member", f"DELETE FROM l400_catalog.members WHERE object_id={obj} AND name='SECOND'", f"INSERT INTO l400_catalog.members VALUES({obj},'SECOND',2)", "missing members")
    fault("integrity detects default member drift", f"ALTER TABLE {table} ALTER COLUMN _member SET DEFAULT 'SECOND'", f"ALTER TABLE {table} ALTER COLUMN _member SET DEFAULT 'PF_MEMBER'", "default member")
    constraint=admin(f"SELECT conname FROM pg_constraint WHERE conrelid='{table}'::regclass AND contype='c'")
    fault("integrity detects removed decimal constraint", f'ALTER TABLE {table} DROP CONSTRAINT "{constraint}"', f'ALTER TABLE {table} ADD CONSTRAINT "{constraint}" CHECK (bal <> \'NaN\'::numeric)', "decimal nan")
    fault("integrity detects LF access path loss", f"DROP INDEX l400_data.lf_{logical}", f"CREATE INDEX lf_{logical} ON {table}(_member,bal,_rrn)", "access path", "QGPL/INTLF")
    # One consistent snapshot while an unrelated job has an uncommitted insert.
    other.call("STRCMTCTL")
    other.sql("INSERT INTO qgpl.intpf(id,bal) VALUES('PENDING',9.99)")
    verify()
    other.call("ROLLBACK")
    owner.call("STRCMTCTL")
    verify(succeeds=False)
    owner.call("ROLLBACK")
    for args in [("OBJID(0)",),("REPAIR(*YES)",),("UNKNOWN(X)",)]:
        verify("QGPL/INTPF",False,*args)
    verify("QGPL/INT*",False)
    verify("../INTPF",False)
    verify("QGPL/INTPF")
    check("integrity is read-only and rejects ambiguous or repair requests", admin(f"SELECT jsonb_agg(p ORDER BY _member,_rrn) FROM {table} p")==before and admin("SELECT count(*) FROM l400_catalog.object_audit WHERE operation='CHKOBJINT'")=="0")
