       >>SOURCE FORMAT FREE
identification division.
program-id. BORROWROOT is initial.
data division.
working-storage section.
copy "brun.storage.cpy".
copy "ipst.record.cpy".
copy "ipst.storage.cpy".
copy "state.storage.cpy".
01 loop-index binary-long.
01 count-value pic s9(5) comp-3.
01 edited-count pic -(5)9.
01 original-note pic x(8).
01 saved-frame pic x(65536).
linkage section.
copy "state.record.cpy".
copy "brun.record.cpy".
procedure division using SSTATE-RECORD BRUN-FRAME BRUN-HOST.
    perform BRUN-WORK
    if BRUN-STATUS not = 0 goback returning BRUN-STATUS end-if
    perform SSTATE-GET-COUNT
    if SSTATE-STATUS not = 0 goback returning 5 end-if
    compute count-value = function numval(SSTATE-VALUE(1:SSTATE-LENGTH))
    end-compute
    if count-value >= 32767 goback returning 5 end-if
    add 1 to count-value end-add
    move count-value to edited-count
    move function trim(edited-count) to SSTATE-VALUE
    compute SSTATE-LENGTH = function length(function trim(edited-count))
    end-compute
    perform SSTATE-SET-COUNT
    if SSTATE-STATUS not = 0 goback returning 5 end-if
    perform IPST-FRAME-INIT
    set IPST-HOST to BRUN-HOST
    perform BRUN-GET-P0
    if BRUN-STATUS not = 0 goback returning 5 end-if
    move BRUN-VALUE to IPST-VALUE
    move BRUN-LENGTH to IPST-LENGTH
    perform IPST-SET-P0
    if IPST-STATUS not = 0 goback returning 5 end-if
    perform BRUN-GET-P1
    if BRUN-STATUS not = 0 goback returning 5 end-if
    move BRUN-VALUE(1:8) to original-note
    move BRUN-VALUE to IPST-VALUE
    move BRUN-LENGTH to IPST-LENGTH
    perform IPST-SET-P1
    if IPST-STATUS not = 0 goback returning 5 end-if
    if original-note = "badframe" move "X" to IPST-CONTRACT(1:1) end-if
    if original-note = "catch   " move "BADX" to IPST-IMPORT-ALIAS end-if
    if original-note = "catchwrk"
        move 1000001 to BRUN-WORK-UNITS
        perform BRUN-WORK
        if BRUN-STATUS not = 9 goback returning 8 end-if
        perform caught-response
        goback returning 0
    end-if
    perform varying loop-index from 1 by 1 until loop-index > 2
        perform BRUN-WORK
        if BRUN-STATUS not = 0 goback returning BRUN-STATUS end-if
        move IPST-FRAME to saved-frame
        perform IPST-CALL
        if IPST-STATUS not = 0
            if IPST-FRAME not = saved-frame(1:IPST-FRAME-LENGTH)
                goback returning 8
            end-if
            if original-note = "catch   " and IPST-STATUS = 9
                perform caught-response
                goback returning 0
            end-if
            goback returning IPST-STATUS
        end-if
    end-perform
    perform IPST-GET-P1
    if IPST-STATUS not = 0 goback returning 5 end-if
    move IPST-VALUE to BRUN-VALUE
    move IPST-LENGTH to BRUN-LENGTH
    perform BRUN-SET-P1
    if BRUN-STATUS not = 0 goback returning 5 end-if
    perform IPST-GET-P2
    if IPST-STATUS not = 0 goback returning 5 end-if
    move IPST-VALUE to BRUN-VALUE
    move IPST-LENGTH to BRUN-LENGTH
    perform BRUN-SET-P2
    if BRUN-STATUS not = 0 goback returning 5 end-if
    perform IPST-GET-P3
    if IPST-STATUS not = 0 goback returning 5 end-if
    move IPST-VALUE to BRUN-VALUE
    move IPST-LENGTH to BRUN-LENGTH
    perform BRUN-SET-P3
    if BRUN-STATUS not = 0 goback returning 5 end-if
    perform IPST-GET-RESULT
    if IPST-STATUS not = 0 goback returning 5 end-if
    move IPST-VALUE to BRUN-VALUE
    move IPST-LENGTH to BRUN-LENGTH
    perform BRUN-SET-RESULT
    if BRUN-STATUS not = 0 goback returning 5 end-if
    goback returning 0.
caught-response.
    move "CAUGHT  " to BRUN-VALUE
    move 8 to BRUN-LENGTH
    perform BRUN-SET-P1
    move "99" to BRUN-VALUE
    move 2 to BRUN-LENGTH
    perform BRUN-SET-P2
    move "1" to BRUN-VALUE
    move 1 to BRUN-LENGTH
    perform BRUN-SET-P3
    move "0.01" to BRUN-VALUE
    move 4 to BRUN-LENGTH
    perform BRUN-SET-RESULT.
copy "brun.procedures.cpy".
copy "ipst.procedures.cpy".
copy "state.procedures.cpy".
end program BORROWROOT.
