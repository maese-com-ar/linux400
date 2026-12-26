**free
// ORDAPP order review. Price is the current item price in exact cents.
dcl-s Price packed(8:2);
dcl-s Qty packed(10:0);
dcl-s Total packed(18:2);
Total = Price * Qty;
