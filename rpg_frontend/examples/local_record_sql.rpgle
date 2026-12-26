**free
// The record model and SQL dispatcher remain explicitly separate.
dcl-f Orders keyed usage(*input:*update);
dcl-s Total packed(8:2);
Total=Adjust();
exec sql rollback;
dcl-proc Adjust;
    dcl-pi *n packed(8:2);
    end-pi;
    dcl-ds Row qualified;
        DEPT char(1);
        ID packed(5:0);
        AMOUNT packed(8:2);
    end-ds;
    chain ('A':1) Orders Row;
    exec sql select :Row.AMOUNT+1 into :Row.AMOUNT;
    update Orders Row;
    return Row.AMOUNT;
end-proc;
