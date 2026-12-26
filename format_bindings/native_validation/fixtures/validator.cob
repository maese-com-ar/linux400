identification division.
program-id. validate-cob.
environment division.
configuration section.
repository. function all intrinsic.
data division.
working-storage section.
copy "response_storage.cpy".
copy "main_record.cpy".
copy "main_storage.cpy".
copy "row_record.cpy".
copy "row_storage.cpy".
copy "verd_record.cpy".
copy "verd_storage.cpy".
01 negative-value pic 9.
01 verdict-field pic x(10).
01 verdict-field-length binary-long unsigned.
linkage section.
copy "response_record.cpy".
01 candidate-length binary-long unsigned.
01 row-context binary-long unsigned.
*> Only capacity bytes belong to the caller. Access after capacity check.
01 output-record pic x(8192).
01 output-capacity binary-long unsigned.
01 written-length binary-long unsigned.
01 call-counter binary-long unsigned.
procedure division using RESP-RECORD candidate-length row-context
    output-record output-capacity written-length call-counter.
    add 1 to call-counter end-add
    move candidate-length to RESP-LENGTH
    perform RESP-CHECK
    if RESP-STATUS not = 0 goback returning RESP-STATUS end-if
    move 0 to negative-value verdict-field-length
    move spaces to verdict-field
    if row-context = 65535
        perform RESP-GET-MAIN
        if RESP-STATUS not = 0 goback returning RESP-STATUS end-if
        move RESP-VALUE(1:RESP-VALUE-LENGTH) to MAIN-RECORD
        perform MAIN-GET-AMOUNT
        if MAIN-STATUS not = 0 goback returning MAIN-STATUS end-if
        if MAIN-VALUE(1:1) = "-"
            move 1 to negative-value move "AMOUNT" to verdict-field
            move 6 to verdict-field-length
        end-if
    else
        move row-context to RESP-INDEX
        perform RESP-GET-ROW
        if RESP-STATUS not = 0 goback returning RESP-STATUS end-if
        move RESP-VALUE(1:RESP-VALUE-LENGTH) to ROW-RECORD
        perform ROW-GET-QTY
        if ROW-STATUS not = 0 goback returning ROW-STATUS end-if
        if ROW-VALUE(1:1) = "-"
            move 1 to negative-value move "QTY" to verdict-field
            move 3 to verdict-field-length
        end-if
    end-if
    perform VERD-INIT
    move "0" to VERD-VALUE move 1 to VERD-LENGTH
    if negative-value = 1 move "1" to VERD-VALUE end-if
    perform VERD-SET-REJECT
    if VERD-STATUS not = 0 goback returning VERD-STATUS end-if
    move verdict-field to VERD-VALUE move 10 to VERD-LENGTH
    perform VERD-SET-FIELD
    if VERD-STATUS not = 0 goback returning VERD-STATUS end-if
    move "0" to VERD-VALUE move 1 to VERD-LENGTH
    if negative-value = 1
        if verdict-field-length = 6 move "6" to VERD-VALUE
        else move "3" to VERD-VALUE end-if
    end-if
    perform VERD-SET-FIELDLEN
    if VERD-STATUS not = 0 goback returning VERD-STATUS end-if
    move spaces to VERD-VALUE move 128 to VERD-LENGTH
    perform VERD-SET-MESSAGE2
    if VERD-STATUS not = 0 goback returning VERD-STATUS end-if
    if negative-value = 1 move "nonnegative" to VERD-VALUE end-if
    perform VERD-SET-MESSAGE1
    if VERD-STATUS not = 0 goback returning VERD-STATUS end-if
    move "0" to VERD-VALUE move 1 to VERD-LENGTH
    if negative-value = 1 move "11" to VERD-VALUE
        move 2 to VERD-LENGTH end-if
    perform VERD-SET-MSGLEN
    if VERD-STATUS not = 0 goback returning VERD-STATUS end-if
    if output-capacity < VERD-RECORD-BYTES goback returning 4 end-if
    move VERD-RECORD to output-record(1:VERD-RECORD-BYTES)
    move VERD-RECORD-BYTES to written-length
    goback returning 0.
copy "response_procedures.cpy".
copy "main_procedures.cpy".
copy "row_procedures.cpy".
copy "verd_procedures.cpy".
