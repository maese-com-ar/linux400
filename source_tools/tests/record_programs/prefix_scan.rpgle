**free
dcl-f Inventory keyed usage(*input);
dcl-ds Item qualified;
 DEPT char(1);
 ID packed(5:0);
 AMOUNT packed(18:2);
end-ds;
dcl-s Group char(1);
dcl-s Count int(5);
dcl-s Total packed(18:2);
dcl-s Equal ind;
setll Group Inventory;
Equal=%equal(Inventory);
reade Group Inventory Item;
dow not %eof(Inventory);
 Count+=1;
 Total+=Item.AMOUNT;
 reade Group Inventory Item;
enddo;
