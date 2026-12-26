**free
dcl-f Inventory keyed usage(*input);
dcl-ds Item qualified;
 DEPT char(1);
 ID packed(5:0);
 AMOUNT packed(18:2);
end-ds;
dcl-s Start packed(5:0);
dcl-s Count int(5);
dcl-s Total packed(18:2);
dcl-s Equal ind;
setll ('A':Start) Inventory;
Equal=%equal(Inventory);
read Inventory Item;
dow not %eof(Inventory);
 Count+=1;
 Total+=Item.AMOUNT;
 read Inventory Item;
enddo;
