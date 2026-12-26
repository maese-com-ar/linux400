       >>SOURCE FORMAT FREE
identification division.
program-id. COBE2READ is initial.
data division.
working-storage section.
copy "crd.storage.cpy".
copy "svcstate.storage.cpy".
linkage section.
copy "svcstate.record.cpy".
copy "crd.record.cpy".
procedure division using SSTATE-RECORD CRD-FRAME.
    perform SSTATE-GET-TOTAL
    if SSTATE-STATUS not = 0 goback returning 5 end-if
    move SSTATE-VALUE to CRD-VALUE
    move SSTATE-LENGTH to CRD-LENGTH
    perform CRD-SET-RESULT
    if CRD-STATUS not = 0 goback returning 5 end-if
    goback returning 0.
copy "crd.procedures.cpy".
copy "svcstate.procedures.cpy".
end program COBE2READ.
