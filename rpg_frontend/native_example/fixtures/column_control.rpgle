00001 * RPG-COLUMN1: bounded loops and physical diagnostic sites.
00002  dcl-s Phase int(5);
00003D N               S              5I 0
00004D Total           S             10P 2
00005  dcl-s Note char(8);
00006C                   EVAL      Note='A; B' // literal semicolon is data
00007C     N             DOWLT     5
00008C                   ADD       1             N
00009C     N             IFEQ      2
00010C                   ITER      
00011C                   ENDIF     
00012C                   IF        N=4
00013C                   LEAVE     
00014C                   ENDIF     
00015C                   EVAL      Total+=N*0.10
00016C                   ENDDO     
00017C                   DOU       N>=6
00018C                   EVAL      N+=1
00019C                   ENDDO     
00020C                   IF        Phase=1
00021C                   EVAL      N=32767
00022C                   EVAL      N+=1
00023C                   ENDIF     
00024C                   RETURN    
00025C                   EVAL      Total=99
