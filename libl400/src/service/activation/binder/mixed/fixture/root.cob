       >>SOURCE FORMAT FREE
identification division.
program-id. MIXCOBRUN is initial.
data division.
working-storage section.
copy "mcob.storage.cpy".
copy "imap.record.cpy".
copy "imap.storage.cpy".
copy "state.storage.cpy".
01 count-value pic s9(5) comp-3.
01 edited-count pic -(5)9.
01 saved-frame pic x(65536).
linkage section.
copy "state.record.cpy".
copy "mcob.record.cpy".
procedure division using MSTATE-RECORD MCOB-FRAME MCOB-HOST.
    perform MCOB-WORK
    if MCOB-STATUS not = 0 goback returning MCOB-STATUS end-if
    perform MSTATE-GET-COUNT
    if MSTATE-STATUS not = 0 goback returning 5 end-if
    compute count-value = function numval(MSTATE-VALUE(1:MSTATE-LENGTH))
    end-compute
    if count-value >= 32767 goback returning 5 end-if
    add 1 to count-value end-add
    move count-value to edited-count
    move function trim(edited-count) to MSTATE-VALUE
    compute MSTATE-LENGTH = function length(function trim(edited-count))
    end-compute
    perform MSTATE-SET-COUNT
    if MSTATE-STATUS not = 0 goback returning 5 end-if
    perform IMAP-FRAME-INIT
    set IMAP-HOST to MCOB-HOST
    perform MCOB-GET-P0
    move MCOB-VALUE to IMAP-VALUE
    move MCOB-LENGTH to IMAP-LENGTH
    perform IMAP-SET-P0
    if IMAP-STATUS not = 0 goback returning 5 end-if
    perform MCOB-GET-P1
    move MCOB-VALUE to IMAP-VALUE
    move MCOB-LENGTH to IMAP-LENGTH
    perform IMAP-SET-P1
    if IMAP-STATUS not = 0 goback returning 5 end-if
    perform MCOB-GET-P2
    move MCOB-VALUE to IMAP-VALUE
    move MCOB-LENGTH to IMAP-LENGTH
    perform IMAP-SET-P2
    if IMAP-STATUS not = 0 goback returning 5 end-if
    perform MCOB-GET-P3
    move MCOB-VALUE to IMAP-VALUE
    move MCOB-LENGTH to IMAP-LENGTH
    perform IMAP-SET-P3
    if IMAP-STATUS not = 0 goback returning 5 end-if
    perform MCOB-WORK
    if MCOB-STATUS not = 0 goback returning MCOB-STATUS end-if
    move IMAP-FRAME to saved-frame
    perform IMAP-CALL
    if IMAP-STATUS not = 0
        if IMAP-FRAME not = saved-frame(1:IMAP-FRAME-LENGTH)
            goback returning 8
        end-if
        goback returning IMAP-STATUS
    end-if
    perform IMAP-GET-P1
    move IMAP-VALUE to MCOB-VALUE
    move IMAP-LENGTH to MCOB-LENGTH
    perform MCOB-SET-P1
    if MCOB-STATUS not = 0 goback returning 5 end-if
    perform IMAP-GET-P2
    move IMAP-VALUE to MCOB-VALUE
    move IMAP-LENGTH to MCOB-LENGTH
    perform MCOB-SET-P2
    if MCOB-STATUS not = 0 goback returning 5 end-if
    perform IMAP-GET-P3
    move IMAP-VALUE to MCOB-VALUE
    move IMAP-LENGTH to MCOB-LENGTH
    perform MCOB-SET-P3
    if MCOB-STATUS not = 0 goback returning 5 end-if
    perform IMAP-GET-RESULT
    move IMAP-VALUE to MCOB-VALUE
    move IMAP-LENGTH to MCOB-LENGTH
    perform MCOB-SET-RESULT
    if MCOB-STATUS not = 0 goback returning 5 end-if
    goback returning 0.
copy "mcob.procedures.cpy".
copy "imap.procedures.cpy".
copy "state.procedures.cpy".
end program MIXCOBRUN.
