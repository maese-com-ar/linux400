"""Exact decimal area probes, synthetic data and private authenticated sessions."""
import subprocess

C_SOURCE = r'''
#include <stdint.h>
#include <stdio.h>
#include <string.h>
#include <unistd.h>
#include <sys/xattr.h>
#include "l400_runtime.h"
static unsigned int command(const char *s) {return l400_command_buffer((const unsigned char*)s,strlen(s));}
int main(int argc,char **argv) {
    const char *expected="-9007199254740992.03";
    if(argc==2) {
        if(getuid()!=0) return 30;
        const char *path="/data/QGPL/DECAMT",*key="user.l400.data_area";
        unsigned char bytes[]={'L','4','A','3','D',18,2,0,5,'-','0','.','0','0'};
        if(!strcmp(argv[1],"corrupt")) return setxattr(path,key,bytes,sizeof(bytes),0)!=0;
        if(!strcmp(argv[1],"check-corrupt")) {
            unsigned char stored[80];ssize_t n=getxattr(path,key,stored,sizeof(stored));return n!=sizeof(bytes) || memcmp(stored,bytes,sizeof(bytes));
        }
        if(!strcmp(argv[1],"repair-fixture")) {
            unsigned char valid[29]={'L','4','A','3','D',18,2,0,20};memcpy(valid+9,expected,20);
            return setxattr(path,key,valid,sizeof(valid),0)!=0;
        }
        return 31;
    }
    if(command("RTVDTAARA DTAARA(QGPL/DECAMT)")) return 1;
    unsigned char bytes[80];memset(bytes,0xa5,sizeof(bytes));uint32_t length=0;
    if(l400_result_field(0,0,4,bytes,19,&length)!=3 || length!=20) return 2;
    for(unsigned int i=0;i<sizeof(bytes);i++) if(bytes[i]!=0xa5) return 3;
    for(int repeat=0;repeat<3;repeat++) {
        if(l400_result_field(0,0,4,bytes,20,&length) || length!=20 || memcmp(bytes,expected,20) || bytes[20]!=0xa5) return 4;
    }
    if(l400_last_cpf_code()) return 5;
    if(l400_result_cstring(0,0,0,bytes,sizeof(bytes),&length) || strcmp((char*)bytes,"*DEC")) return 6;
    if(l400_result_cstring(0,0,5,bytes,sizeof(bytes),&length) || strcmp((char*)bytes,"18")) return 7;
    if(l400_result_cstring(0,0,6,bytes,sizeof(bytes),&length) || strcmp((char*)bytes,"2")) return 8;
    if(command("CHGDTAARA DTAARA(QGPL/DECAMT) VALUE(1.001)")!=1) return 9;
    if(l400_result_field(0,0,4,bytes,sizeof(bytes),&length)!=2 || length || l400_last_cpf_code()!=1) return 10;
    if(command("RTVDTAARA DTAARA(QGPL/DECAMT)")) return 11;
    if(l400_result_cstring(0,0,4,bytes,sizeof(bytes),&length) || strcmp((char*)bytes,expected)) return 12;
    puts("DECIMAL_C_EXACT");return 0;
}
'''

