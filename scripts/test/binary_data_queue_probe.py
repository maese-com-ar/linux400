"""Synthetic keyed binary payload/ABI probes; no installed/full claim."""

C_SOURCE = r'''
#include <ctype.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>
#include "l400_runtime.h"
static int command(const char *text) {
    return l400_command_buffer((const unsigned char*)text, (uint32_t)strlen(text));
}
static int untouched(const unsigned char *bytes, size_t size) {
    for (size_t i=0;i<size;i++) if(bytes[i]!=0xa5) return 0;
    return 1;
}
int main(int argc,char **argv) {
    if(argc!=3 || !*argv[2] || strlen(argv[2])>128) return 90;
    for(const unsigned char *p=(const unsigned char*)argv[2];*p;p++)
        if(!isalnum(*p) && *p!='-' && *p!='_') return 91;
    char request[1024];
    if(!strcmp(argv[1],"send")) {
        char hex[513];
        for(unsigned int i=0;i<256;i++) snprintf(hex+2*i,3,"%02x",i);
        int count=snprintf(request,sizeof(request),"SNDDTAQ DTAQ(QGPL/BINABI) KEYHEX(01) DATAHEX(%s) OBJID(%s)",hex,argv[2]);
        if(count<0 || count>=(int)sizeof(request) || command(request)) return 15;
        puts("BINARY_C_SEND_OK");return 0;
    }
    int consume=!strcmp(argv[1],"consume");
    if(!consume && strcmp(argv[1],"peek")) return 92;
    int count=snprintf(request,sizeof(request),
        "RCVDTAQ DTAQ(QGPL/BINABI) KEYHEX(%s) KEYORDER(%s) PEEK(%s) OBJID(%s)",
        consume?"01":"80",consume?"EQ":"LE",consume?"*NO":"*YES",argv[2]);
    if(count<0 || count>=(int)sizeof(request) || command(request)) return 1;
    unsigned char buffer[260];memset(buffer,0xa5,sizeof(buffer));uint32_t length=99;
    if(l400_result_hex_field(0,0,7,NULL,0,&length)!=3 || length!=256) return 2;
    if(l400_result_hex_field(0,0,7,buffer,255,&length)!=3 || length!=256 || !untouched(buffer,sizeof(buffer))) return 3;
    for(int repetition=0;repetition<2;repetition++) {
        if(l400_result_hex_field(0,0,7,buffer,256,&length) || length!=256) return 4;
        for(unsigned int i=0;i<256;i++) if(buffer[i]!=i) return 5;
        if(!untouched(buffer+256,4)) return 6;
    }
    unsigned char key=0;
    if(l400_result_hex_field(0,0,4,&key,1,&length) || length!=1 || key!=1) return 7;
    if(l400_result_hex_field(0,0,3,&key,1,&length) || length!=1 || key!=(consume?1:128)) return 8;
    if(l400_last_cpf_code()!=0) return 9;
    if(consume) {puts("BINARY_C_CONSUME_OK");return 0;}
    if(command("SNDDTAQ DTAQ(QGPL/BINABI) KEYHEX(01) DATAHEX(0g)")!=6) return 10;
    memset(buffer,0xa5,sizeof(buffer));length=99;
    if(l400_result_hex_field(0,0,7,buffer,sizeof(buffer),&length)!=2 || length || !untouched(buffer,sizeof(buffer)) || l400_last_cpf_code()!=6) return 11;
    if(command("CRTDTAARA DTAARA(QTEMP/HEXBAD) TYPE(*CHAR) LEN(2) VALUE(gg)")) return 12;
    if(command("RTVDTAARA DTAARA(QTEMP/HEXBAD)")) return 13;
    if(l400_result_hex_field(0,0,4,buffer,sizeof(buffer),&length)!=5 || length || !untouched(buffer,sizeof(buffer)) || l400_last_cpf_code()!=0) return 14;
    puts("BINARY_C_PEEK_OK");return 0;
}
'''

