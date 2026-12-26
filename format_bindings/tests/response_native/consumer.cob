identification division.
program-id. consume-response.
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
01 amount-number pic s9(16)v99 comp-3.
01 amount-edited pic -9(16).99.
linkage section.
copy "response_record.cpy".
01 actual-length binary-long unsigned.
01 output-record pic x(512).
01 action-number binary-long unsigned.
01 total-quantity binary-long unsigned.
01 result-status binary-long unsigned.
procedure division using RESP-RECORD actual-length output-record
    action-number total-quantity result-status.
    move actual-length to RESP-LENGTH
    perform RESP-CHECK
    move RESP-STATUS to result-status
    if RESP-STATUS not = 0 goback returning 0 end-if
    move RESP-KEY to action-number
    move 0 to total-quantity
    if RESP-HAS-DATA = 0
        *> CA: do not request or copy record data.
        goback returning 0
    end-if
    perform RESP-GET-MAIN
    if RESP-STATUS not = 0
        move RESP-STATUS to result-status goback returning 0
    end-if
    move RESP-VALUE(1:RESP-VALUE-LENGTH) to MAIN-RECORD
    perform MAIN-GET-AMOUNT
    if MAIN-STATUS not = 0
        move MAIN-STATUS to result-status goback returning 0
    end-if
    compute amount-number = function numval(MAIN-VALUE(1:MAIN-LENGTH))
        end-compute
    add 0.01 to amount-number end-add
    move amount-number to amount-edited
    move function trim(amount-edited) to MAIN-VALUE
    compute MAIN-LENGTH = function length(function trim(amount-edited))
        end-compute
    perform MAIN-SET-AMOUNT
    if MAIN-STATUS not = 0
        move MAIN-STATUS to result-status goback returning 0
    end-if
    move MAIN-RECORD to output-record(1:MAIN-RECORD-BYTES)
    move 0 to RESP-INDEX
    perform until RESP-INDEX >= RESP-ROW-COUNT
        perform RESP-GET-ROW
        if RESP-STATUS not = 0
            move RESP-STATUS to result-status goback returning 0
        end-if
        move RESP-VALUE(1:RESP-VALUE-LENGTH) to ROW-RECORD
        perform ROW-GET-QTY
        if ROW-STATUS not = 0
            move ROW-STATUS to result-status goback returning 0
        end-if
        compute total-quantity = total-quantity
            + function numval(ROW-VALUE(1:ROW-LENGTH)) end-compute
        add 1 to RESP-INDEX end-add
    end-perform
    goback returning 0.
copy "response_procedures.cpy".
copy "main_procedures.cpy".
copy "row_procedures.cpy".
