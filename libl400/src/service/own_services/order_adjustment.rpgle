**free
// Own finite adjustment application, not general IBM RPG compatibility.
dcl-f Orders keyed usage(*input:*update);
dcl-ds Row qualified;
  DEPT char(1);
  ID packed(5:0);
  AMOUNT packed(18:2);
end-ds;
dcl-s Dept char(1);
dcl-s Ident packed(5:0);
dcl-s Delta packed(18:2);
dcl-s After packed(18:2);
dcl-s Found ind;
dcl-s Mode int(5);
chain (Dept:Ident) Orders Row;
Found=%found(Orders);
if Found;
  exec sql select cast(:Row.AMOUNT as decimal(18,2)) + cast(:Delta as decimal(18,2)) into :After;
  Row.AMOUNT=After;
  update Orders Row;
endif;
if Mode=1;
  exec sql commit;
endif;
if Mode=2;
  exec sql rollback;
endif;
