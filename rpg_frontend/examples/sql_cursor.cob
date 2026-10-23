identification division.
program-id. COBSQLCUR.
data division.
working-storage section.
exec sql begin declare section end-exec.
01 CUST-ID pic x(8).
01 PRICE pic s9(16)v9(2) comp-3.
01 NULL-FLAG pic s9(4) comp-5.
01 LABEL-TEXT pic x(8).
01 SQLSTATE pic x(5).
exec sql end declare section end-exec.
01 ROW-COUNT binary-long unsigned.
01 TOTAL pic s9(18)v9(2) comp-3.
procedure division.
    move 'C001' to CUST-ID
    move 999.99 to PRICE
    move 0 to NULL-FLAG ROW-COUNT TOTAL
    move 'KEEP' to LABEL-TEXT
    move 'ABCDE' to SQLSTATE
    exec sql declare ORDERS no scroll cursor without hold for
        select amount,label from synthetic_orders where customer=:CUST-ID
    end-exec
    if SQLSTATE not = 'ABCDE' goback returning 60 end-if
    exec sql begin work end-exec
    if CCUR-STATUS not = 0 goback returning 40 end-if
    exec sql open ORDERS end-exec
    if CCUR-STATUS not = 0 goback returning 41 end-if
    move 'CHANGED' to CUST-ID
    perform until SQLSTATE = '02000'
        exec sql fetch next from ORDERS
            into :PRICE :NULL-FLAG, :LABEL-TEXT
        end-exec
        if CCUR-STATUS not = 0
            if ROW-COUNT = 0 and PRICE not = 999.99
                goback returning 73 end-if
            goback returning 42
        end-if
        if SQLSTATE not = '02000'
            if NULL-FLAG < 0 and PRICE not = 0.10
                goback returning 74 end-if
            if NULL-FLAG >= 0 add PRICE to TOTAL end-add end-if
            add 1 to ROW-COUNT end-add
        end-if
    end-perform
    if ROW-COUNT = 3
        if TOTAL not = 9007199254740992.13
            goback returning 70 end-if
        if PRICE not = 9007199254740992.03 or NULL-FLAG not = 0
            or LABEL-TEXT not = 'THIRD'
            goback returning 71 end-if
    end-if
    if ROW-COUNT = 0 and PRICE not = 999.99
        goback returning 72 end-if
    exec sql close ORDERS end-exec
    if CCUR-STATUS not = 0 goback returning 43 end-if
    exec sql commit work end-exec
    if CCUR-STATUS not = 0 goback returning 44 end-if
    goback returning ROW-COUNT.
end program COBSQLCUR.
