       >>SOURCE FORMAT FREE
identification division.
program-id. BORROWPOST is initial.
data division.
working-storage section.
copy "bpst.storage.cpy".
copy "state.storage.cpy".
01 delta-value pic s9(29)v99 comp-3.
01 total-value pic s9(29)v99 comp-3.
01 count-value pic s9(5) comp-3.
01 local-value pic 9(5) comp-3 value 0.
01 edited-total pic -(29)9.99.
01 edited-count pic -(5)9.
01 note-value pic x(8).
linkage section.
copy "state.record.cpy".
copy "bpst.record.cpy".
procedure division using SSTATE-RECORD BPST-FRAME BPST-HOST.
    perform BPST-WORK
    if BPST-STATUS not = 0 goback returning BPST-STATUS end-if
    perform BPST-GET-P0
    if BPST-STATUS not = 0 goback returning 5 end-if
    compute delta-value = function numval(BPST-VALUE(1:BPST-LENGTH))
    end-compute
    perform BPST-GET-P1
    if BPST-STATUS not = 0 goback returning 5 end-if
    move BPST-VALUE(1:8) to note-value
    perform SSTATE-GET-TOTAL
    if SSTATE-STATUS not = 0 goback returning 5 end-if
    compute total-value = function numval(SSTATE-VALUE(1:SSTATE-LENGTH))
    end-compute
    perform SSTATE-GET-COUNT
    if SSTATE-STATUS not = 0 goback returning 5 end-if
    compute count-value = function numval(SSTATE-VALUE(1:SSTATE-LENGTH))
    end-compute
    if count-value >= 32767 goback returning 5 end-if
    add 1 to count-value local-value
    end-add
    compute total-value = total-value + delta-value
        on size error goback returning 5
    end-compute
    move total-value to edited-total
    move function trim(edited-total) to SSTATE-VALUE
    compute SSTATE-LENGTH = function length(function trim(edited-total))
    end-compute
    perform SSTATE-SET-TOTAL
    if SSTATE-STATUS not = 0 goback returning 5 end-if
    move count-value to edited-count
    move function trim(edited-count) to SSTATE-VALUE
    compute SSTATE-LENGTH = function length(function trim(edited-count))
    end-compute
    perform SSTATE-SET-COUNT
    if SSTATE-STATUS not = 0 goback returning 5 end-if
    if note-value = "fail    " goback returning 5 end-if
    if note-value = "corrupt "
        move "X" to SSTATE-RECORD(1:1)
        goback returning 5
    end-if
    move function upper-case(note-value) to BPST-VALUE
    move 8 to BPST-LENGTH
    perform BPST-SET-P1
    if BPST-STATUS not = 0 goback returning 5 end-if
    move function trim(edited-count) to BPST-VALUE
    compute BPST-LENGTH = function length(function trim(edited-count))
    end-compute
    perform BPST-SET-P2
    if BPST-STATUS not = 0 goback returning 5 end-if
    move local-value to edited-count
    move function trim(edited-count) to BPST-VALUE
    compute BPST-LENGTH = function length(function trim(edited-count))
    end-compute
    perform BPST-SET-P3
    if BPST-STATUS not = 0 goback returning 5 end-if
    move function trim(edited-total) to BPST-VALUE
    compute BPST-LENGTH = function length(function trim(edited-total))
    end-compute
    perform BPST-SET-RESULT
    if BPST-STATUS not = 0 goback returning 5 end-if
    if note-value = "badval  "
        move "0.02" to BPST-VALUE
        move 4 to BPST-LENGTH
        perform BPST-SET-P0
        if BPST-STATUS not = 0 goback returning 5 end-if
    end-if
    goback returning 0.
copy "bpst.procedures.cpy".
copy "state.procedures.cpy".
end program BORROWPOST.
