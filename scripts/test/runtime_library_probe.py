"""Verify library selection, authenticated defaults and reviewed empty deletion."""


def exercise(owner, other, admin, check):
    def show(command, *args):
        table = owner.call(command, *args, structured=True)["tables"][0]
        return [dict(zip(table["columns"], row, strict=True)) for row in table["rows"]]

    def create(name):
        owner.call("CRTLIB", f"LIB({name})", "TEXT('Reviewed library')")
        row, = show("WRKLIB", f"LIB({name})")
        assert row["NAME"] == name and row["TYPE"] == "*LIB"
        return f"OBJID({row['ID']})"

    def refuse(name, *args):
        return owner.call("DLTLIB", f"LIB({name})", *args, succeeds=False)["message"]

    confirm = "CONFIRM(*YES)"
    reviewed = create("SAFEEMPTY")
    refuse("SAFEEMPTY", reviewed)
    refuse("SAFEEMPTY", reviewed, "CONFIRM(*NO)")
    refuse("SAFEEMPTY", confirm)
    refuse("SAFEEMPTY", "OBJID(stale)", confirm)
    refuse("SAFEEMPTY", reviewed, confirm, "FORCE(*YES)")
    for system in ["QSYS", "QGPL", "QUSRSYS", "QTEMP"]:
        refuse(system, reviewed, confirm)
    check("empty deletion rejects missing or stale review, force and reserved names",
          len(show("WRKLIB", "LIB(SAFEEMPTY)")) == 1)
    previous = other.call("DSPLIBL")["session"]
    other.call("CHGLIBL", "LIBL(SAFEEMPTY QGPL)")
    check("another job's list protects an empty library",
          "in use" in refuse("SAFEEMPTY", reviewed, confirm))
    other.call("CHGLIBL", "LIBL(" + " ".join(previous["library_list"]) + ")")
    other.call("ADDLIBLE", "LIB(SAFEEMPTY)", "POSITION(*LAST)")
    check("addition position applies to the authenticated job",
          other.call("DSPLIBL")["session"]["library_list"][-1], "SAFEEMPTY")
    other.call("RMVLIBLE", "LIB(SAFEEMPTY)")
    other.call("CHGCURLIB", "LIB(SAFEEMPTY)")
    check("another job's current library is retained",
          "in use" in refuse("SAFEEMPTY", reviewed, confirm))
    other.call("CHGCURLIB", f"LIB({previous['current_library']})")
    owner.call("STRCMTCTL")
    refuse("SAFEEMPTY", reviewed, confirm)
    owner.call("ROLLBACK")
    owner.call("DLTLIB", "LIB(SAFEEMPTY)", reviewed, confirm)
    replacement = create("SAFEEMPTY")
    check("a replacement with the same name requires a fresh identity",
          replacement != reviewed and "identity" in refuse("SAFEEMPTY", reviewed, confirm))
    owner.call("DLTLIB", "LIB(SAFEEMPTY)", replacement, confirm)
    check("reviewed empty library is removed exactly once",
          not any(row["NAME"] == "SAFEEMPTY" for row in show("WRKLIB")))
    data = create("KEEPPF")
    owner.call("CRTPF", "FILE(KEEPPF/ORDERS)", "FIELDS(ID:INT,NAME:CHAR:32)", "KEY(ID)", "UNIQUE(*YES)")
    owner.write("KEEPPF/ORDERS", {"ID": "42", "NAME": "Example"})
    owner.call("CHKOBJAUT", "OBJ(KEEPPF/ORDERS)", "OBJTYPE(*FILE)", "USER(*CURRENT)", "AUT(*USE)")
    check("DSPLIB includes the configured database and protects data",
          [r["NAME"] for r in show("DSPLIB", "LIB(KEEPPF)")] == ["ORDERS"]
          and "not empty" in refuse("KEEPPF", data, confirm))
    owner.call("CLRPFM", "FILE(KEEPPF/ORDERS)", "MBR(*FIRST)", "CONFIRM(*NO)", succeeds=False)
    check("cancelled clear preserves data", "Example" in owner.sql("SELECT name FROM keeppf.orders"))
    owner.call("CLRPFM", "FILE(KEEPPF/ORDERS)", "MBR(*FIRST)", confirm)
    check("explicit clear preserves the file but removes its rows",
          show("DSPPFM", "FILE(KEEPPF/ORDERS)", "MBR(*FIRST)", "LOCK(*NONE)") == [])
    catalog = create("KEEPSRC")
    owner.call("CRTSRCPF", "FILE(KEEPSRC/QCLSRC)")
    owner.call("ADDPFM", "FILE(KEEPSRC/QCLSRC)", "MBR(START)", "SRCTYPE(CLP)")
    owner.call("CHGPFM", "FILE(KEEPSRC/QCLSRC)", "MBR(START)", "TEXT('Start batch')")
    check("source members and filesystem entries prevent recursive deletion",
          "not empty" in refuse("KEEPSRC", catalog, confirm)
          and show("WRKMBRPDM", "FILE(KEEPSRC/QCLSRC)")[0]["TEXT"] == "Start batch")
