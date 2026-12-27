"""A03. Drive PDM/SEU on the unprivileged operator's installed terminal."""
from contextlib import closing
import hashlib
import re

from installed_order_display import console
from order_report_probe import records


F3 = b"\x1bOR"
F5 = b"\x1b[15~"
F6 = b"\x1b[17~"
F9 = b"\x1b[20~"
F10 = b"\x1b[21~"
F12 = b"\x1b[24~"
F14 = b"\x1b[1;2Q"
F15 = b"\x1b[13;2~"
F19 = b"\x1b[18;2~"
F22 = b"\x1b[21;2~"


def editing(terminal, credentials, check, library="EDLIB"):
    destination = f"{library}/EDOUT"
    with closing(terminal()) as admin:
        admin.call("CRTLIB", f"LIB({library})")
        admin.call("GRTOBJAUT", f"OBJ(QSYS/{library})", "OBJTYPE(*LIB)", "USER(OPERONE)", "AUT(*CHANGE)")
        admin.call("CRTOUTQ", f"OUTQ({destination})")
        admin.call("GRTOBJAUT", f"OBJ({destination})", "OBJTYPE(*OUTQ)", "USER(OPERONE)", "AUT(*CHANGE)")

    source = f"{library}/EDITORS"
    with console("operone", 80, 24, credentials) as screen:
        def keys(data, *markers):
            screen.send(data)
            text = screen.see(markers[0], lambda s: all(m in s for m in markers), timeout=90)
            return text

        def edit(member):
            keys(F6, "Create member>")
            keys(member.encode() + b"\r", f"Member {member} created.")
            state = keys(b"2\r", "Edit Source", f"{source}/{member}", "Member reloaded.")
            if "CONTENTREVISIONSRCTYPE" in state:
                raise AssertionError("Raw member data on the status line")

        def run(stem, *expected):
            keys(F3, "Work with Members Using PDM", stem)
            keys(b"16\r", "Program completed: " + library + "/" + stem, *expected)

        screen.see("developer", lambda s: "Waimanu Linux Main Menu" in s and "OPERONE/QGPL" in s)
        screen.execute(f"CRTSRCPF FILE({source})", "Source file created")
        keys(f"WRKMBRPDM FILE({source})\r".encode(), "Work with Members Using PDM", "EDITORS")

        edit("CALC.RPGLE")
        keys(b"**free\rdcl-s Total packed(9:2) inz(1.20);\rTotal=Total+2.40;\r" + F22,
             "Local RPG source debugger", "F9=FREE")
        keys(F9, "Free | Ready", "Total=Total+2.40;")
        keys(F9 + b"\x1b[15~", "Free | Paused", "> B", "3:1 MAIN Assignment")
        keys(b"\t\t\x1b[15~", "Free | Completed | Globals", "TOTAL", "PACKED(9:2)", "[3.60]")
        keys(F12, "Edit Source", "Source unchanged", "Modified")
        keys(F14, "Program created: " + library + "/CALC")
        run("CALC")
        check("PDM creates RPG, SEU pauses locally and inspects 3.60, then compiles and calls the installed PGM", True)

        def debug_member(stem, extension, language, source, variable, value, *output):
            edit(f"{stem}.{extension}")
            keys(source.replace("\n", "\r").encode() + F22, f"Local {language} debugger | Ready")
            keys(F9 + F5, "Paused | Source | 0 steps", "> B", "Breakpoint at line")
            keys(F6, "Paused | Source | 1 step")
            keys(F5 + b"\t", "Completed | Variables", variable, f"[{value}]")
            keys(F12, "Edit Source", "Source unchanged", "Modified")
            keys(F14, "Program created: " + library + "/" + stem)
            run(stem, *output)
            check(f"SEU stops, steps and inspects {language} {variable} = {value} before native compile and CALL", True)

        debug_member("SUMC", "C", "C", """int main(void){
int n = 3;
int total = 0;
while (n > 0) {
total += n;
n--;
}
return total - 6;
}
""", "total", "6")
        debug_member("SUMCL", "CLP", "CL", """PGM
DCL VAR(&N) TYPE(*INT) LEN(4) VALUE(3)
DCL VAR(&TOTAL) TYPE(*INT) LEN(4) VALUE(0)
DOWHILE COND(&N *GT 0)
CHGVAR VAR(&TOTAL) VALUE(&TOTAL + &N)
CHGVAR VAR(&N) VALUE(&N - 1)
ENDDO
SNDPGMMSG MSG(&TOTAL)
ENDPGM
""", "&TOTAL", "6")
        debug_member("SUMCBL", "CBL", "COBOL", """identification division.
program-id. step-test.
data division.
working-storage section.
01 n pic 9(2) value 3.
01 amount pic 9(4)v99 value 0.00.
procedure division.
perform until n = 0
add 1.20 to amount
subtract 1 from n
end-perform
display amount
stop run.
""", "AMOUNT", "3.60", "3.60")

        edit("BADFIX.C")
        keys(b"int main(void){\rreturn missing;\r}\r" + F14, "source diagnostics", "F15=Next")
        keys(F15, "Line 0002.00", "Column 008", "line 2 column 8", "missing")
        keys(b"\x1b[3~"*7 + b"0" + F14, "return 0;", "Program created: " + library + "/BADFIX")
        run("BADFIX")
        check("SEU navigates to the actual C compiler error, corrects the token, recompiles and runs", True)

        edit("SAYCOB.CBL")
        keys(b'identification division.\rprogram-id. say-cob.\rprocedure division.\r display "COB-EDITED"\r stop run.\r'
             + F14, "Program created: " + library + "/SAYCOB")
        run("SAYCOB", "COB-EDITED")
        edit("DEVCL.CLP")
        keys(f"PGM\rCALL PGM({library}/BADFIX)\rCALL PGM({library}/SAYCOB)\rENDPGM\r".encode()
             + F14, "Program created: " + library + "/DEVCL")
        run("DEVCL")
        check("PDM creates, compiles and calls COBOL and a CL driver under the operator profile", True)

        for stem, kind, line in [
            ("INPUT", "DSPF", "     A            NOTE          12A  B  3 10"),
            ("LIST", "PRTF", "     A            LABEL         12A     3 10"),
        ]:
            member = f"{stem}.{kind}"
            edit(member)
            dds = f"     A          R SCREEN\r     A                                  1  1'EDITOR'\r{line}\r"
            keys(dds.encode() + F14, "CPF0000 Canonical format created")
            keys(F14, "no implicit replacement", "Catalog object exists")
            keys(F3, "Work with Members Using PDM", stem)
        check("SEU creates cataloged DSPF and PRTF from typed DDS and refuses implicit replacement", True)
        edit("TOTAL.SQL")
        keys(b"SELECT CAST(1.20+2.40 AS numeric(9,2)) AS optotal\r" + F14, "F10=Save and run SQL")
        keys(F12, "SQL cancelled", "Modified")
        keys(F14 + F10, "STRSQL - Interactive SQL", "optotal", "3.60")
        keys(F19, "Send query result to output queue", "Enter=Review")
        keys(destination.encode() + b"\r", "F10=Send", destination)
        keys(F12, "SQL output cancelled.", "3.60")
        with closing(terminal("operone")) as owner:
            if records(owner, "WRKSPLF", f"OUTQ({destination})"):
                raise AssertionError("Cancelled output published a spooled file")
            receipts = []
            for _ in range(2):
                keys(F19 + destination.encode() + b"\r", "F10=Send", destination)
                text = keys(F10, "CPF0000 Spool", " in " + destination, "3.60")
                receipts.append(re.search(r"CPF0000 Spool (\d+) in ", text).group(1))
            output, = records(owner, "WRKSPLF", f"OUTQ({destination})")
            check("SQL spool admission, cancellation and retry retain one exact authenticated result",
                  receipts == [output["NUMBER"]]*2 and output["NAME"] == "STRSQL"
                  and output["SHA256"] == hashlib.sha256(b"optotal\n3.60").hexdigest())
        keys(F12, "Returned from SQL results.", "Edit Source")
        keys(b"\x1b[15~", "Member reloaded.", "optotal")
        keys(F3, "Work with Members Using PDM", "TOTAL")
        edit("AFTER.C")
        keys(b"int main(void){return 0;}\r" + F14, "Program created: " + library + "/AFTER")
        run("AFTER")
        check("SQL member cancellation keeps edits and confirmation returns the numeric result in the same job", True)
        keys(F3, "Programming Development Manager")
        keys(F3, "Waimanu Linux Main Menu")
        screen.send(b"SIGNOFF\r")
        if screen.proc.wait(timeout=12) != 0:
            raise AssertionError("Developer session did not close cleanly")
