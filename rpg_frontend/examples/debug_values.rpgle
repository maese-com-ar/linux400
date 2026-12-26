**free
// Source debugger example: reference parameter plus exact packed local/result.
dcl-s N int(5) inz(1);
dcl-s Total packed(18:2);
Total=Compute(N);
N+=1;
dcl-proc Compute;
    dcl-pi *n packed(18:2);
        Arg int(5);
    end-pi;
    dcl-s Price packed(18:2) inz(9007199254740992.03);
    Arg+=1;
    return Price+0.02;
end-proc;
