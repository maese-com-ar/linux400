"""Catalog lifecycle checks against the real runtime and PostgreSQL."""
def exercise(owner, other, admin, check):
    def command(name, *args, succeeds=True):
        return owner.call(name, *args, succeeds=succeeds, structured=True)

    def objects(spec, *args):
        table = command("WRKOBJ", f"OBJ({spec})", *args)["tables"][0]
        return [dict(zip(table["columns"], row)) for row in table["rows"]]

    command("CRTDTAQ", "DTAQ(QGPL/CATQUEUE)")
    command("CRTPF", "FILE(QGPL/CATALOG)")
    owner.write("QGPL/CATALOG", {"KEY":"A", "DATA":"preserved"})
    command("CRTLF", "FILE(QGPL/CATALOGIDX)", "SRCFILE(QGPL/CATALOG)", "KEY(KEY)")
    rows=objects("QGPL/CAT*")
    check("one catalog combines PF LF and filesystem objects", {row["NAME"]:row["BACKEND"] for row in rows}, {"CATALOG":"postgresql","CATALOGIDX":"postgresql","CATQUEUE":"filesystem"})
    check("catalog type filter excludes other object types", len(objects("QGPL/CAT*","OBJTYPE(*FILE)")), 2)
    table=command("WRKOBJ","OBJ(cat*)","LIB(qgpl)","OBJTYPE(*file)")["tables"][0]
    check("catalog selectors accept lowercase CL values",len(table["rows"]),2)
    command("DLTOBJ","OBJ(CATALOG)","LIB(*all)","CONFIRM(*YES)",succeeds=False)
    table=command("DSPOBJD","OBJ(QSYS/QGPL)","OBJTYPE(*LIB)")["tables"][0]
    check("libraries are addressable as QSYS library objects", table["rows"][0][1], "QGPL")
    command("CHGOBJD","OBJ(QGPL/CATALOG)","TEXT('O''Brien café')")
    old=objects("QGPL/CATALOG")[0]
    check("object description preserves quoted Unicode text",old["TEXT"],"O'Brien café")
    check("new object records creation and change times", bool(old["CREATED"]) and bool(old["CHANGED"]))
    command("STRCMTCTL")
    command("RNMOBJ","OBJ(QGPL/CATALOG)","NEWNAME(REJECTED)",succeeds=False)
    command("ROLLBACK")
    other.call("STRCMTCTL")
    other.sql("SELECT * FROM qgpl.catalog")
    command("RNMOBJ","OBJ(QGPL/CATALOG)","NEWNAME(REJECTED)",succeeds=False)
    other.call("ROLLBACK")
    check("rename blocked by active SQL use leaves catalog intact", objects("QGPL/CATALOG")[0]["ID"], old["ID"])
    command("RNMOBJ","OBJ(QGPL/CATALOG)","NEWNAME(CATQUEUE)",succeeds=False)
    command("RNMOBJ","OBJ(QGPL/CATALOG)","NEWNAME(CATALOGIDX)",succeeds=False)
    command("RNMOBJ","OBJ(QGPL/CATALOG)","NEWNAME(RENAMED)")
    check("rename preserves identity and updates SQL name", objects("QGPL/RENAMED")[0]["ID"]==old["ID"] and "preserved" in owner.sql("SELECT * FROM qgpl.renamed"))
    owner.sql("SELECT * FROM qgpl.catalog",succeeds=False)
    check("logical file remains valid after base rename", "preserved" in owner.call("DSPPFM","FILE(QGPL/CATALOGIDX)")["message"])
    command("DLTOBJ","OBJ(QGPL/RENAMED)","CONFIRM(*YES)",succeeds=False)
    command("DLTOBJ","OBJ(QGPL/CATALOGIDX)",succeeds=False)
    command("DLTOBJ","OBJ(QGPL/CATALOGIDX)","CONFIRM(*YES)")
    check("dependent LF deletion removes its access path", admin("SELECT count(*) FROM pg_indexes WHERE schemaname='l400_data' AND indexname='lf_" + next(row["ID"] for row in rows if row["NAME"]=="CATALOGIDX") + "'"), "0")
    journal=admin("SELECT count(*) FROM l400_catalog.journal WHERE object_id="+old["ID"])
    command("DLTOBJ","OBJ(QGPL/RENAMED)","CONFIRM(*YES)")
    check("file deletion retains committed journal and immutable identity audit", journal!="0" and admin("SELECT count(*) FROM l400_catalog.journal WHERE object_id="+old["ID"])==journal and admin("SELECT count(*) FROM l400_catalog.object_audit WHERE object_id="+old["ID"]+" AND operation='DLTOBJ' AND before_object->>'name'='RENAMED' AND after_object IS NULL")=="1")
    owner.sql("SELECT * FROM qgpl.renamed",succeeds=False)
    command("CRTPF","FILE(QGPL/CATALOG)")
    command("DLTOBJ","OBJ(QGPL/CATALOG)",f"OBJID({old['ID']})","CONFIRM(*YES)",succeeds=False)
    command("CHGOBJD","OBJ(QGPL/CATALOG)","TEXT('Catalog restart evidence')")
    check("recreated name receives a new object identity", objects("QGPL/CATALOG")[0]["ID"]!=old["ID"])
    command("CRTPF","FILE(QTEMP/CATPRIVATE)")
    other.call("CRTPF","FILE(QTEMP/CATPRIVATE)")
    a=objects("QTEMP/CATPRIVATE")[0]["ID"]
    table=other.call("DSPOBJD","OBJ(QTEMP/CATPRIVATE)",structured=True)["tables"][0]
    b=dict(zip(table["columns"],table["rows"][0]))["ID"]
    check("catalog resolves QTEMP in the requesting job", a!=b and len(objects("*LIBL/CATPRIVATE"))==1)
    for spec in ["../CATALOG","QGPL/../CATALOG","QGPL/CAT*ALOG"]:
        command("DSPOBJD",f"OBJ({spec})",succeeds=False)
    command("DLTOBJ","OBJ(QGPL/CAT*)","CONFIRM(*YES)",succeeds=False)
    command("CHGOBJD","OBJ(QGPL/CATALOG)","TEXT('x')","UNKNOWN(x)",succeeds=False)
    owner.sql("UPDATE l400_catalog.object_audit SET operation='FORGED'",succeeds=False)
    check("catalog rejects traversal broad mutation and unsupported parameters", True)
