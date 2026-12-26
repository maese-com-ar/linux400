       >>SOURCE FORMAT FREE
identification division.
program-id. RESRUN is initial.
data division.
working-storage section.
copy "crun.storage.cpy".
copy "istep.record.cpy".
copy "istep.storage.cpy".
copy "state.storage.cpy".
01 count-value pic s9(5) comp-3.
01 edited-count pic -(5)9.
01 mode-value pic s9(5) comp-3.
linkage section.
copy "state.record.cpy".
copy "crun.record.cpy".
procedure division using SSTATE-RECORD CRUN-FRAME CRUN-HOST.
    perform CRUN-WORK
    if CRUN-STATUS not = 0 goback returning CRUN-STATUS end-if
    perform SSTATE-GET-COUNT
    if SSTATE-STATUS not = 0 goback returning 5 end-if
    compute count-value = function numval(SSTATE-VALUE(1:SSTATE-LENGTH))
    end-compute
    if count-value > 32000 goback returning 5 end-if
    add 1 to count-value end-add
    move count-value to edited-count
    move function trim(edited-count) to SSTATE-VALUE
    compute SSTATE-LENGTH = function length(function trim(edited-count))
    end-compute
    perform SSTATE-SET-COUNT
    if SSTATE-STATUS not = 0 goback returning 5 end-if
    perform ISTEP-FRAME-INIT
    set ISTEP-HOST to CRUN-HOST
    perform CRUN-GET-P0
    if CRUN-STATUS not = 0 goback returning 5 end-if
    compute mode-value = function numval(CRUN-VALUE(1:CRUN-LENGTH))
    end-compute
    move CRUN-VALUE to ISTEP-VALUE
    move CRUN-LENGTH to ISTEP-LENGTH
    perform ISTEP-SET-P0
    if ISTEP-STATUS not = 0 goback returning 5 end-if
    perform CRUN-GET-P1
    if CRUN-STATUS not = 0 goback returning 5 end-if
    move CRUN-VALUE to ISTEP-VALUE
    move CRUN-LENGTH to ISTEP-LENGTH
    perform ISTEP-SET-P1
    if ISTEP-STATUS not = 0 goback returning 5 end-if
    perform ISTEP-CALL
    if ISTEP-STATUS not = 0
        if mode-value = 4
            move "9" to CRUN-VALUE
            move 1 to CRUN-LENGTH
            perform CRUN-SET-RESULT
            goback returning 0
        end-if
        goback returning ISTEP-STATUS
    end-if
    perform ISTEP-GET-P1
    if ISTEP-STATUS not = 0 goback returning 5 end-if
    move ISTEP-VALUE to CRUN-VALUE
    move ISTEP-LENGTH to CRUN-LENGTH
    perform CRUN-SET-P1
    if CRUN-STATUS not = 0 goback returning 5 end-if
    move "*ON" to CRUN-VALUE
    move 3 to CRUN-LENGTH
    perform CRUN-SET-P2
    if CRUN-STATUS not = 0 goback returning 5 end-if
    perform ISTEP-GET-RESULT
    if ISTEP-STATUS not = 0 goback returning 5 end-if
    move ISTEP-VALUE to CRUN-VALUE
    move ISTEP-LENGTH to CRUN-LENGTH
    perform CRUN-SET-RESULT
    if CRUN-STATUS not = 0 goback returning 5 end-if
    goback returning 0.
copy "crun.procedures.cpy".
copy "istep.procedures.cpy".
copy "state.procedures.cpy".
end program RESRUN.

identification division.
program-id. RESCOUNT is initial.
data division.
working-storage section.
copy "ccount.storage.cpy".
copy "state.storage.cpy".
linkage section.
copy "state.record.cpy".
copy "ccount.record.cpy".
procedure division using SSTATE-RECORD CCOUNT-FRAME CCOUNT-HOST.
    perform CCOUNT-WORK
    if CCOUNT-STATUS not = 0 goback returning CCOUNT-STATUS end-if
    perform SSTATE-GET-COUNT
    if SSTATE-STATUS not = 0 goback returning 5 end-if
    move SSTATE-VALUE to CCOUNT-VALUE
    move SSTATE-LENGTH to CCOUNT-LENGTH
    perform CCOUNT-SET-RESULT
    if CCOUNT-STATUS not = 0 goback returning 5 end-if
    goback returning 0.
copy "ccount.procedures.cpy".
copy "state.procedures.cpy".
end program RESCOUNT.
