identification division.
program-id. COBSQLHAND.
data division.
working-storage section.
exec sql begin declare section end-exec.
01 CUST-ID pic x(8).
01 SQLSTATE pic x(5).
exec sql end declare section end-exec.
procedure division.
    move 'C001' to CUST-ID
    move '00000' to SQLSTATE
    exec sql declare ORDERS cursor for
        select amount from synthetic_orders where customer=:CUST-ID
    end-exec
    exec sql begin end-exec
    if CHAND-STATUS not = 0 goback returning 80 end-if
    exec sql open ORDERS end-exec
    if CHAND-STATUS not = 0 goback returning 81 end-if
    goback returning 0.
end program COBSQLHAND.
