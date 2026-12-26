"""Actual CL -> C -> COBOL invocation, sharing a job and PostgreSQL transaction."""


def exercise(session, other, check):
    def quote(text):
        return "'" + text.replace("'", "''") + "'"

    session.call("CRTSRCPF", "FILE(QGPL/CALLSRC)")

    def compile(name, kind, source):
        session.call("ADDPFM", "FILE(QGPL/CALLSRC)", f"MBR({name})", f"SRCTYPE({kind})")
        document = session.call("L400SRC", "OP(READ)", "FILE(QGPL/CALLSRC)", f"MBR({name})", structured=True)
        revision = document["tables"][0]["rows"][0][1]
        session.call("L400SRC", "OP(WRITE)", "FILE(QGPL/CALLSRC)", f"MBR({name})", f"CONTENT({quote(source)})", f"REVISION({revision})")
        command = {"C": "CRTPGM", "CLP": "CRTCLPGM", "CBL": "CRTCBLPGM"}[kind]
        session.call(command, f"PGM(QGPL/{name})", "SRCFILE(QGPL/CALLSRC)", f"SRCMBR({name})")

    compile("CALLCOB", "CBL", '''identification division.
program-id. call-child.
data division.
working-storage section.
01 request-text pic x(256) value
 "RUNSQL SQL('UPDATE qgpl.calldata SET amount=amount+0.03')".
01 result-code binary-long unsigned.
procedure division.
 call static "l400_command_buffer" using by reference request-text
  by value size 4 256 returning result-code end-call
 if result-code not = 0 move 1 to return-code stop run end-if
 display "COBOL-SAME-JOB-OK"
 stop run.
''')
    compile("CALLC", "C", r'''
#include <stdint.h>
#include <string.h>
#include <stdlib.h>
#include <unistd.h>
#include <stdio.h>
extern uint32_t l400_command_buffer(const unsigned char*,uint32_t);
extern uint32_t l400_result_field(uint32_t,uint32_t,uint32_t,unsigned char*,uint32_t,uint32_t*);
extern uint32_t l400_call_program(const char*,uint32_t,const char*const*);
extern uint32_t l400_result_message(unsigned char*,uint32_t,uint32_t*);
static int command(const char *s) {
 int code=l400_command_buffer((const unsigned char*)s,strlen(s));
 if(code) { unsigned char text[4096]; uint32_t length=0;
  if(!l400_result_message(text,sizeof(text),&length)) fwrite(text,1,length,stderr);
 }
 return code;
}
int main(int argc,char **argv) {
 if(argc!=2 || strcmp(argv[1],"O'Brien value")) return 20;
 if(getuid()==0 || !getenv("L400_RUNTIME_FD") || getenv("L400_RUNTIME_SOCKET")) return 21;
 if(command("L400RCD OP(CHAIN) ID(SHARED) KEYS('[\"1\"]')")) return 22;
 unsigned char value[128]; uint32_t length=0;
 if(l400_result_field(1,0,2,value,sizeof(value),&length) || length!=19 || memcmp(value,"9007199254740992.01",19)) return 23;
 if(command("RUNSQL SQL('UPDATE qgpl.calldata SET amount=amount+0.02')")) return 24;
 if(l400_call_program("QGPL/CALLCOB",0,0)) return 25;
 return command("CHGCURLIB LIB(QTEMP)");
}
''')
    compile("CALLCL", "CLP", "PGM PARM(&TEXT)\nDCL VAR(&TEXT) TYPE(*CHAR) LEN(128)\nCALL PGM(QGPL/CALLC) PARM(&TEXT)\nSNDPGMMSG MSG('CL-NESTED-CALL-OK')\nENDPGM\n")
    compile("CALLARG", "C", '#include <stdio.h>\nint main(int argc,char **argv) { for(int i=1;i<argc;i++) printf("[%s]",argv[i]); return 0; }\n')
    compile("CALLFAIL", "C", "int main(void) { return 7; }\n")
    compile("CALLRECUR", "CLP", "PGM\nCALL PGM(QGPL/CALLRECUR)\nENDPGM\n")
    compile("CALLSCOPE", "C", r'''
#include <stdint.h>
#include <string.h>
#include <stdio.h>
extern uint32_t l400_command_buffer(const unsigned char*,uint32_t);
extern uint32_t l400_result_field(uint32_t,uint32_t,uint32_t,unsigned char*,uint32_t,uint32_t*);
extern uint32_t l400_call_program(const char*,uint32_t,const char*const*);
static int cmd(const char *s) { return l400_command_buffer((const unsigned char*)s,strlen(s)); }
static int read_value(const char *expected) {
 unsigned char value[128]; uint32_t length=0;
 if(cmd("L400RCD OP(OPEN) ID(SCOPE) FILE(INPUT)")) return 1;
 if(cmd("L400RCD OP(READ) ID(SCOPE)")) return 2;
 if(l400_result_field(1,0,2,value,sizeof(value),&length) || length!=strlen(expected) || memcmp(value,expected,length)) return 3;
 return cmd("L400RCD OP(CLOSE) ID(SCOPE)");
}
int main(int argc,char **argv) {
 if(argc!=2) return 10;
 if(!strcmp(argv[1],"CHILD") || !strcmp(argv[1],"FAIL")) {
  if(cmd("OVRDBF FILE(INPUT) TOFILE(QGPL/SCOPEBASE) MBR(CHILD) OVRSCOPE(*CALLLVL)")) return 11;
  if(read_value("job member")) return 12;
  if(cmd("DLTOVR FILE(INPUT) LVL(*)")) return 13;
  if(read_value("console member")) return 14;
  if(cmd("DLTOVR FILE(INPUT) LVL(*)")==0) return 15;
  if(cmd("OVRDBF FILE(INPUT) TOFILE(QGPL/SCOPEBASE) OVRSCOPE(*CALLLVL)")) return 16;
  if(cmd("OVRDBF FILE(PERSIST) TOFILE(QGPL/SCOPEBASE) OVRSCOPE(*JOB)")) return 17;
  return !strcmp(argv[1],"FAIL") ? 7 : 0;
 }
 if(cmd("OVRDBF FILE(INPUT) TOFILE(QGPL/SCOPEALT) MBR(OUTER) OVRSCOPE(*CALLLVL)")) return 20;
 if(read_value("console member")) return 21;
 const char *arguments[]={!strcmp(argv[1],"ERROR") ? "FAIL" : "CHILD"};
 uint32_t code=l400_call_program("QGPL/CALLSCOPE",1,arguments);
 if((!strcmp(argv[1],"ERROR")) != (code!=0)) return 22;
 if(read_value("console member")) return 23;
 if(cmd("DSPOVR FILE(INPUT) LVL(*) MRGOVR(*NO)")) return 24;
 unsigned char value[128]; uint32_t length=0;
 if(l400_result_field(0,0,5,value,sizeof(value),&length) || length!=1 || value[0]!='2') return 25;
 if(l400_result_field(0,1,0,value,sizeof(value),&length)!=2) return 26;
 if(cmd("DSPOVR FILE(INPUT) LVL(2) MRGOVR(*YES)")) return 27;
 if(l400_result_field(0,0,2,value,sizeof(value),&length) || length!=7 || memcmp(value,"CONSOLE",7)) return 28;
 puts("CALL-SCOPES-OK");
 return 0;
}
''')
    before = session.call("SESSION")["session"]["job_id"]
    session.call("CRTPF", "FILE(QGPL/CALLDATA)", "FIELDS(ID:INT,AMOUNT:DEC:20:2)", "KEY(ID)")
    session.write("QGPL/CALLDATA", {"ID": "1", "AMOUNT": "0.00"})
    session.call("L400RCD", "OP(OPEN)", "ID(SHARED)", "FILE(QGPL/CALLDATA)")
    session.call("STRCMTCTL")
    session.sql("UPDATE qgpl.calldata SET amount=9007199254740992.01")
    response = session.call("CALL", "PGM(QGPL/CALLCL)", "PARM('O''Brien value')")
    check("CALL CL to C to COBOL returns output", "CL-NESTED-CALL-OK" in response["message"] and "COBOL-SAME-JOB-OK" in response["message"])
    check("CALL preserves calling job identity", response["session"]["job_id"], before)
    check("nested CALL library changes remain in the job", response["session"]["current_library"], "QTEMP")
    check("native children share caller cursor and uncommitted exact decimal", "9007199254740992.06" in session.sql("SELECT amount FROM qgpl.calldata"))
    check("another job cannot see uncommitted called-program changes", "9007199254740992" not in other.sql("SELECT amount FROM qgpl.calldata"))
    session.call("ROLLBACK")
    check("caller rollback includes changes from both child languages", "9007199254740992" not in session.sql("SELECT amount FROM qgpl.calldata"))
    session.call("STRCMTCTL")
    session.sql("UPDATE qgpl.calldata SET amount=9007199254740992.01")
    session.call("CALL", "PGM(QGPL/CALLCL)", "PARM('O''Brien value')")
    session.call("COMMIT")
    check("caller commit publishes called-program changes", "9007199254740992.06" in other.sql("SELECT amount FROM qgpl.calldata"))
    result = session.call("CALL", "PGM(QGPL/CALLARG)", "PARM('two words' '' 'O''Brien' '$(printf injected)')")
    check("CALL character arguments preserve spaces, empties and shell text", "[two words][][O'Brien][$(printf injected)]" in result["message"])
    failed = session.call("CALL", "PGM(QGPL/CALLFAIL)", succeeds=False)
    check("nonzero native exit produces an error", "7" in failed["message"])
    check("job remains usable after program error", session.call("SESSION")["session"]["job_id"], before)
    failed = session.call("CALL", "PGM(QGPL/CALLRECUR)", succeeds=False)
    if "nesting depth" not in failed["message"]:
        raise AssertionError(f"recursive CALL diagnostic: {failed['message'][-480:]!r}")
    check("recursive CALL is bounded and propagates diagnostics", "16" in failed["message"])
    resumed = session.call("CALL", "PGM(QGPL/CALLARG)", "PARM('after depth')")
    check("recursive failure unwinds the depth of the original job",
          resumed["session"]["job_id"] == before and "[after depth]" in resumed["message"])
    for args in [("PGM(QGPL/CALLSRC)",), ("PGM(QGPL/MISSING)",), ("PGM(QGPL/CALLARG)", "BAD(X)"), ("PGM(QGPL/CALLARG)", "PARM('" + "x" * 4097 + "')")]:
        session.call("CALL", *args, succeeds=False)
    check("CALL rejects invalid objects and arguments", True)
    session.call("L400RCD", "OP(CLOSE)", "ID(SHARED)")
    session.call("CHGCURLIB", "LIB(QGPL)")

    for file in ["SCOPEBASE", "SCOPEALT"]:
        session.call("CRTPF", f"FILE(QGPL/{file})")
    for file, member, value in [("SCOPEBASE", "JOBMEM", "job member"), ("SCOPEBASE", "CHILD", "child member"), ("SCOPEALT", "CONSOLE", "console member"), ("SCOPEALT", "OUTER", "outer member")]:
        session.call("ADDPFM", f"FILE(QGPL/{file})", f"MBR({member})")
        session.write(f"QGPL/{file}", {"KEY": "1", "DATA": value}, f"MBR({member})")
    session.call("OVRDBF", "FILE(SCOPEBASE)", "MBR(JOBMEM)", "OVRSCOPE(*JOB)")
    session.call("OVRDBF", "FILE(SCOPEALT)", "MBR(CONSOLE)", "OVRSCOPE(*CALLLVL)")
    for mode in ["NORMAL", "ERROR"]:
        response = session.call("CALL", "PGM(QGPL/CALLSCOPE)", f"PARM({mode})")
        check(f"nested call overrides merge and unwind after {mode}", "CALL-SCOPES-OK" in response["message"])
        rows = session.call("DSPOVR", "LVL(*)", structured=True)["tables"][0]["rows"]
        check(f"call return removes temporary overrides after {mode}", not any(row[0] == "INPUT" for row in rows))
        check(f"job override from child survives return after {mode}", any(row[0] == "PERSIST" and row[3] == "*JOB" for row in rows))
        check(f"console override survives return after {mode}", any(row[0] == "SCOPEALT" and row[5] == "1" for row in rows))
        session.call("DLTOVR", "FILE(PERSIST)", "LVL(*JOB)")
    session.call("DLTOVR", "FILE(*ALL)", "LVL(*)")
    session.call("DLTOVR", "FILE(*ALL)", "LVL(*JOB)")
