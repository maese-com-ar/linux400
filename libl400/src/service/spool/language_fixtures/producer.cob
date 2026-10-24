       >>SOURCE FORMAT FREE
identification division.
program-id. prtf_cob_fixture.
data division.
working-storage section.
copy "hdr_record.cpy".
copy "hdr_storage.cpy".
copy "dtl_record.cpy".
copy "dtl_storage.cpy".
01 role-code binary-long unsigned.
01 buffer-bytes binary-long unsigned.
01 call-status binary-long unsigned.
linkage section.
01 report-context usage pointer.
procedure division using report-context.
    perform HDR-INIT
    move 6 to HDR-LENGTH
    move "NATIVE" to HDR-VALUE
    perform HDR-SET-QUERY
    if HDR-STATUS not = 0 goback returning 10 end-if
    move 1 to role-code
    move HDR-RECORD-BYTES to buffer-bytes
    call "l400_prtf_record_v1" using report-context role-code
        HDR-RECORD buffer-bytes returning call-status end-call
    if call-status not = 0 goback returning 11 end-if
    perform DTL-INIT
    move 5 to DTL-LENGTH move "ORDER" to DTL-VALUE perform DTL-SET-ID
    perform check-detail
    move 15 to DTL-LENGTH move "Synthetic order" to DTL-VALUE perform DTL-SET-NAME
    perform check-detail
    move 4 to DTL-LENGTH move "1.00" to DTL-VALUE perform DTL-SET-PRICE
    perform check-detail
    move 1 to DTL-LENGTH move "1" to DTL-VALUE perform DTL-SET-QTY
    perform check-detail
    move 19 to DTL-LENGTH move "9007199254740992.13" to DTL-VALUE perform DTL-SET-AMOUNT
    perform check-detail
    perform emit-detail
    move 1 to DTL-LENGTH move "2" to DTL-VALUE perform DTL-SET-QTY
    perform check-detail
    move 4 to DTL-LENGTH move "0.07" to DTL-VALUE perform DTL-SET-AMOUNT
    perform check-detail
    perform emit-detail
    move 1 to DTL-LENGTH move "3" to DTL-VALUE perform DTL-SET-QTY
    perform check-detail
    move 5 to DTL-LENGTH move "-0.10" to DTL-VALUE perform DTL-SET-AMOUNT
    perform check-detail
    perform emit-detail
    move 1 to DTL-LENGTH move "4" to DTL-VALUE perform DTL-SET-QTY
    perform check-detail
    move 4 to DTL-LENGTH move "0.10" to DTL-VALUE perform DTL-SET-AMOUNT
    perform check-detail
    perform emit-detail
    goback returning 0.
check-detail.
    if DTL-STATUS not = 0 goback returning 12 end-if.
emit-detail.
    if DTL-STATUS not = 0 goback returning 12 end-if
    move 2 to role-code
    move DTL-RECORD-BYTES to buffer-bytes
    call "l400_prtf_record_v1" using report-context role-code
        DTL-RECORD buffer-bytes returning call-status end-call
    if call-status not = 0 goback returning 13 end-if.
copy "hdr_procedures.cpy".
copy "dtl_procedures.cpy".
