**free
dcl-pr P; A int(5); B int(5); end-pr;
dcl-s N int(5) inz(1);
Forward(N:N);
dcl-proc Forward;
  dcl-pi *n; Left int(5); Right int(5); end-pi;
  P(Left:Right);
end-proc;
