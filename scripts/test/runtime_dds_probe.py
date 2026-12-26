"""Compile fixed-column DDS sources through the actual runtime client."""
import subprocess


def line(kind=" ", name="", length="", datatype=" ", scale="", keyword=""):
    return f"     A          {kind} {name:<10} {length:>5}{datatype}{scale:>2}       {keyword}\n"


def exercise(session, directory, socket, binaries, env, run, admin, check):
    source = ("     A* Descripción de prueba\n" + line(keyword="UNIQUE") +
              line("R", "BALANCE", keyword="TEXT('Balances')") +
              line(name="ID", length="10", datatype="A", keyword="TEXT('Customer''s ID')") +
              line(name="AMOUNT", length="20", datatype="P", scale="2", keyword="ALWNULL") +
              line(keyword="TEXT('Importe á')") + line("K", "ID"))
    path = directory / "balances.dds"
    path.write_text(source)
    compiler = str(binaries / "l400-dds")
    def compile(file, kind="pf", source_path=path, succeeds=True):
        result = subprocess.run([compiler, "--input", str(source_path), "--file", file,
                                 "--kind", kind, "--socket", str(socket)],
                                env=env, capture_output=True, text=True, timeout=20)
        if (result.returncode == 0) != succeeds:
            raise AssertionError(result.stdout + result.stderr)
        return result
    compile("QGPL/DDSDATA")
    check("DDS compiler persists its accepted source with the object",
          admin("SELECT encode(convert_to(dds_source,'UTF8'),'hex') FROM l400_catalog.objects WHERE name='DDSDATA'"), source.encode().hex())
    table=session.call("DSPFFD", "FILE(QGPL/DDSDATA)", structured=True)["tables"][0]
    check("DSPFFD reports format, field types, nulls, keys and descriptions", table["rows"], [
        ["BALANCE","1","ID","CHAR","10","0","*NO","1","Customer's ID","ASC"],
        ["BALANCE","2","AMOUNT","DEC","20","2","*YES","","Importe á",""],
    ])
    # Use 18 decimal digits, beyond binary floating-point integer precision.
    session.write("QGPL/DDSDATA", {"ID":"A","AMOUNT":"9007199254740992.03"})
    session.write("QGPL/DDSDATA", {"ID":"B","AMOUNT":None})
    session.call("L400RCD", "OP(OPEN)", "ID(DDS)", "FILE(QGPL/DDSDATA)")
    result=session.call("L400RCD", "OP(CHAIN)", "ID(DDS)", "KEYS('[\"A\"]')", structured=True)
    check("DDS definitions share exact decimal values with record cursors",
          result["tables"][1]["rows"][0][2], "9007199254740992.03")
    session.call("L400RCD", "OP(CLOSE)", "ID(DDS)")
    check("DDS ALWNULL is the same value in native records and SQL",
          session.call("STRSQL", "SELECT amount FROM qgpl.ddsdata WHERE id='B'", structured=True)["tables"][0]["rows"], [[None]])
    session.write("QGPL/DDSDATA", {"ID":"A","AMOUNT":"1"}, succeeds=False)
    check("DDS UNIQUE is enforced on the physical member", "2 row(s)" in session.sql("SELECT * FROM qgpl.ddsdata"))
    lf=directory / "byamount.dds"
    lf.write_text(line("R","BYAMOUNT",keyword="PFILE(QGPL/DDSDATA)")+line("K","AMOUNT"))
    compile("QGPL/DDSINDEX", "lf", lf)
    check("DDS PFILE creates a logical path over the same records",
          "9007199254740992.03" in session.sql("SELECT amount FROM qgpl.ddsindex"))
    lf_rows=session.call("DSPFFD", "FILE(QGPL/DDSINDEX)", structured=True)["tables"][0]["rows"]
    check("logical DDS retains its format and inherits physical field text", lf_rows[1],
          ["BYAMOUNT","2","AMOUNT","DEC","20","2","*YES","1","Importe á","ASC"])
    session.call("CPYOBJ", "OBJ(QGPL/DDSDATA)", "TOOBJ(QGPL/DDSCOPY)")
    check("copy retains DDS metadata and compiled field definitions",
          session.call("DSPFFD", "FILE(QGPL/DDSCOPY)", structured=True)["tables"] == [table])
    session.call("CHKOBJINT", "OBJ(QGPL/DDSDATA)")
    session.call("CHKOBJINT", "OBJ(QGPL/DDSINDEX)")
    old=source.replace("20P 2", "19P 2")
    # Corrupt only the saved definition; integrity must detect the disagreement.
    escaped=old.replace("'", "''")
    admin(f"UPDATE l400_catalog.objects SET dds_source='{escaped}' WHERE name='DDSDATA'")
    result=session.call("CHKOBJINT", "OBJ(QGPL/DDSDATA)", succeeds=False)
    check("integrity detects DDS source drifting from compiled schema", "DDS source differs" in result["message"])
    escaped=source.replace("'", "''")
    admin(f"UPDATE l400_catalog.objects SET dds_source='{escaped}' WHERE name='DDSDATA'")
    compile("QGPL/DDSDATA", succeeds=False)
    check("DDS compile does not replace an existing data file", "9007199254740992.03" in session.sql("SELECT amount FROM qgpl.ddsdata"))
    bad=directory / "invalid.dds"
    bad.write_text(source+line("S","ID",keyword="COMP(EQ 'A')"))
    result=compile("QGPL/DDSBAD", source_path=bad, succeeds=False)
    check("unsupported DDS has source location and no published object",
          "line 8, column 17" in result.stderr and admin("SELECT count(*) FROM l400_catalog.objects WHERE name='DDSBAD'")=="0")
    missing=directory / "missing.dds"
    missing.write_text(line("R","MISSING",keyword="PFILE(QGPL/NOTFOUND)")+line("K","ID"))
    compile("QGPL/DDSMISSING", "lf", missing, succeeds=False)
    check("failed PFILE binding leaves no logical object", admin("SELECT count(*) FROM l400_catalog.objects WHERE name='DDSMISSING'"),"0")
    # Legacy inline field creation and metadata remain supported after migration.
    session.call("CRTPF", "FILE(QGPL/DDSLEGACY)", "FIELDS(ID:INT,VALUE:CHAR:8)", "KEY(ID)")
    legacy=session.call("DSPFFD", "FILE(QGPL/DDSLEGACY)", structured=True)["tables"][0]["rows"]
    check("DSPFFD retains support for inline field definitions", legacy, [
        ["","1","ID","INT","19","0","*NO","1","","ASC"],
        ["","2","VALUE","CHAR","8","0","*NO","","",""],
    ])
    cli=run(str(binaries / "l400cmd"), "DSPFFD", "FILE(QGPL/DDSDATA)",
            env={**env,"L400_RUNTIME_SOCKET":str(socket)})
    check("DSPFFD CLI uses the same service field metadata", "Importe á" in cli.stdout and "BALANCE" in cli.stdout)
    literal="DDS('" + source.replace("'", "''") + "')"
    session.call("CRTPF", "FILE(QGPL/DDSMIX)", literal, "KEY(ID)", succeeds=False)
    session.call("CRTLF", "FILE(QGPL/DDSWRONG)", literal, succeeds=False)
    bad_literal="DDS('" + bad.read_text().replace("'", "''") + "')"
    result=session.call("CRTPF", "FILE(QGPL/DDSBAD)", bad_literal, succeeds=False)
    check("server independently rejects unsupported DDS and conflicting declarations",
          "line 8, column 17" in result["message"] and
          admin("SELECT count(*) FROM l400_catalog.objects WHERE name IN ('DDSBAD','DDSMIX','DDSWRONG')")=="0")

    session.call("CRTSRCPF", "FILE(QGPL/QDDSSRC)", "TEXT('DDS source members')")
    created=session.call("ADDPFM", "FILE(QGPL/QDDSSRC)", "MBR(BALANCE)", "SRCTYPE(PF)", structured=True)
    revision=created["tables"][0]["rows"][0][1]
    session.call("L400SRC", "OP(WRITE)", "FILE(QGPL/QDDSSRC)", "MBR(BALANCE)",
                 "CONTENT('"+source.replace("'","''")+"')", f"REVISION({revision})")
    session.call("CRTPF", "FILE(QGPL/SRCBUILD)", "SRCFILE(QGPL/QDDSSRC)", "SRCMBR(BALANCE)")
    check("CRTPF compiles a cataloged source member in the same job",
          session.call("DSPFFD", "FILE(QGPL/SRCBUILD)", structured=True)["tables"][0]["rows"], table["rows"])
    session.call("CRTSRCPF", "FILE(QGPL/SRCBUILD)", succeeds=False)
    session.call("CRTPF", "FILE(QGPL/SRCBAD)", "SRCFILE(QGPL/QDDSSRC)", "SRCMBR(BALANCE)", "KEY(ID)", succeeds=False)
    check("source compilation rejects ambiguous definitions and catalog collisions",
          admin("SELECT count(*) FROM l400_catalog.objects WHERE name='SRCBAD'"),"0")

    created=session.call("ADDPFM", "FILE(QGPL/QDDSSRC)", "MBR(INDEX)", "SRCTYPE(LF)", structured=True)
    revision=created["tables"][0]["rows"][0][1]
    definition=line("R","SOURCEIDX",keyword="PFILE(QGPL/SRCBUILD)")+line("K","ID")
    session.call("L400SRC", "OP(WRITE)", "FILE(QGPL/QDDSSRC)", "MBR(INDEX)",
                 "CONTENT('"+definition.replace("'","''")+"')", f"REVISION({revision})")
    session.call("CRTLF", "FILE(QGPL/SRCLF)", "SRCFILE(QGPL/QDDSSRC)", "SRCMBR(INDEX)")
    session.write("QGPL/SRCBUILD", {"ID":"SOURCE","AMOUNT":"42.75"})
    check("CRTLF compiles a source member and shares the physical records", "42.75" in session.sql("SELECT amount FROM qgpl.srclf"))

    from runtime_descending_probe import exercise as descending
    descending(session, directory, compile, admin, check)

    from runtime_temporal_probe import exercise as temporal
    temporal(session, directory, compile, admin, check)
