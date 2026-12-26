**free
dcl-f Inventory keyed usage(*input);
dcl-ds Item qualified;
 DEPT char(1);
 ID packed(5:0);
 AMOUNT packed(18:2) inz(99.25);
 AMOUNT_NULL int(5);
end-ds;
dcl-s First packed(18:2);
dcl-s FirstNull int(5);
dcl-s Last packed(18:2);
dcl-s LastNull int(5);
setll ('A':2) Inventory;
read Inventory Item;
First=Item.AMOUNT;
FirstNull=Item.AMOUNT_NULL;
read Inventory Item;
Last=Item.AMOUNT;
LastNull=Item.AMOUNT_NULL;
