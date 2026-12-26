**free
// Interpreted profile. SQL responses need an explicitly supplied authorized driver.
dcl-s N int(5);
dcl-s Price packed(8:2);
dcl-s Total packed(10:2);
dcl-s NullFlag int(5);
dcl-s State char(5) inz('HELLO');
dcl-s Done ind;
exec sql declare Lines cursor for
    select n,price from (values(4,12.50),(5,NULL)) as synthetic(n,price) order by n;
exec sql begin;
exec sql open Lines;
dow State='00000';
    ReadLine();
enddo;
Done=*on;
exec sql close Lines;
exec sql commit;
dcl-proc ReadLine;
    dcl-pi *n;
    end-pi;
    exec sql fetch next from Lines into :N,:Price :NullFlag;
    if State='02000';
        return;
    endif;
    Accumulate();
end-proc;
dcl-proc Accumulate;
    if NullFlag<0;
        return;
    endif;
    Total+=Price*2;
end-proc;
