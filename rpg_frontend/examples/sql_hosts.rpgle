**free
dcl-ds Row qualified;
  ID char(10) inz('A1');
  NAME char(64) inz('Same');
  PRICE packed(8:2) inz(12.50);
end-ds;
dcl-s PriceNull int(5) inz(-1);
dcl-s Search char(64) inz('Same');
dcl-s Limit int(5) inz(20);
exec sql INSERT INTO fixture_events(name, price)
  VALUES (:Row.NAME, :Row.PRICE :PriceNull);
exec sql SELECT id, name, price
  INTO :Row.ID, :Row.NAME, :Row.PRICE INDICATOR :PriceNull
  FROM fixture_items WHERE name = RTRIM(:Search) LIMIT :Limit;
