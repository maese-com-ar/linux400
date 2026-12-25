**free
dcl-f Orders keyed usage(*input:*update:*output:*delete);
dcl-ds Row qualified;
 DEPT char(1);ID packed(5:0);AMOUNT packed(8:2);
end-ds;
dcl-s Found ind;
chain ('A':2) Orders Row;
if %found(Orders);
 Row.AMOUNT+=1.25;
 update Orders Row;
endif;
Found=%found(Orders);
