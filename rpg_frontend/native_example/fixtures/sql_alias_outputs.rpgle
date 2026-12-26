**free
dcl-s N int(5) inz(1);
exec sql begin;
ReadBoth(N:N);
exec sql commit;
return;
exec sql rollback;
dcl-proc ReadBoth;
    dcl-pi *n;
        A int(5);
        B int(5);
    end-pi;
    exec sql select 1,2 into :A,:B;
end-proc;