COBOL_SOURCE = '''identification division.
program-id. decimal-area.
data division.
working-storage section.
copy "l400-runtime.cpy".
01 amount pic 9(16)v99 comp-3.
01 edited pic 9(16).99.
procedure division.
    move "RTVDTAARA DTAARA(QGPL/DECCOB)" to L400-COMMAND
    perform execute-command
    call static "l400_result_field" using
        by value size 4 0 by value size 4 0 by value size 4 4
        by reference L400-RESULT by value size 4 18
        by reference L400-RESULT-LENGTH returning L400-RESULT-STATUS
    if not L400-BUFFER-SMALL or L400-RESULT-LENGTH not = 19
        move 2 to return-code goback end-if
    call static "l400_result_field" using
        by value size 4 0 by value size 4 0 by value size 4 4
        by reference L400-RESULT by value L400-RESULT-CAPACITY
        by reference L400-RESULT-LENGTH returning L400-RESULT-STATUS
    if not L400-VALUE or L400-RESULT-LENGTH not = 19
        move 3 to return-code goback end-if
    compute amount = function numval(L400-RESULT(1:19))
    if amount not = 9007199254740992.03 move 4 to return-code goback end-if
    add 0.01 to amount on size error move 5 to return-code goback end-add
    if amount not = 9007199254740992.04 move 6 to return-code goback end-if
    move amount to edited
    move spaces to L400-COMMAND
    string "CHGDTAARA DTAARA(QGPL/DECCOB) VALUE(" edited ")"
        into L400-COMMAND end-string
    perform execute-command
    move "RTVDTAARA DTAARA(QGPL/DECCOB)" to L400-COMMAND
    perform execute-command
    call static "l400_result_field" using
        by value size 4 0 by value size 4 0 by value size 4 4
        by reference L400-RESULT by value L400-RESULT-CAPACITY
        by reference L400-RESULT-LENGTH returning L400-RESULT-STATUS
    if not L400-VALUE or L400-RESULT-LENGTH not = 19
        or L400-RESULT(1:19) not = "9007199254740992.04"
        move 7 to return-code goback end-if
    display "DECIMAL_COBOL_PACKED_EXACT"
    move 0 to return-code
    goback.
execute-command.
    compute L400-COMMAND-LENGTH = function length(function trim(L400-COMMAND))
    call static "l400_command_buffer" using by reference L400-COMMAND
        by value L400-COMMAND-LENGTH returning L400-CPF
    if L400-CPF not = 0 move 1 to return-code goback end-if.
'''


def cl_source(capacity, expected=None, error=None, area="QGPL/DECAMT"):
    receive = f"RTVDTAARA DTAARA({area}) CLVAR(&VALUE)"
    if error:
        checks = f"""MONMSG MSGID({error}) EXEC(CHGVAR VAR(&CAUGHT) VALUE(1))
IF COND(&CAUGHT *NE 1) THEN(SNDPGMMSG MSG('missing error') MSGTYPE(*ESCAPE))
IF COND(&VALUE *NE '') THEN(SNDPGMMSG MSG('stale decimal') MSGTYPE(*ESCAPE))"""
    else:
        checks = f"IF COND(&VALUE *NE '{expected.ljust(capacity)}') THEN(SNDPGMMSG MSG('inexact decimal') MSGTYPE(*ESCAPE))"
    return f"PGM\nDCL VAR(&VALUE) TYPE(*CHAR) LEN({capacity}) VALUE('stale')\nDCL VAR(&CAUGHT) TYPE(*DEC) LEN(1 0) VALUE(0)\n{receive}\n{checks}\nENDPGM\n"


def prepare(directory, binaries, environment):
    source, c = directory / "decimal.c", directory / "area_decimal_c"
    source.write_text(C_SOURCE)
    subprocess.run(["cc", str(source), "-I", "libl400/include", str(binaries / "libl400.a"), "-lm", "-ldl", "-lpthread", "-o", str(c)], env=environment, capture_output=True, text=True, check=True)
    binaries_out = [c]
    for name, capacity, expected, error in [("area_decimal_cl", 24, "-9007199254740992.03", None), ("area_decimal_denied", 24, None, "CPF0001")]:
        source, binary = directory / (name + ".clp"), directory / name
        source.write_text(cl_source(capacity, expected, error))
        subprocess.run([str(binaries / "clc"), "--input", str(source), "--output", str(binary)], env=environment, capture_output=True, text=True, check=True)
        binaries_out.append(binary)
    return binaries_out


