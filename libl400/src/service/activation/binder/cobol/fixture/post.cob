       >>SOURCE FORMAT FREE
identification division.
program-id. COBE2POST is initial.
data division.
working-storage section.
copy "cpst.storage.cpy".
copy "svcstate.storage.cpy".
01 delta-value pic s9(29)v99 comp-3.
01 total-value pic s9(29)v99 comp-3.
01 count-value pic s9(5) comp-3.
01 local-value pic 9(5) comp-3 value 0.
01 edited-total pic -(29)9.99.
01 edited-count pic -(5)9.
01 note-value pic x(8).
01 hook-status binary-long.
linkage section.
copy "svcstate.record.cpy".
copy "cpst.record.cpy".
procedure division using SSTATE-RECORD CPST-FRAME.
    perform CPST-GET-P0
    if CPST-STATUS not = 0 goback returning 5 end-if
    compute delta-value = function numval(CPST-VALUE(1:CPST-LENGTH))
    end-compute
    perform CPST-GET-P1
    if CPST-STATUS not = 0 goback returning 5 end-if
    move CPST-VALUE(1:8) to note-value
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
    move function upper-case(note-value) to CPST-VALUE
    move 8 to CPST-LENGTH
    perform CPST-SET-P1
    if CPST-STATUS not = 0 goback returning 5 end-if
    move function trim(edited-count) to CPST-VALUE
    compute CPST-LENGTH = function length(function trim(edited-count))
    end-compute
    perform CPST-SET-P2
    if CPST-STATUS not = 0 goback returning 5 end-if
    move local-value to edited-count
    move function trim(edited-count) to CPST-VALUE
    compute CPST-LENGTH = function length(function trim(edited-count))
    end-compute
    perform CPST-SET-P3
    if CPST-STATUS not = 0 goback returning 5 end-if
    move function trim(edited-total) to CPST-VALUE
    compute CPST-LENGTH = function length(function trim(edited-total))
    end-compute
    perform CPST-SET-RESULT
    if CPST-STATUS not = 0 goback returning 5 end-if
    if note-value = "badval  "
        move "0.02" to CPST-VALUE
        move 4 to CPST-LENGTH
        perform CPST-SET-P0
        if CPST-STATUS not = 0 goback returning 5 end-if
    end-if
    if note-value = "revoke  "
        call static "fixture_service_cobol_revoke"
            returning hook-status
        end-call
        if hook-status not = 0 goback returning 5 end-if
    end-if
    goback returning 0.
copy "cpst.procedures.cpy".
copy "svcstate.procedures.cpy".
end program COBE2POST.
