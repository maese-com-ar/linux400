**free
// Procedure-local fields remain live only while this scope is active.
dcl-s Result int(5);
Result=NextValue();
dcl-proc NextValue;
    dcl-pi *n int(5);
    end-pi;
    dcl-ds Detail qualified;
        Value int(5) inz(7);
    end-ds;
    exec sql select :Detail.Value+1 into :Detail.Value;
    return Detail.Value;
end-proc;
