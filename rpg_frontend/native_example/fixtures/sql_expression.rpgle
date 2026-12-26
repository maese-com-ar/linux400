**free
dcl-s N int(5) inz(1);
dcl-s R int(5);
dcl-s State char(5) inz('HELLO');
exec sql begin;
R=ReadValue(N)+N;
exec sql commit;
return;
exec sql rollback;
dcl-proc ReadValue;
    dcl-pi *n int(5);
        A int(5);
    end-pi;
    exec sql select :A into :A;
    A+=1;
    return A;
end-proc;
