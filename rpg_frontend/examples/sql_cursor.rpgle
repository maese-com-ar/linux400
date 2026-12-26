**free
// Syntax/model only. A caller supplies a Session and dispatches each instruction.
dcl-s Filter int(5) inz(1);
dcl-s Id int(5) inz(7);
dcl-s Name char(8) inz('Keep');
dcl-s NullFlag int(5);
exec sql declare Orders no scroll cursor without hold for
    select id,name from synthetic where id >= :Filter order by id;
exec sql begin work;
exec sql open Orders;
exec sql fetch next from Orders into :Id,:Name :NullFlag;
exec sql close Orders;
exec sql commit work;
exec sql start transaction;
exec sql rollback work;