def exercise_authorities(administrator, client, command, close, verify, program, run, container):
    def read(who, name="QGPL/DECAMT"):
        table = command(who, f"RTVDTAARA DTAARA({name})")["tables"][0]
        return dict(zip(table["columns"], table["rows"][0]))

    command(administrator, "CRTDTAARA DTAARA(QGPL/DECAMT) TYPE(*DEC) LEN(18 2) VALUE(-9007199254740992.03)")
    initial = read(administrator)
    verify("decimal exact signed value exposes precision and scale without float", initial == {"TYPE": "*DEC", "LENGTH": "18", "POS": "1", "LEN": "18", "VALUE": "-9007199254740992.03", "PRECISION": "18", "SCALE": "2"})
    peer, identity = client(1001)
    foreign, other_identity = client(65534)
    verify("decimal authority peers have real kernel UID1001 and65534", identity["uid"] == 1001 and other_identity["uid"] == 65534)
    command(peer, "RTVDTAARA DTAARA(QGPL/DECAMT)", False)
    command(foreign, "RTVDTAARA DTAARA(QGPL/DECAMT)", False)
    command(administrator, "GRTOBJAUT OBJ(QGPL/DECAMT) OBJTYPE(*DTAARA) USER(COMPILEUSER) AUT(*USE)")
    verify("decimal USE grants read but not change", read(peer) == initial)
    command(peer, "CHGDTAARA DTAARA(QGPL/DECAMT) VALUE(0)", False)
    result = program("area_decimal_cl")
    verify("decimal CL CHAR projection preserves exact signed value and pads", result.returncode == 0)
    command(administrator, "GRTOBJAUT OBJ(QGPL/DECAMT) OBJTYPE(*DTAARA) USER(COMPILEUSER) AUT(*CHANGE)")
    result = program("area_decimal_c")
    verify("decimal native C checks buffer size cache precision scale and invalid write", result.returncode == 0 and "DECIMAL_C_EXACT" in result.stdout)
    verify("decimal rejected native write leaves committed bytes unchanged", read(peer) == initial)
    command(administrator, "RVKOBJAUT OBJ(QGPL/DECAMT) OBJTYPE(*DTAARA) USER(COMPILEUSER) AUT(*ALL)")
    command(peer, "RTVDTAARA DTAARA(QGPL/DECAMT)", False)
    command(peer, "CHGDTAARA DTAARA(QGPL/DECAMT) VALUE(0)", False)
    verify("decimal revoked CL fails and clears stale value", program("area_decimal_denied").returncode == 0)
    command(administrator, "GRTOBJAUT OBJ(QGPL/DECAMT) OBJTYPE(*DTAARA) USER(COMPILEUSER) AUT(*USE)")
    verify("decimal forged environment never grants foreign read", program("area_decimal_denied", uid=65534).returncode == 0)
    command(peer, "CRTDTAARA DTAARA(QTEMP/DECPRIV) TYPE(*DEC) LEN(4 2) VALUE(1.2)")
    other, _ = client(1001)
    verify("decimal QTEMP belongs only to the creating job", read(peer, "QTEMP/DECPRIV")["VALUE"] == "1.20")
    command(other, "RTVDTAARA DTAARA(QTEMP/DECPRIV)", False)
    close(other)
    run("docker", "exec", "--user", "0:0", container, "/opt/area_decimal_c", "corrupt")
    command(administrator, "RTVDTAARA DTAARA(QGPL/DECAMT)", False)
    command(administrator, "CHGDTAARA DTAARA(QGPL/DECAMT) VALUE(0)", False)
    run("docker", "exec", "--user", "0:0", container, "/opt/area_decimal_c", "check-corrupt")
    verify("decimal noncanonical on-disk value cannot be repaired through change", True)
    run("docker", "exec", "--user", "0:0", container, "/opt/area_decimal_c", "repair-fixture")
    close(peer)
    close(foreign)
    return initial


def verify_reopened(administrator, command, verify, program, expected):
    table = command(administrator, "RTVDTAARA DTAARA(QGPL/DECAMT)")["tables"][0]
    verify("decimal actual restart retains exact type scale value and grants", dict(zip(table["columns"], table["rows"][0])) == expected and program("area_decimal_cl").returncode == 0)


