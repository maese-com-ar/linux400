identification division.
program-id. EDITSQL is initial program.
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
exec sql begin declare section end-exec.
01 HKEY pic S9(5) comp-3.
01 HPRICE pic S9(16)V9(2) comp-3.
01 HNULL pic S9(4) comp-5.
01 SQLSTATE pic X(5).
exec sql end declare section end-exec.
procedure division.
 move 0 to ANULL HNULL
 move 1 to HKEY
 move 0 to HPRICE
 move "00000" to SQLSTATE
 exec sql begin work end-exec
 if SQLSTATE not = "00000" goback returning 50 end-if
 open i-o ORDERS
 if FS not = "00" goback returning 51 end-if
 move 999 to ORDNO
 read ORDERS end-read
 if FS not = "23" goback returning 52 end-if
 move 1 to ORDNO
 read ORDERS end-read
 if FS not = "00" goback returning 53 end-if
 exec sql select amount into :HPRICE :HNULL
   from ledger where ordno=:HKEY end-exec
 if SQLSTATE not = "00000" goback returning 54 end-if
 if HNULL not = 0 or HPRICE not = AMOUNT goback returning 55 end-if
 move 5.00 to HPRICE
 exec sql update ledger set amount=:HPRICE :HNULL
   where ordno=:HKEY end-exec
 if SQLSTATE not = "00000" goback returning 56 end-if
 read ORDERS end-read
 if FS not = "00" or AMOUNT not = 5.00 goback returning 57 end-if
 move 3 to ORDNO HKEY
 move -1 to ANULL
 write ROW end-write
 if FS not = "00" goback returning 58 end-if
 write ROW end-write
 if FS not = "22" goback returning 59 end-if
 exec sql select amount into :HPRICE :HNULL
   from ledger where ordno=:HKEY end-exec
 if SQLSTATE not = "00000" or HNULL not = -1 or HPRICE not = 5.00
   goback returning 60 end-if
 read ORDERS end-read
 if FS not = "00" or ANULL not = -1 goback returning 61 end-if
 move 0 to ANULL
 move 8.50 to AMOUNT
 rewrite ROW end-rewrite
 if FS not = "00" goback returning 62 end-if
 exec sql select amount into :HPRICE :HNULL
   from ledger where ordno=:HKEY end-exec
 if SQLSTATE not = "00000" or HNULL not = 0 or HPRICE not = 8.50
   goback returning 63 end-if
 exec sql rollback work end-exec
 if SQLSTATE not = "00000" goback returning 64 end-if
 exec sql begin work end-exec
 if SQLSTATE not = "00000" goback returning 65 end-if
 rewrite ROW end-rewrite
 if FS not = "43" goback returning 66 end-if
 move 1 to ORDNO HKEY
 read ORDERS end-read
 if FS not = "00" or AMOUNT not = 9007199254740992.03
   goback returning 67 end-if
 move 0 to ANULL
 move 4.25 to AMOUNT
 rewrite ROW end-rewrite
 if FS not = "00" goback returning 68 end-if
 exec sql select amount into :HPRICE :HNULL
   from ledger where ordno=:HKEY end-exec
 if SQLSTATE not = "00000" or HPRICE not = 4.25 goback returning 69 end-if
 close ORDERS
 if FS not = "00" goback returning 70 end-if
 exec sql commit work end-exec
 if SQLSTATE not = "00000" goback returning 71 end-if
 goback returning 0.
end program EDITSQL.
