00001D Qty             S              5I 0 INZ(3)
00002D Price           S              7P 2 INZ(12.50)
00003D Discount        S              5P 2 INZ(1.25)
00004D Total           S              9P 2
00005D Balance         S              9P 2
00006D Category        S              4A   INZ('SALE')
00007D Posted          S               N   INZ(*OFF)
00008C     Qty           MULT      Price         Total
00009C                   SUB       Discount      Total
00010C                   ADD       0.75          Total
00011C                   Z-SUB     Total         Balance
00012C     Category      IFEQ      'SALE'
00013C     Total         IFGE      37.00
00014C                   EVAL      Posted = *ON
00015C                   ENDIF
00016C                   ENDIF
00017C     Qty           DOWGT     1
00018C                   SUB       1             Qty
00019C                   ENDDO
00020C                   Z-ADD     *ZEROS        Discount
