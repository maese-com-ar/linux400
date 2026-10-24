identification division.
program-id. COBSQLPRODUCER.
data division.
working-storage section.
exec sql begin declare section end-exec.
01 AMOUNT pic s9(16)v9(2) comp-3.
01 SQLSTATE pic x(5).
exec sql end declare section end-exec.
procedure division.
    move 9007199254740992.03 to AMOUNT
    add 0.10 to AMOUNT end-add
    move '00000' to SQLSTATE
    exec sql insert into synthetic_totals(amount) values(:AMOUNT) end-exec
    if CPROD-STATUS not = 0 goback returning 7 end-if
    if SQLSTATE not = '00000' goback returning 8 end-if
    goback returning 0.
end program COBSQLPRODUCER.
