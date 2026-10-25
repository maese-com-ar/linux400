       >>SOURCE FORMAT FREE
identification division.
program-id. BORROWREAD is initial.
data division.
working-storage section.
copy "brd.storage.cpy".
copy "state.storage.cpy".
linkage section.
copy "state.record.cpy".
copy "brd.record.cpy".
procedure division using SSTATE-RECORD BRD-FRAME BRD-HOST.
    perform BRD-WORK
    if BRD-STATUS not = 0 goback returning BRD-STATUS end-if
    perform SSTATE-GET-TOTAL
    if SSTATE-STATUS not = 0 goback returning 5 end-if
    move SSTATE-VALUE to BRD-VALUE
    move SSTATE-LENGTH to BRD-LENGTH
    perform BRD-SET-RESULT
    if BRD-STATUS not = 0 goback returning 5 end-if
    goback returning 0.
copy "brd.procedures.cpy".
copy "state.procedures.cpy".
end program BORROWREAD.
