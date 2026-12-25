identification division.
program-id. COBSQLDML.
data division.
working-storage section.
exec sql begin declare section end-exec.
01 CUST-ID pic x(8).
01 PRICE pic s9(6)v9(2) comp-3.
01 NULL-FLAG pic s9(4) comp-5.
01 SQLSTATE pic x(5).
exec sql end declare section end-exec.
procedure division.
    move "O'NEIL" to CUST-ID
    move -0.20 to PRICE
    move -1 to NULL-FLAG
    move '00000' to SQLSTATE
    exec sql insert into synthetic_orders(customer,amount,note)
        values(:CUST-ID,:PRICE :NULL-FLAG,'fixed; END-EXEC')
    end-exec
    if CSDML-STATUS not = 0 goback returning 40 end-if
    move 0 to NULL-FLAG
    exec sql delete from synthetic_orders
        where customer=:CUST-ID and amount<:PRICE :NULL-FLAG
    end-exec
    if CSDML-STATUS not = 0 goback returning 41 end-if
    goback returning 0.
end program COBSQLDML.
