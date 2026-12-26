00001 * RPG-COLUMN1: free declarations and fixed C calculations.
00002  dcl-ds Item qualified;
00003      ID char(10);
00004      NAME char(64);
00005      PRICE packed(8:2);
00006      QTY packed(10:0);
00007      ACTIVE char(1);
00008  end-ds;
00009  dcl-ds Detail qualified;
00010      ID char(10);
00011      NAME char(64);
00012      PRICE packed(8:2);
00013      QTY packed(10:0);
00014      AMOUNT packed(18:2);
00015  end-ds;
00016  dcl-s Rejected ind inz(*off);
00017C                   IF        Item.QTY < 0
00018C                   EVAL      Rejected = *on
00019C                   ELSE      
00020C                   EVAL      Item.QTY += 1
00021C                   EVAL      Detail.ID = Item.ID
00022C                   EVAL      Detail.NAME = Item.NAME
00023C                   EVAL      Detail.PRICE = Item.PRICE
00024C                   EVAL      Detail.QTY = Item.QTY
00025C                   EVAL      Detail.AMOUNT = Item.PRICE * Item.QTY
00026C                   ENDIF     
