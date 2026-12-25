**free
dcl-s Huge packed(31:0) inz(9999999999999999999999999999999);
dcl-s Tiny packed(31:31) inz(0.0000000000000000000000000000001);
dcl-s Result packed(18:2);
dcl-s N packed(10:0) inz(2);
dcl-s Text char(16) inz('O''Brien;//');
dcl-s Quoted char(32) inz('quote \" // ;');
dcl-s Same ind;
dcl-s Ordered ind;
N = (N + 3) * 4 - 1;
N *= 2;
N -= 1;
Result = 999999.99 * 9999999999;
Tiny = +Tiny - 0;
Ordered = Huge > Tiny and -Huge < -Tiny and Huge >= Huge and Tiny <= Tiny and Huge <> Tiny;
Same = Text = 'O''Brien;//' and Text > 'A' and Text <> 'Other';
