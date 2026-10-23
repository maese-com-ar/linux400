**free
dcl-s A ind;
dcl-s B ind;
dcl-s C ind;
dcl-s Select ind inz(*on);
dcl-s N packed(4:0);
A = *off and (9999999999999999999999999999999 * 9999999999999999999999999999999 > 0);
B = *on or (9999999999999999999999999999999 * 9999999999999999999999999999999 > 0);
C = not A and B <> A;
if Select and C;
  if B;
    N = 7;
  else;
    N = 8;
  endif;
else;
  N = 9;
endif;
