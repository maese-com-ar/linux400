identification division.
program-id. COBSQLCASE.
data division.
working-storage section.
exec sql begin declare section end-exec.
01 CUST-ID pic x(8).
01 PRICE pic s9(16)v9(2) comp-3.
01 NULL-FLAG pic s9(4) comp-5.
01 SQLSTATE pic x(5).
exec sql end declare section end-exec.
procedure division.
    move 'C001' to CUST-ID
    move 777.77 to PRICE
    move 0 to NULL-FLAG
    move '00000' to SQLSTATE
    exec sql
        select amount into :PRICE :NULL-FLAG
        from synthetic_orders where customer=:CUST-ID
    /* boundary */end-exec
    if CSQL-STATUS not = 0
        if CSQL-STATUS = 1
            if PRICE not = 777.77 goback returning 33 end-if
            if SQLSTATE = '00000' goback returning 32 end-if
        end-if
        goback returning 30
    end-if
    if SQLSTATE = '02000' goback returning 20 end-if
    if NULL-FLAG < 0 and PRICE not = 777.77
        goback returning 34 end-if
    if NULL-FLAG >= 0 add 0.02 to PRICE end-add end-if
    exec sql
        update synthetic_orders set amount=:PRICE :NULL-FLAG
        where customer=:CUST-ID
    /* boundary */end-exec
    if CSQL-STATUS not = 0 goback returning 31 end-if
    goback returning 0.
end program COBSQLCASE.
