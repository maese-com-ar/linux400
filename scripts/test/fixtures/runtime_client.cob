identification division.
program-id. runtime-client.
environment division.
configuration section.
repository. function all intrinsic.
data division.
working-storage section.
copy "l400-runtime.cpy".
01 amount usage comp-3 pic s9(16)v99 value 9007199254740992.01.
01 amount-text pic 9(16).99.
01 small-field pic x(2) value "??".
procedure division.
    add 0.02 to amount
    move amount to amount-text
    move "CRTPF FILE(QTEMP/COBWORK) " &
         "FIELDS(ID:CHAR:12,AMOUNT:DEC:20:2) KEY(ID)" to L400-COMMAND
    perform execute-command
    move "STRCMTCTL" to L400-COMMAND
    perform execute-command
    call static "cobol_record" using
        by reference amount-text by value size 4 19
        returning L400-CPF
    end-call
    if L400-CPF not = 0 perform fail-program end-if
    move "OVRDBF FILE(COBINPUT) TOFILE(QTEMP/COBWORK) " &
         "OVRSCOPE(*JOB)" to L400-COMMAND
    perform execute-command
    move "L400RCD OP(OPEN) ID(COB) FILE(COBINPUT)"
        to L400-COMMAND
    perform execute-command
    move 'L400RCD OP(CHAIN) ID(COB) KEYS(''["COMMIT"]'')'
        to L400-COMMAND
    perform execute-command
    call static "l400_result_field" using
        by value size 4 1 0 2 by reference L400-RESULT
        by value size 4 L400-RESULT-CAPACITY
        by reference L400-RESULT-LENGTH
        returning L400-RESULT-STATUS
    end-call
    if not L400-VALUE or numval(L400-RESULT) not = amount
        perform fail-program
    end-if
    move "L400RCD OP(CLOSE) ID(COB)" to L400-COMMAND
    perform execute-command
    move "DLTOVR FILE(COBINPUT) LVL(*JOB)" to L400-COMMAND
    perform execute-command
    display "PASS COBOL job file override"
    display "PASS COBOL native record cursor"
    *> QTEMP uses a private schema; resolve via the job library list.
    move "CHGCURLIB LIB(QTEMP)" to L400-COMMAND
    perform execute-command
    move "RUNSQL SQL('SELECT amount, NULL::text, '''' " &
         "FROM cobwork')" to L400-COMMAND
    perform execute-command
    call static "l400_result_field" using
        by value size 4 0 0 0 by reference small-field
        by value size 4 2 by reference L400-RESULT-LENGTH
        returning L400-RESULT-STATUS
    end-call
    if not L400-BUFFER-SMALL or small-field not = "??"
        perform fail-program
    end-if
    call static "l400_result_field" using
        by value size 4 0 0 0 by reference L400-RESULT
        by value size 4 L400-RESULT-CAPACITY
        by reference L400-RESULT-LENGTH
        returning L400-RESULT-STATUS
    end-call
    if not L400-VALUE or numval(L400-RESULT) not = amount
        perform fail-program
    end-if
    call static "l400_result_field" using
        by value size 4 0 0 1 by reference L400-RESULT
        by value size 4 L400-RESULT-CAPACITY
        by reference L400-RESULT-LENGTH
        returning L400-RESULT-STATUS
    end-call
    if not L400-NULL perform fail-program end-if
    call static "l400_result_field" using
        by value size 4 0 0 2 by reference L400-RESULT
        by value size 4 L400-RESULT-CAPACITY
        by reference L400-RESULT-LENGTH
        returning L400-RESULT-STATUS
    end-call
    if not L400-VALUE or L400-RESULT-LENGTH not = 0
        perform fail-program
    end-if
    move "RUNSQL SQL('INSERT INTO qgpl.cobresult(id,amount) " &
         "SELECT id,amount FROM cobwork')" to L400-COMMAND
    perform execute-command
    move "COMMIT" to L400-COMMAND
    perform execute-command
    move "STRCMTCTL" to L400-COMMAND
    perform execute-command
    move "RUNSQL SQL('UPDATE qgpl.cobresult SET amount=0')"
        to L400-COMMAND
    perform execute-command
    move "RUNSQL SQL('SELECT 1/0')" to L400-COMMAND
    perform invoke-command
    if L400-CPF = 0 perform fail-program end-if
    call static "l400_result_message" using
        by reference L400-RESULT by value size 4 L400-RESULT-CAPACITY
        by reference L400-RESULT-LENGTH
        returning L400-RESULT-STATUS
    end-call
    if not L400-VALUE or L400-RESULT-LENGTH = 0
        perform fail-program
    end-if
    move "ROLLBACK" to L400-COMMAND
    perform execute-command
    move "RUNSQL SQL('SELECT amount FROM qgpl.cobresult')"
        to L400-COMMAND
    perform execute-command
    call static "l400_result_field" using
        by value size 4 0 0 0 by reference L400-RESULT
        by value size 4 L400-RESULT-CAPACITY
        by reference L400-RESULT-LENGTH
        returning L400-RESULT-STATUS
    end-call
    if not L400-VALUE or numval(L400-RESULT) not = amount
        perform fail-program
    end-if
    move "STRCMTCTL" to L400-COMMAND
    perform execute-command
    move "RUNSQL SQL('INSERT INTO qgpl.cobresult(id,amount) " &
         "VALUES(''EXIT'',0)')" to L400-COMMAND
    perform execute-command
    display "PASS COBOL exact decimal, C call, results and rollback"
    move 0 to return-code
    goback.
invoke-command.
    move length(trim(L400-COMMAND trailing)) to L400-COMMAND-LENGTH
    call static "l400_command_buffer" using
        by reference L400-COMMAND by value size 4 L400-COMMAND-LENGTH
        returning L400-CPF
    end-call.
execute-command.
    perform invoke-command
    if L400-CPF not = 0 perform fail-program end-if.
fail-program.
    display "FAIL COBOL CPF=" L400-CPF " CMD=" trim(L400-COMMAND)
    move 1 to return-code
    stop run.
