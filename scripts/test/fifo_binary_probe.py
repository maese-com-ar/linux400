"""Synthetic FIFO binary fixtures; C and COBOL use the existing cached result ABI."""

C_SOURCE = r'''
#include <stdint.h>
#include <stdio.h>
#include <string.h>
#include "l400_runtime.h"
static unsigned int command(const char *text) {
    return l400_command_buffer((const unsigned char*)text,(uint32_t)strlen(text));
}
static int filled(const unsigned char *p,unsigned int n) {
    for(unsigned int i=0;i<n;i++) if(p[i]!=0xa5) return 0;
    return 1;
}
int main(int argc,char **argv) {
    if(argc!=2) return 90;
    unsigned char raw[260];memset(raw,0xa5,sizeof(raw));uint32_t length=99;
    const char *receive="RCVDTAQ DTAQ(QGPL/FIFOABI) RCVFMT(*HEX) MAXLEN(256)";
    if(!strcmp(argv[1],"disconnect")) {
        if(!command(receive) || !command(receive)) return 20;
        if(l400_result_hex_field(0,0,4,raw,sizeof(raw),&length)!=2 || length || !filled(raw,sizeof(raw))) return 21;
        puts("FIFO_C_DISCONNECT_NO_REPLAY");return 0;
    }
    if(!strcmp(argv[1],"limit")) {
        if(command("RCVDTAQ DTAQ(QGPL/FIFOABI) RCVFMT(*HEX) MAXLEN(255)")!=1) return 10;
        if(l400_result_hex_field(0,0,4,raw,sizeof(raw),&length)!=2 || length || !filled(raw,sizeof(raw))) return 11;
    }
    if(!strcmp(argv[1],"empty")) {
        if(command("RCVDTAQ DTAQ(QGPL/FIFOABI) RCVFMT(*HEX) MAXLEN(0)")) return 12;
        if(l400_result_hex_field(0,0,4,NULL,0,&length) || length) return 13;
        if(l400_result_hex_field(0,0,4,raw,sizeof(raw),&length) || length || !filled(raw,sizeof(raw))) return 14;
        puts("FIFO_C_EMPTY");return 0;
    }
    if(command(receive)) return 1;
    if(l400_result_hex_field(0,0,4,NULL,0,&length)!=3 || length!=256) return 2;
    if(l400_result_hex_field(0,0,4,raw,255,&length)!=3 || length!=256 || !filled(raw,sizeof(raw))) return 3;
    for(int retry=0;retry<3;retry++) {
        if(l400_result_hex_field(0,0,4,raw,256,&length) || length!=256) return 4;
        for(unsigned int i=0;i<256;i++) if(raw[i]!=i) return 5;
        if(!filled(raw+256,4) || l400_last_cpf_code()) return 6;
    }
    puts("FIFO_C_BYTES_CACHED");return 0;
}
'''

COBOL_EMPTY_SOURCE = '''identification division.
program-id. fifo-empty.
data division.
working-storage section.
copy "l400-runtime.cpy".
01 raw-bytes pic x(8) value all "#".
procedure division.
    move "RCVDTAQ DTAQ(QGPL/FIFOABI) RCVFMT(*HEX) MAXLEN(0)" to L400-COMMAND
    compute L400-COMMAND-LENGTH = function length(function trim(L400-COMMAND))
    call static "l400_command_buffer" using by reference L400-COMMAND
        by value L400-COMMAND-LENGTH returning L400-CPF
    if L400-CPF not = 0 move 1 to return-code goback end-if
    call static "l400_result_hex_field" using
        by value size 4 0 by value size 4 0 by value size 4 4
        by reference raw-bytes by value size 4 0
        by reference L400-RESULT-LENGTH returning L400-RESULT-STATUS
    if not L400-VALUE or L400-RESULT-LENGTH not = 0
        or raw-bytes not = all "#" move 2 to return-code goback end-if
    display "FIFO_COBOL_EMPTY"
    move 0 to return-code
    goback.
'''