COBOL_SOURCE = '''identification division.
program-id. binary-queue-probe.
data division.
working-storage section.
copy "l400-runtime.cpy".
01 raw-bytes pic x(256).
01 byte-index binary-long unsigned.
procedure division.
    move "RCVDTAQ DTAQ(QGPL/BINABI) KEYHEX(01) PEEK(*NO) OBJID(@ID@)"
        to L400-COMMAND
    compute L400-COMMAND-LENGTH = function length(function trim(L400-COMMAND))
    call static "l400_command_buffer" using by reference L400-COMMAND
        by value L400-COMMAND-LENGTH returning L400-CPF
    if L400-CPF not = 0 move 1 to return-code goback end-if
    move all "#" to raw-bytes
    move 255 to L400-RESULT-CAPACITY
    call static "l400_result_hex_field" using
        by value size 4 0 by value size 4 0 by value size 4 7
        by reference raw-bytes by value L400-RESULT-CAPACITY
        by reference L400-RESULT-LENGTH returning L400-RESULT-STATUS
    if not L400-BUFFER-SMALL or L400-RESULT-LENGTH not = 256
        or raw-bytes not = all "#"
        move 2 to return-code goback
    end-if
    move 256 to L400-RESULT-CAPACITY
    call static "l400_result_hex_field" using
        by value size 4 0 by value size 4 0 by value size 4 7
        by reference raw-bytes by value L400-RESULT-CAPACITY
        by reference L400-RESULT-LENGTH returning L400-RESULT-STATUS
    if not L400-VALUE or L400-RESULT-LENGTH not = 256
        move 3 to return-code goback
    end-if
    perform varying byte-index from 1 by 1 until byte-index > 256
        if function ord(raw-bytes(byte-index:1)) not = byte-index
            move 4 to return-code goback
        end-if
    end-perform
    call static "l400_last_cpf_code" returning L400-CPF
    if L400-CPF not = 0 move 5 to return-code goback end-if
    move "CRTDTAARA DTAARA(QTEMP/CBLHEX) TYPE(*CHAR) LEN(2) VALUE(gg)"
        to L400-COMMAND
    compute L400-COMMAND-LENGTH = function length(function trim(L400-COMMAND))
    call static "l400_command_buffer" using by reference L400-COMMAND
        by value L400-COMMAND-LENGTH returning L400-CPF
    if L400-CPF not = 0 move 6 to return-code goback end-if
    move "RTVDTAARA DTAARA(QTEMP/CBLHEX)" to L400-COMMAND
    compute L400-COMMAND-LENGTH = function length(function trim(L400-COMMAND))
    call static "l400_command_buffer" using by reference L400-COMMAND
        by value L400-COMMAND-LENGTH returning L400-CPF
    if L400-CPF not = 0 move 7 to return-code goback end-if
    move all "#" to raw-bytes
    call static "l400_result_hex_field" using
        by value size 4 0 by value size 4 0 by value size 4 4
        by reference raw-bytes by value L400-RESULT-CAPACITY
        by reference L400-RESULT-LENGTH returning L400-RESULT-STATUS
    if not L400-HEX-INVALID or L400-RESULT-LENGTH not = 0
        or raw-bytes not = all "#"
        move 8 to return-code goback
    end-if
    call static "l400_last_cpf_code" returning L400-CPF
    if L400-CPF not = 0 move 9 to return-code goback end-if
    display "BINARY_COBOL_CONSUME_OK"
    move 0 to return-code
    goback.
'''


