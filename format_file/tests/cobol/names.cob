identification division.
program-id. NAMESDEMO.
data division.
working-storage section.
copy "names_storage.cpy".
copy "names_record.cpy".
procedure division.
    perform ABCDEFGHIJKLMNOPQRST-INIT
    move 1 to ABCDEFGHIJKLMNOPQRST-LENGTH
    move 'A' to ABCDEFGHIJKLMNOPQRST-VALUE
    perform ABCDEFGHIJKLMNOPQRST-SET-A-U
    if ABCDEFGHIJKLMNOPQRST-STATUS not = 0 goback returning 81 end-if
    move 'B' to ABCDEFGHIJKLMNOPQRST-VALUE
    perform ABCDEFGHIJKLMNOPQRST-SET-A-U-UB
    if ABCDEFGHIJKLMNOPQRST-STATUS not = 0 goback returning 82 end-if
    move 'C' to ABCDEFGHIJKLMNOPQRST-VALUE
    perform ABCDEFGHIJKLMNOPQRST-SET-A-U-U-U-U-U-U-U-U-U
    if ABCDEFGHIJKLMNOPQRST-STATUS not = 0 goback returning 83 end-if
    perform ABCDEFGHIJKLMNOPQRST-GET-A-U
    if ABCDEFGHIJKLMNOPQRST-STATUS not = 0
        or ABCDEFGHIJKLMNOPQRST-VALUE(1:1) not = 'A'
        goback returning 84
    end-if
    perform ABCDEFGHIJKLMNOPQRST-GET-A-U-UB
    if ABCDEFGHIJKLMNOPQRST-STATUS not = 0
        or ABCDEFGHIJKLMNOPQRST-VALUE(1:1) not = 'B'
        goback returning 85
    end-if
    perform ABCDEFGHIJKLMNOPQRST-GET-A-U-U-U-U-U-U-U-U-U
    if ABCDEFGHIJKLMNOPQRST-STATUS not = 0
        or ABCDEFGHIJKLMNOPQRST-VALUE(1:1) not = 'C'
        goback returning 86
    end-if
    goback returning 0.
copy "names_procedures.cpy".
end program NAMESDEMO.
