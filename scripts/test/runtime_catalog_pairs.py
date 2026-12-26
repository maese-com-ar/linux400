"""Validate the program and database file namespace in an authenticated job."""


def exercise(owner, check):
    def command(name, *args, succeeds=True):
        return owner.call(name, *args, succeeds=succeeds, structured=True)

    def rows(name, *args):
        table = command("WRKOBJ", f"OBJ(QGPL/{name})", *args)["tables"][0]
        return [dict(zip(table["columns"], row, strict=True)) for row in table["rows"]]

    def pair(name):
        entries = rows(name)
        result = {row["TYPE"]: row["ID"] for row in entries}
        check(f"{name} exposes two typed identities", len(entries) == 2 and
              set(result) == {"*PGM", "*FILE"} and len(set(result.values())) == 2)
        return result

    source = "FILE(QGPL/PAIRSRC)"
    command("CRTSRCPF", source)
    command("ADDPFM", source, "MBR(MAIN)", "SRCTYPE(CLP)")
    doc = command("L400SRC", "OP(READ)", source, "MBR(MAIN)")
    revision = doc["tables"][0]["rows"][0][1]
    command("L400SRC", "OP(WRITE)", source, "MBR(MAIN)", f"REVISION({revision})",
            "CONTENT('PGM\nSNDPGMMSG MSG(''PAIRRUN'')\nENDPGM\n')")

    def compile_cl(name, succeeds=True):
        command("CRTCLPGM", f"PGM(QGPL/{name})", "SRCFILE(QGPL/PAIRSRC)", "SRCMBR(MAIN)",
                "L400CTX(*JOB)", succeeds=succeeds)

    compile_cl("DUAL")
    command("CRTPF", "FILE(QGPL/DUAL)")
    command("CRTPF", "FILE(QGPL/DUAL)", succeeds=False)
    compile_cl("DUAL", succeeds=False)
    command("CRTPF", source, succeeds=False)
    owner.write("QGPL/DUAL", {"KEY": "A", "DATA": "unchanged"})
    command("CRTPF", "FILE(QGPL/OPPOSITE)")
    compile_cl("OPPOSITE")
    pair("OPPOSITE")
    identities = pair("DUAL")
    target = "OBJ(QGPL/DUAL)"
    table = command("WRKOBJ", "FILTER(DUA*)", "LIB(QGPL)", "OBJTYPE(*PGM)")["tables"][0]
    check("the filter alias selects the typed object", [row[11] for row in table["rows"]] == [identities["*PGM"]])
    command("WRKOBJ", target, "FILTER(OTHER)", succeeds=False)
    command("WRKOBJ", target, "LIB(OTHER)", succeeds=False)
    for name, extra in [("CHGOBJD", "TEXT(wrong)"), ("DLTOBJ", "CONFIRM(*YES)"),
                        ("RNMOBJ", "NEWNAME(WRONG)"), ("CPYOBJ", "TOOBJ(QGPL/WRONG)")]:
        result = command(name, target, f"OBJID({identities['*PGM']})", extra, succeeds=False)
        check(f"{name} requires an explicit type", "OBJTYPE" in result["message"])
    command("CHKOBJINT", target, succeeds=False)
    for kind, ident in identities.items():
        typed = f"OBJTYPE({kind})"
        (entry,) = rows("DUAL", typed)
        check("typed selection preserves the identity of " + kind, entry["ID"] == ident)
        command("CHKOBJINT", target, typed, f"OBJID({ident})")
        command("DSPOBJAUT", target, typed)
        command("CHGOBJD", target, typed, f"TEXT('Selected {kind}')", f"OBJID({ident})")
        other = identities["*FILE" if kind == "*PGM" else "*PGM"]
        command("DLTOBJ", target, typed, f"OBJID({other})", "CONFIRM(*YES)", succeeds=False)
    check("description changes remain independent", all(row["TEXT"] == "Selected " + row["TYPE"]
                                                       for row in rows("DUAL")))
    check("CALL and SQL select their respective objects", "PAIRRUN" in command("CALL", "PGM(QGPL/DUAL)")["message"]
          and "unchanged" in owner.sql("SELECT * FROM qgpl.dual"))
    for name, kinds in [("PAIRONE", ("*PGM", "*FILE")), ("PAIRTWO", ("*FILE", "*PGM"))]:
        for kind in kinds:
            command("CPYOBJ", target, f"OBJTYPE({kind})", f"TOOBJ(QGPL/{name})")
        copied = pair(name)
        check("copies have fresh IDs", not set(copied.values()).intersection(identities.values()))
        moved = name + "M"
        for kind in kinds:
            command("RNMOBJ", f"OBJ(QGPL/{name})", f"OBJTYPE({kind})", f"NEWNAME({moved})")
        check("rename preserves both identities", pair(moved) == copied)
        command("DLTOBJ", f"OBJ(QGPL/{moved})", f"OBJTYPE({kinds[0]})", "CONFIRM(*YES)")
        (remaining,) = rows(moved)
        check("typed deletion preserves the other object", remaining["ID"] == copied[kinds[1]])
    check("original objects survive", pair("DUAL") == identities)
