identification division.
program-id. EDITREC is initial program.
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
procedure division.
 move 0 to ANULL
 open i-o ORDERS
 if FS not = "00" goback returning 21 end-if
 move 999 to ORDNO
 read ORDERS end-read
 if FS not = "23" goback returning 22 end-if
 move 3 to ORDNO
 move 7.25 to AMOUNT
 move -1 to ANULL
 write ROW end-write
 if FS not = "00" goback returning 23 end-if
 write ROW end-write
 if FS not = "22" goback returning 24 end-if
 read ORDERS end-read
 if FS not = "00" or ANULL not = -1 or AMOUNT not = 7.25
   goback returning 25 end-if
 move 0 to ANULL
 move 8.50 to AMOUNT
 rewrite ROW end-rewrite
 if FS not = "00" goback returning 26 end-if
 read ORDERS end-read
 if FS not = "00" or ANULL not = 0 or AMOUNT not = 8.50
   goback returning 27 end-if
 close ORDERS
 if FS not = "00" goback returning 28 end-if
 goback returning 0.
end program EDITREC.
