identification division.
program-id. SCANSQL is initial program.
environment division.
input-output section.
file-control.
select ORDERS assign to "ORDERS"
 organization is indexed access mode is dynamic
 record key is ORDNO file status is FS.
data division.
file section.
fd ORDERS.
01 ROW.
 05 ORDNO pic S9(5) sign trailing separate.
 05 AMOUNT pic S9(16)V9(2) sign trailing separate.
working-storage section.
01 FS pic XX.
01 ANULL pic S9(4) sign trailing separate.
01 TOTAL pic S9(17)V9(2) sign trailing separate value 0.
01 ROWCOUNT binary-long value 0.
exec sql begin declare section end-exec.
01 HKEY pic S9(5) comp-3.
01 HPRICE pic S9(16)V9(2) comp-3.
01 HNULL pic S9(4) comp-5.
01 SQLSTATE pic X(5).
exec sql end declare section end-exec.
procedure division.
 move 0 to ANULL TOTAL ROWCOUNT HNULL HKEY
 move 77.77 to HPRICE
 move "00000" to SQLSTATE
 exec sql declare PRICES cursor for
   select amount from ledger order by ordno desc
 end-exec
 exec sql open PRICES end-exec
 if SQLSTATE not = "00000" goback returning 31 end-if
 open input ORDERS
 if FS not = "00" goback returning 32 end-if
 perform until ROWCOUNT = 2
   read ORDERS next record end-read
   if FS not = "00" goback returning 33 end-if
   exec sql fetch PRICES into :HPRICE :HNULL end-exec
   if SQLSTATE not = "00000" goback returning 34 end-if
   if HNULL not = ANULL goback returning 35 end-if
   if HNULL = -1
     if HPRICE not = 77.77 goback returning 36 end-if
   else
     if HPRICE not = AMOUNT goback returning 37 end-if
     add HPRICE AMOUNT to TOTAL end-add
   end-if
   add 1 to ROWCOUNT end-add
 end-perform
 if TOTAL not = 18014398509481984.06 goback returning 38 end-if
 read ORDERS next record end-read
 if FS not = "10" goback returning 39 end-if
 exec sql fetch PRICES into :HPRICE :HNULL end-exec
 if SQLSTATE not = "02000" goback returning 40 end-if
 if HPRICE not = 9007199254740992.03 goback returning 41 end-if
 exec sql close PRICES end-exec
 if SQLSTATE not = "00000" goback returning 42 end-if
 close ORDERS
 if FS not = "00" goback returning 43 end-if
 exec sql commit work end-exec
 if SQLSTATE not = "00000" goback returning 44 end-if
 goback returning 0.
end program SCANSQL.
