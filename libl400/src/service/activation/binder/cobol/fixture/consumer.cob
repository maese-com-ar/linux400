       >>SOURCE FORMAT FREE
identification division.
program-id. COBE2CLIENT is initial.
data division.
working-storage section.
copy "cpst.record.cpy".
copy "cpst.storage.cpy".
copy "crd.record.cpy".
copy "crd.storage.cpy".
linkage section.
01 post-host usage pointer.
01 read-host usage pointer.
procedure division using post-host read-host.
    perform CPST-FRAME-INIT
    set CPST-HOST to post-host
    move "0.01" to CPST-VALUE
    move 4 to CPST-LENGTH
    perform CPST-SET-P0
    move "first   " to CPST-VALUE
    move 8 to CPST-LENGTH
    perform CPST-SET-P1
    perform CPST-CALL
    if CPST-STATUS not = 0 goback returning 101 end-if
    perform CPST-GET-P1
    if CPST-STATUS not = 0 or CPST-LENGTH not = 8 or
        CPST-VALUE(1:8) not = "FIRST   " goback returning 102 end-if
    perform CPST-GET-P2
    if CPST-STATUS not = 0 or CPST-LENGTH not = 1 or
        CPST-VALUE(1:1) not = "1" goback returning 103 end-if
    perform CPST-GET-P3
    if CPST-STATUS not = 0 or CPST-VALUE(1:1) not = "1"
        goback returning 104 end-if
    perform CPST-GET-RESULT
    if CPST-STATUS not = 0 or CPST-LENGTH not = 19 or
        CPST-VALUE(1:19) not = "9007199254740992.04"
        goback returning 105 end-if
    move "second  " to CPST-VALUE
    move 8 to CPST-LENGTH
    perform CPST-SET-P1
    perform CPST-CALL
    if CPST-STATUS not = 0 goback returning 106 end-if
    perform CPST-GET-P2
    if CPST-STATUS not = 0 or CPST-VALUE(1:1) not = "2"
        goback returning 107 end-if
    perform CPST-GET-P3
    if CPST-STATUS not = 0 or CPST-VALUE(1:1) not = "1"
        goback returning 108 end-if
    perform CRD-FRAME-INIT
    set CRD-HOST to read-host
    perform CRD-CALL
    if CRD-STATUS not = 0 goback returning 109 end-if
    perform CRD-GET-RESULT
    if CRD-STATUS not = 0 or CRD-LENGTH not = 19 or
        CRD-VALUE(1:19) not = "9007199254740992.05"
        goback returning 110 end-if
    goback returning 0.
copy "cpst.procedures.cpy".
copy "crd.procedures.cpy".
end program COBE2CLIENT.
