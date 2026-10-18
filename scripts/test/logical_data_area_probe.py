"""Logical areas through real sessions/native programs; synthetic data only."""
import subprocess


def prepare(directory, binaries, environment):
    source = directory / "area_logical.clp"
    source.write_text("PGM\nDCL VAR(&FLAG) TYPE(*CHAR) LEN(1) VALUE('X')\nRTVDTAARA DTAARA(QGPL/LGLFLAG) CLVAR(&FLAG)\nMONMSG MSGID(CPF0000) EXEC(SNDPGMMSG MSG('LOGICAL_READ_FAILED'))\nIF COND(&FLAG *EQ '0') THEN(SNDPGMMSG MSG('LOGICAL_CL_ZERO'))\nIF COND(&FLAG *EQ '1') THEN(SNDPGMMSG MSG('LOGICAL_CL_ONE'))\nENDPGM\n")
    cl = directory / "area_logical"
    subprocess.run([str(binaries / "clc"), "--input", str(source), "--output", str(cl)], env=environment, capture_output=True, text=True, check=True)
    source = directory / "area_logical.c"
    source.write_text(r'''
#include <stdint.h>
#include <stdio.h>
#include <string.h>
#include <unistd.h>
#include <sys/xattr.h>
#include "l400_runtime.h"
static int command(const char *s) {return l400_command_buffer((const unsigned char*)s,strlen(s));}
int main(int argc,char **argv) {
 if(argc==2) {
  if(getuid()!=0) return 20;
  const char *path="/data/QGPL/LGLFLAG", *key="user.l400.data_area";
  unsigned char value[8]={'L','4','A','2','L',0,1,'X'};
  if(!strcmp(argv[1],"corrupt")) return setxattr(path,key,value,sizeof(value),0)!=0;
  if(!strcmp(argv[1],"check-corrupt")) {
   unsigned char stored[32];ssize_t n=getxattr(path,key,stored,sizeof(stored));
   return n!=8 || memcmp(value,stored,8);
  }
  if(!strcmp(argv[1],"repair-fixture")) {value[7]='1';return setxattr(path,key,value,sizeof(value),0)!=0;}
  return 21;
 }
 unsigned char kind[4],flag[1];uint32_t size=0;
 if(command("RTVDTAARA DTAARA(QGPL/LGLFLAG)")) return 1;
 if(l400_result_field(0,0,0,kind,sizeof(kind),&size) || size!=4 || memcmp(kind,"*LGL",4)) return 2;
 if(command("CHGDTAARA DTAARA(QGPL/LGLFLAG) VALUE(1)")) return 3;
 if(command("RTVDTAARA DTAARA(QGPL/LGLFLAG)")) return 4;
 if(l400_result_field(0,0,4,flag,sizeof(flag),&size) || size!=1 || flag[0]!='1') return 5;
 if(!command("CHGDTAARA DTAARA(QGPL/LGLFLAG) VALUE(01)")) return 6;
 if(command("RTVDTAARA DTAARA(QGPL/LGLFLAG)")) return 7;
 if(l400_result_field(0,0,4,flag,sizeof(flag),&size) || size!=1 || flag[0]!='1') return 8;
 puts("LOGICAL_C_OK");return 0;
}
''')
    c = directory / "area_logical_c"
    subprocess.run(["cc", str(source), "-I", "libl400/include", str(binaries / "libl400.a"), "-lm", "-ldl", "-lpthread", "-o", str(c)], capture_output=True, text=True, check=True)
    return [cl, c]


