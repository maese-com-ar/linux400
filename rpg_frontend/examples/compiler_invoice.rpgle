**free
// Business arithmetic compiled from an arbitrary source file, not a Cargo fixture.
dcl-s Price packed(20:2) inz(12.50);
dcl-s Qty packed(5:0) inz(2);
dcl-s Total packed(24:2);
Total=Amount(Price:Qty);
dcl-proc Amount;
    dcl-pi *n packed(24:2);
        Unit packed(20:2) value;
        Count packed(5:0) value;
    end-pi;
    dcl-ds Work qualified;
        Net packed(24:2);
    end-ds;
    Work.Net=Unit*Count;
    return Work.Net;
end-proc;
