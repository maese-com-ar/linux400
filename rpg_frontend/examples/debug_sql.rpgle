**free
// Explicit SQL dispatcher owns all effects; source debugging adds no cleanup SQL.
dcl-s State char(5) inz('HELLO');
dcl-s N int(5);
dcl-s NullFlag int(5);
dcl-s Total packed(10:2);
exec sql declare Lines cursor for select n from synthetic_debug_lines order by n;
exec sql begin;
exec sql open Lines;
NextLine();
dow State<>'02000';
  if NullFlag>=0;
    Total+=N;
  endif;
  NextLine();
enddo;
exec sql close Lines;
exec sql commit;
dcl-proc NextLine;
  dcl-s LocalN int(5) inz(7);
  dcl-s IsNull int(5);
  exec sql fetch next from Lines into :LocalN :IsNull;
  NullFlag=IsNull;
  if IsNull>=0 and State<>'02000';
    N=LocalN;
  endif;
end-proc;