def exercise(administrator, client, command, close, verify, program, run, container):
    def read(who, file="QGPL/LGLFLAG"):
        table = command(who, f"RTVDTAARA DTAARA({file})")["tables"][0]
        return dict(zip(table["columns"], table["rows"][0]))

    def grant(level):
        command(administrator, f"GRTOBJAUT OBJ(QGPL/LGLFLAG) OBJTYPE(*DTAARA) USER(COMPILEUSER) AUT({level})")

    command(administrator, "CRTDTAARA DTAARA(QGPL/LGLFLAG) TYPE(*LGL) LEN(1)")
    initial = read(administrator)
    verify("logical default is false with an explicit typed one-byte result", initial == {"TYPE": "*LGL", "LENGTH": "1", "POS": "1", "LEN": "1", "VALUE": "0"})
    displayed = command(administrator, "DSPDTAARA DTAARA(QGPL/LGLFLAG) POS(1) LEN(1)")["tables"][0]
    verify("logical display exposes the same complete typed value", dict(zip(displayed["columns"], displayed["rows"][0])) == initial)
    for raw in ["TYPE(*LGL) LEN(0)", "TYPE(*LGL) LEN(2)", "TYPE(*LGL) LEN(1) VALUE('')", "TYPE(*LGL) LEN(1) VALUE(01)", "TYPE(*DEC) LEN(1)"]:
        command(administrator, "CRTDTAARA DTAARA(QGPL/LGLBAD) " + raw, False)
        command(administrator, "DSPDTAARA DTAARA(QGPL/LGLBAD)", False)
    for raw in ["VALUE('')", "VALUE(01)", "VALUE(TRUE)", "VALUE(*ON)", "VALUE(' 1')", "VALUE('1 ')", "VALUE(2)", "VALUE(0) POS(2)", "VALUE(0) LEN(2)", "VALUE(0) TYPE(*CHAR)"]:
        command(administrator, "CHGDTAARA DTAARA(QGPL/LGLFLAG) " + raw, False)
        verify("logical invalid change leaves the complete value and type intact", read(administrator) == initial)
    for selection in ["POS(0)", "POS(2)", "LEN(0)", "LEN(2)"]:
        command(administrator, "RTVDTAARA DTAARA(QGPL/LGLFLAG) " + selection, False)
    command(administrator, "CHGDTAARA DTAARA(QGPL/LGLFLAG) POS(1) LEN(1) VALUE(1)")
    verify("logical explicit complete range can change the value", read(administrator)["VALUE"] == "1")
    command(administrator, "CHGDTAARA DTAARA(QGPL/LGLFLAG) VALUE(0)")
    command(administrator, "CRTDTAARA DTAARA(QGPL/LGLFLAG) TYPE(*CHAR) LEN(1) VALUE(X)", False)
    verify("logical create collision cannot convert an existing flag", read(administrator) == initial)
    command(administrator, "CRTDTAARA DTAARA(QGPL/LGLCHAR) TYPE(*CHAR) LEN(1) VALUE(0)")
    verify("legacy one-character zero remains CHAR without implicit conversion", read(administrator, "QGPL/LGLCHAR")["TYPE"] == "*CHAR")
    peer, peer_info = client(1001)
    foreign, foreign_info = client(65534)
    verify("logical peers have the actual distinct kernel identities", peer_info["uid"] == 1001 and foreign_info["uid"] == 65534)
    command(peer, "RTVDTAARA DTAARA(QGPL/LGLFLAG)", False)
    command(foreign, "RTVDTAARA DTAARA(QGPL/LGLFLAG)", False)
    grant("*USE")
    verify("logical USE reads the value in an existing authenticated session", read(peer) == initial)
    command(peer, "CHGDTAARA DTAARA(QGPL/LGLFLAG) VALUE(1)", False)
    result = program("area_logical")
    verify("logical actual CL retrieves false into CHAR1 and compares it", result.returncode == 0 and "LOGICAL_CL_ZERO" in result.stdout and "LOGICAL_READ_FAILED" not in result.stdout)
    grant("*CHANGE")
    result = program("area_logical_c")
    verify("logical actual C checks type changes value and uses a one-byte buffer", result.returncode == 0 and "LOGICAL_C_OK" in result.stdout)
    verify("logical C rejects invalid value without changing the last committed value", read(peer)["VALUE"] == "1")
    result = program("area_logical")
    verify("logical actual CL compares the true value", result.returncode == 0 and "LOGICAL_CL_ONE" in result.stdout and "LOGICAL_CL_ZERO" not in result.stdout)
    command(administrator, "RVKOBJAUT OBJ(QGPL/LGLFLAG) OBJTYPE(*DTAARA) USER(COMPILEUSER) AUT(*ALL)")
    command(peer, "RTVDTAARA DTAARA(QGPL/LGLFLAG)", False)
    result = program("area_logical")
    verify("logical revoked CL retrieval clears stale destination and preserves denial", "LOGICAL_READ_FAILED" in result.stdout and "LOGICAL_CL_ONE" not in result.stdout and "LOGICAL_CL_ZERO" not in result.stdout)
    grant("*USE")
    result = program("area_logical", configured=False)
    verify("logical CL has no local fallback without runtime", "LOGICAL_READ_FAILED" in result.stdout and "LOGICAL_CL_ONE" not in result.stdout)
    result = program("area_logical", uid=65534)
    verify("logical forged environment cannot grant foreign UID read access", "LOGICAL_READ_FAILED" in result.stdout and "LOGICAL_CL_ONE" not in result.stdout)
    command(peer, "CRTDTAARA DTAARA(QTEMP/LOCALFLAG) TYPE(*LGL) LEN(1) VALUE(1)")
    other, _ = client(1001)
    verify("logical QTEMP flag belongs only to its creating job", read(peer, "QTEMP/LOCALFLAG")["VALUE"] == "1")
    command(other, "RTVDTAARA DTAARA(QTEMP/LOCALFLAG)", False)
    close(other)
    for mode in ["corrupt", "check-corrupt"]:
        run("docker", "exec", "--user", "0:0", container, "/opt/area_logical_c", mode)
        if mode == "corrupt":
            command(administrator, "DSPDTAARA DTAARA(QGPL/LGLFLAG)", False)
            command(administrator, "CHGDTAARA DTAARA(QGPL/LGLFLAG) VALUE(0)", False)
    verify("logical malformed stored payload fails read and change without repair", True)
    run("docker", "exec", "--user", "0:0", container, "/opt/area_logical_c", "repair-fixture")
    command(administrator, "CRTDTAARA DTAARA(QGPL/LGLAUX) TYPE(*LGL) LEN(1) VALUE(1)")
    command(administrator, "RNMOBJ OBJ(QGPL/LGLAUX) NEWNAME(LGLRENAMED)")
    verify("logical rename preserves type and value", read(administrator, "QGPL/LGLRENAMED")["TYPE"] == "*LGL" and read(administrator, "QGPL/LGLRENAMED")["VALUE"] == "1")
    command(administrator, "DLTOBJ OBJ(QGPL/LGLRENAMED)", False)
    command(administrator, "DLTOBJ OBJ(QGPL/LGLRENAMED) CONFIRM(*YES)")
    command(administrator, "RTVDTAARA DTAARA(QGPL/LGLRENAMED)", False)
    verify("logical deletion requires explicit confirmation", True)
    close(peer)
    close(foreign)
    return read(administrator)


def verify_reopened(administrator, command, verify, program, expected):
    table = command(administrator, "RTVDTAARA DTAARA(QGPL/LGLFLAG)")["tables"][0]
    verify("logical actual runtime restart preserves typed value without consuming it", dict(zip(table["columns"], table["rows"][0])) == expected)
    result = program("area_logical")
    verify("logical CL USE authority and true value survive actual runtime restart", result.returncode == 0 and "LOGICAL_CL_ONE" in result.stdout and "LOGICAL_READ_FAILED" not in result.stdout)
