**free
dcl-s N int(5) inz(7);
dcl-s State char(5) inz('HELLO');
exec sql begin;
ReadValue(N);
exec sql commit;
N=99;
return;
exec sql rollback;
dcl-proc ReadValue;
    dcl-pi *n;
        A int(5);
    end-pi;
    A+=1;
    exec sql select :A into :A;
    A+=2;
    exec sql update synthetic set value=:A;
end-proc;
