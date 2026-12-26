**free
// SQL stays on global hosts; computation uses VALUE parameters and automatic locals.
dcl-s N int(5);
dcl-s Price packed(8:2);
dcl-s Qty int(5) inz(2);
dcl-s Line packed(10:2);
dcl-s Total packed(10:2);
dcl-s NullFlag int(5);
dcl-s State char(5) inz('HELLO');
exec sql declare Lines cursor for
    select n,price from (values(4,12.50),(5,NULL)) as synthetic(n,price) order by n;
exec sql begin;
exec sql open Lines;
dow State='00000';
    ReadLine();
enddo;
exec sql close Lines;
exec sql commit;
dcl-proc ReadLine;
    exec sql fetch next from Lines into :N,:Price :NullFlag;
    if State='02000' or NullFlag<0;
        return;
    endif;
    Line=Amount(Price:Qty);
    Total+=Line;
end-proc;
dcl-proc Amount;
    dcl-pi *n packed(10:2);
        Price packed(8:2) value;
        Qty int(5) value;
    end-pi;
    dcl-s Cost packed(10:2);
    Cost=Price*Qty;
    return Cost;
end-proc;