def exercise_authorities(administrator, sender, operator, command, verify):
    queue = "QGPL/BINAUTH"
    payload = bytes(range(256)).hex()
    command(administrator, f"CRTDTAQ DTAQ({queue}) SEQ(*KEYED) KEYLEN(1)")
    # Legacy DTAQ creation inherits PUBLIC USE. This synthetic fixture needs
    # an explicit private baseline to test removal of the users' own grants.
    command(administrator, f"GRTOBJAUT OBJ({queue}) OBJTYPE(*DTAQ) USER(*PUBLIC) AUT(*EXCLUDE)")
    command(administrator, f"GRTOBJAUT OBJ({queue}) OBJTYPE(*DTAQ) USER(COMPILEUSER) AUT(*CHANGE)")
    command(administrator, f"GRTOBJAUT OBJ({queue}) OBJTYPE(*DTAQ) USER(NOBODY) AUT(*USE)")
    sent = command(sender, f"SNDDTAQ DTAQ({queue}) KEYHEX(01) DATAHEX({payload.upper()})")
    verify("binary DTAQ sender has real kernel UID1001 despite forged environment", sent["session"]["uid"] == 1001)
    peek = f"RCVDTAQ DTAQ({queue}) KEYHEX(01) PEEK(*YES)"

    def row(response):
        table = response["tables"][0]
        return dict(zip(table["columns"], table["rows"][0]))

    peeked = command(operator, peek)
    verify("binary DTAQ read-only peer has real kernel UID65534", peeked["session"]["uid"] == 65534)
    initial = row(peeked)
    verify("binary DTAQ USE peer receives all256 exact bytes in existing keyed receipt", initial["DATA_HEX"] == payload and initial["LENGTH"] == "256")
    command(operator, f"SNDDTAQ DTAQ({queue}) KEYHEX(01) DATAHEX(ff)", False)
    command(operator, f"RCVDTAQ DTAQ({queue}) KEYHEX(01)", False)
    for raw in ["DATAHEX(0)", "DATAHEX(0g)", "DATAHEX('')", "DATAHEX('00 ')", "MSG(text) DATAHEX(00)"]:
        command(sender, f"SNDDTAQ DTAQ({queue}) KEYHEX(01) {raw}", False)
    command(sender, f"SNDDTAQ DTAQ({queue}) KEYHEX(01) DATAHEX(ff) OBJID(changed)", False)
    command(administrator, f"RVKOBJAUT OBJ({queue}) OBJTYPE(*DTAQ) USER(COMPILEUSER) AUT(*ALL)")
    command(sender, peek, False)
    command(sender, f"SNDDTAQ DTAQ({queue}) KEYHEX(01) DATAHEX(ff)", False)
    command(administrator, f"GRTOBJAUT OBJ({queue}) OBJTYPE(*DTAQ) USER(COMPILEUSER) AUT(*CHANGE)")
    command(administrator, f"RVKOBJAUT OBJ({queue}) OBJTYPE(*DTAQ) USER(NOBODY) AUT(*ALL)")
    command(operator, peek, False)
    command(administrator, f"GRTOBJAUT OBJ({queue}) OBJTYPE(*DTAQ) USER(NOBODY) AUT(*USE)")
    view = command(sender, f"DSPDTAQ DTAQ({queue}) KEYHEX(01)")
    verify("binary DTAQ malformed input authority revocation and changed ID leave one exact entry", row(view)["COUNT"] == "1" and row(command(operator, peek)) == initial)
    return initial


def verify_reopened(sender, operator, command, verify, expected):
    source = "RCVDTAQ DTAQ(QGPL/BINAUTH) KEYHEX(01)"
    response = command(operator, source + " PEEK(*YES)")
    table = response["tables"][0]
    verify("binary DTAQ actual runtime restart preserves exact bytes ID and sequence", dict(zip(table["columns"], table["rows"][0])) == expected)
    response = command(sender, source)
    table = response["tables"][0]
    received = dict(zip(table["columns"], table["rows"][0]))
    verify("binary DTAQ consuming receipt returns exact bytes once after restart", received["DATA_HEX"] == expected["DATA_HEX"] and received["SEQUENCE"] == expected["SEQUENCE"] and received["PEEK"] == "*NO")
    command(sender, source, False)
