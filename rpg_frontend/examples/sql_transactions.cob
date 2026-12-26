identification division.
program-id. COBSQLTX.
data division.
working-storage section.
exec sql begin declare section end-exec.
01 CUST-ID pic x(8).
01 PRICE pic s9(6)v9(2) comp-3.
01 NULL-FLAG pic s9(4) comp-5.
01 SQLSTATE pic x(5).
exec sql end declare section end-exec.
procedure division.
    move 'C001' to CUST-ID
    move 7.77 to PRICE
    move 0 to NULL-FLAG
    move '00000' to SQLSTATE
    exec sql declare ORDERS cursor for
        select amount from synthetic_orders where customer=:CUST-ID
    end-exec
    exec sql commit end-exec
    if CTX-STATUS not = 1 or SQLSTATE not = '25P01'
        goback returning 50 end-if
    exec sql start transaction end-exec
    if CTX-STATUS not = 0 goback returning 51 end-if
    exec sql begin end-exec
    if CTX-STATUS not = 1 or SQLSTATE not = '25001'
        goback returning 52 end-if
    exec sql open ORDERS end-exec
    if CTX-STATUS not = 0 goback returning 53 end-if
    exec sql open ORDERS end-exec
    if CTX-STATUS not = 1 or SQLSTATE not = '24000'
        goback returning 54 end-if
    exec sql fetch ORDERS into :PRICE :NULL-FLAG end-exec
    if CTX-STATUS not = 0 or PRICE not = 1.25
        goback returning 55 end-if
    exec sql rollback work end-exec
    if CTX-STATUS not = 0 or PRICE not = 1.25
        goback returning 56 end-if
    exec sql fetch ORDERS into :PRICE :NULL-FLAG end-exec
    if CTX-STATUS not = 1 or SQLSTATE not = '24000'
        goback returning 57 end-if
    exec sql begin transaction end-exec
    if CTX-STATUS not = 0 goback returning 58 end-if
    exec sql open ORDERS end-exec
    if CTX-STATUS not = 0 goback returning 59 end-if
    exec sql commit transaction end-exec
    if CTX-STATUS not = 0 goback returning 60 end-if
    exec sql fetch ORDERS into :PRICE :NULL-FLAG end-exec
    if CTX-STATUS not = 1 or SQLSTATE not = '24000'
        goback returning 61 end-if
    exec sql rollback end-exec
    if CTX-STATUS not = 1 or SQLSTATE not = '25P01'
        goback returning 62 end-if
    goback returning 0.
end program COBSQLTX.
