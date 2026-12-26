       01 seed-data.
          05 filler pic x(4) value "1001".
          05 filler pic x(8) value "WIDGET".
          05 filler pic 9(4) value 3.
          05 filler pic 9(6)v99 value 19.99.
          05 filler pic x(4) value "1002".
          05 filler pic x(8) value "TAPE".
          05 filler pic 9(4) value 7.
          05 filler pic 9(6)v99 value 0.10.
          05 filler pic x(4) value "1003".
          05 filler pic x(8) value "NUT".
          05 filler pic 9(4) value 2.
          05 filler pic 9(6)v99 value 1.25.
       01 orders redefines seed-data.
          05 order-row occurs 3 times.
             10 order-id pic x(4).
             10 order-sku pic x(8).
             10 order-quantity pic 9(4).
             10 order-price pic 9(6)v99.
