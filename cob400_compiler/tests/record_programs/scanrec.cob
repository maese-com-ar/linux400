identification division.
program-id. SCANREC is initial program.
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
procedure division.
 move 0 to ROWCOUNT TOTAL ANULL
 open input ORDERS
 if FS not = "00" goback returning 11 end-if
 perform until ROWCOUNT = 2
   read ORDERS next record end-read
   if FS not = "00" goback returning 12 end-if
   if ANULL = 0 add AMOUNT to TOTAL end-add end-if
   add 1 to ROWCOUNT end-add
 end-perform
 if TOTAL not = 9007199254740992.03 goback returning 13 end-if
 read ORDERS next record end-read
 if FS not = "10" goback returning 14 end-if
 read ORDERS next record end-read
 if FS not = "46" goback returning 15 end-if
 close ORDERS
 if FS not = "00" goback returning 16 end-if
 goback returning 0.
end program SCANREC.