def exercise_postgres(first, second, check):
    first.call("CRTPF", "FILE(QGPL/DECCOLLIDE)")
    before = first.call("DSPPFM", "FILE(QGPL/DECCOLLIDE)")["message"]
    failed = first.call("CRTDTAARA", "DTAARA(QGPL/DECCOLLIDE)", "TYPE(*DEC)", "LEN(18 2)", succeeds=False)
    check("decimal area cannot collide with a live PostgreSQL PF", failed["code"] != "CPF0000" and before == first.call("DSPPFM", "FILE(QGPL/DECCOLLIDE)")["message"])
    first.call("CRTDTAARA", "DTAARA(QGPL/DECINDEP)", "TYPE(*DEC)", "LEN(18 2)", "VALUE(9007199254740992.03)")
    first.sql("BEGIN")
    first.sql("INSERT INTO qgpl.deccollide(key,data) VALUES('PENDING','PRIVATE')")
    for command, args in [
        ("CHGDTAARA", ("DTAARA(QGPL/DECINDEP)", "VALUE(9007199254740992.05)")),
        ("CRTDTAARA", ("DTAARA(QGPL/DECNEW)", "TYPE(*DEC)", "LEN(18 2)")),
    ]:
        failed = first.call(command, *args, succeeds=False)
        check(f"{command} refuses an open transaction", "require an idle SQL job" in failed["message"])
    check("refused decimal mutation leaves committed area unchanged",
          second.call("RTVDTAARA", "DTAARA(QGPL/DECINDEP)")["message"], "9007199254740992.03")
    second.call("RTVDTAARA", "DTAARA(QGPL/DECNEW)", succeeds=False)
    second.call("CHGDTAARA", "DTAARA(QGPL/DECINDEP)", "VALUE(9007199254740992.04)")
    for command in ("DSPDTAARA", "RTVDTAARA"):
        check(f"{command} observes the other job's independent decimal change during SQL",
              first.call(command, "DTAARA(QGPL/DECINDEP)")["message"], "9007199254740992.04")
    check("reading a decimal area preserves uncommitted SQL in its original job",
          "PENDING" in first.sql("SELECT key FROM qgpl.deccollide")
          and "PENDING" not in second.sql("SELECT key FROM qgpl.deccollide"))
    first.sql("ROLLBACK")
    check("rollback removes SQL changes and preserves the independent decimal area journal",
          "PENDING" not in first.sql("SELECT key FROM qgpl.deccollide")
          and first.call("RTVDTAARA", "DTAARA(QGPL/DECINDEP)")["message"] == "9007199254740992.04")

    # Same typed receipt while a cataloged CL CALL shares its caller's SQL job.
    first.call("CRTPF", "FILE(QGPL/DECTYPE)")
    first.call("CRTSRCPF", "FILE(QGPL/DECTYPESRC)")
    source = "PGM\nDCL VAR(&AMOUNT) TYPE(*DEC) LEN(18 2)\nRTVDTAARA DTAARA(QGPL/DECINDEP) CLVAR(&AMOUNT)\nIF COND(&AMOUNT *NE 9007199254740992.04) THEN(SNDPGMMSG MSG('BAD_RECEIPT') MSGTYPE(*ESCAPE))\nRUNSQL SQL('INSERT INTO qgpl.dectype(key,data) VALUES(''TYPED'',''EXACT'')')\nENDPGM\n"
    def compile_member(member, program, text):
        first.call("ADDPFM", "FILE(QGPL/DECTYPESRC)", f"MBR({member})", "SRCTYPE(CLP)")
        revision = first.call("L400SRC", "OP(READ)", "FILE(QGPL/DECTYPESRC)", f"MBR({member})", structured=True)["tables"][0]["rows"][0][1]
        quoted = "'" + text.replace("'", "''") + "'"
        first.call("L400SRC", "OP(WRITE)", "FILE(QGPL/DECTYPESRC)", f"MBR({member})", f"CONTENT({quoted})", f"REVISION({revision})")
        first.call("CRTCLPGM", f"PGM(QGPL/{program})", "SRCFILE(QGPL/DECTYPESRC)", f"SRCMBR({member})")
    compile_member("GOOD", "DECTYPED", source)
    compile_member("BAD", "DECTYPBAD", source.replace("LEN(18 2)", "LEN(20 2)"))
    def count(peer):
        return int(peer.call("STRSQL", "SELECT count(*) FROM qgpl.dectype", structured=True)["tables"][0]["rows"][0][0])
    first.call("STRCMTCTL")
    called = first.call("CALL", "PGM(QGPL/DECTYPED)")
    check("typed decimal CALL retains caller job and writes inside its SQL transaction", called["session"]["job_id"] == first.info["job_id"] and "EXACT" in first.sql("SELECT data FROM qgpl.dectype"))
    check("typed receipt never creates a separate autocommit SQL session", count(second) == 0)
    first.call("ROLLBACK")
    check("caller rollback removes typed CL SQL effect while decimal area remains independent", count(second) == 0 and first.call("RTVDTAARA", "DTAARA(QGPL/DECINDEP)")["message"] == "9007199254740992.04")
    failed = first.call("CALL", "PGM(QGPL/DECTYPBAD)", succeeds=False)
    check("typed receipt mismatch propagates CPF0006 before PostgreSQL write", failed["code"] == "CPF0006" and count(second) == 0)