def cl_source(capacity, expected_hex=None, expected_error=None, maximum=None):
    """Use actual generated variables and MONMSG, including stale-output sentinels."""
    receive = "RCVDTAQ DTAQ(QGPL/FIFOABI) RCVFMT(*HEX) HEXVAR(&HEX) LENVAR(&N)"
    if maximum is not None:
        receive += f" MAXLEN({maximum})"
    checks = []
    if expected_error:
        receive += f"\nMONMSG MSGID({expected_error}) EXEC(CHGVAR VAR(&CAUGHT) VALUE(1))"
        checks += ["IF COND(&CAUGHT *NE 1) THEN(SNDPGMMSG MSG('missing monitor') MSGTYPE(*ESCAPE))",
                   "IF COND(&N *NE -1) THEN(SNDPGMMSG MSG('stale length') MSGTYPE(*ESCAPE))",
                   f"IF COND(&HEX *NE '{' ' * capacity}') THEN(SNDPGMMSG MSG('stale bytes') MSGTYPE(*ESCAPE))"]
    else:
        checks += [f"IF COND(&N *NE {len(expected_hex)//2}) THEN(SNDPGMMSG MSG('length') MSGTYPE(*ESCAPE))",
                   f"IF COND(&HEX *NE '{expected_hex.ljust(capacity)}') THEN(SNDPGMMSG MSG('bytes') MSGTYPE(*ESCAPE))"]
    return f"""PGM
DCL VAR(&HEX) TYPE(*CHAR) LEN({capacity}) VALUE('{'stale'[:capacity]}')
DCL VAR(&N) TYPE(*DEC) LEN(5) VALUE(99)
DCL VAR(&CAUGHT) TYPE(*DEC) LEN(1 0) VALUE(0)
{receive}
{chr(10).join(checks)}
ENDPGM
"""


def exercise_fifo_authorities(administrator, sender, operator, command, verify):
    queue = "QGPL/FIFOAUTH"
    command(administrator, f"CRTDTAQ DTAQ({queue})")
    command(administrator, f"GRTOBJAUT OBJ({queue}) OBJTYPE(*DTAQ) USER(*PUBLIC) AUT(*EXCLUDE)")
    command(administrator, f"GRTOBJAUT OBJ({queue}) OBJTYPE(*DTAQ) USER(COMPILEUSER) AUT(*CHANGE)")
    command(administrator, f"GRTOBJAUT OBJ({queue}) OBJTYPE(*DTAQ) USER(NOBODY) AUT(*USE)")
    received = command(sender, f"SNDDTAQ DTAQ({queue}) DATAHEX('')")
    verify("FIFO binary sender is actual UID1001", received["session"]["uid"] == 1001)
    received = command(sender, f"RCVDTAQ DTAQ({queue}) RCVFMT(*HEX) MAXLEN(0)")
    verify("FIFO empty is successful with zero length and explicit hex", received["tables"][0]["rows"][0][3:5] == ["0", ""])
    payload = bytes(range(256)).hex()
    command(sender, f"SNDDTAQ DTAQ({queue}) DATAHEX({payload})")
    initial = command(operator, f"DSPDTAQ DTAQ({queue})")
    verify("FIFO USE observer has actual kernel UID65534", initial["session"]["uid"] == 65534)
    verify("FIFO USE view preserves all256 raw bytes", initial["tables"][1]["rows"][0][2] == payload)
    consume = f"RCVDTAQ DTAQ({queue}) RCVFMT(*HEX)"
    command(operator, consume, False)
    command(operator, f"SNDDTAQ DTAQ({queue}) DATAHEX(ff)", False)
    command(sender, consume + " MAXLEN(255)", False)
    command(sender, consume + " OBJID(wrong)", False)
    command(administrator, f"RVKOBJAUT OBJ({queue}) OBJTYPE(*DTAQ) USER(COMPILEUSER) AUT(*ALL)")
    command(sender, consume, False)
    command(sender, f"SNDDTAQ DTAQ({queue}) DATAHEX(ff)", False)
    command(administrator, f"GRTOBJAUT OBJ({queue}) OBJTYPE(*DTAQ) USER(COMPILEUSER) AUT(*CHANGE)")
    command(administrator, f"RVKOBJAUT OBJ({queue}) OBJTYPE(*DTAQ) USER(NOBODY) AUT(*ALL)")
    command(operator, f"DSPDTAQ DTAQ({queue})", False)
    command(administrator, f"GRTOBJAUT OBJ({queue}) OBJTYPE(*DTAQ) USER(NOBODY) AUT(*USE)")
    after = command(operator, f"DSPDTAQ DTAQ({queue})")
    verify("FIFO authority changes wrong ID and head limit preserve exact entry without consuming", after["tables"] == initial["tables"])
    return initial["tables"]


def verify_fifo_reopened(sender, operator, command, verify, expected):
    reopened = command(operator, "DSPDTAQ DTAQ(QGPL/FIFOAUTH)")
    verify("FIFO actual restart preserves ID sequence and binary data for USE observer", reopened["tables"] == expected)
    receipt = command(sender, "RCVDTAQ DTAQ(QGPL/FIFOAUTH) RCVFMT(*HEX)")["tables"][0]["rows"][0]
    verify("FIFO CHANGE receipt consumes persisted entry once", receipt[1] == expected[0]["rows"][0][1] and receipt[2] == expected[1]["rows"][0][0] and receipt[4] == expected[1]["rows"][0][2])
    command(sender, "RCVDTAQ DTAQ(QGPL/FIFOAUTH) RCVFMT(*HEX)", False)
