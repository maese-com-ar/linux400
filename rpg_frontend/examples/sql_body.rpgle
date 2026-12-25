**free
// Complete supported body; engine qualification still requires an authorized driver.
dcl-s N int(5) inz(7);
dcl-s Price packed(8:2);
dcl-s Total packed(10:2);
dcl-s NullFlag int(5);
dcl-s State char(5) inz('HELLO');
dcl-s Done ind;
exec sql declare Lines cursor for
    select n,price from (values(4,12.50),(5,NULL)) as synthetic(n,price) order by n;
exec sql begin;
exec sql open Lines;
exec sql fetch next from Lines into :N,:Price :NullFlag;
if State='00000' and NullFlag>=0;
    Total+=Price*2;
endif;
exec sql fetch next from Lines into :N,:Price :NullFlag;
if NullFlag>=0;
    Total+=Price*2;
endif;
exec sql fetch next from Lines into :N,:Price :NullFlag;
if State='02000';
    Done=*on;
else;
    Total=999999999999;
endif;
exec sql close Lines;
exec sql commit;
