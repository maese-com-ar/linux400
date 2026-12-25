**free
// Explicit Linux/400 RPG-FREE1 record contract, not an external file declaration.
dcl-ds Item qualified;
    ID char(10);
    NAME char(64);
    PRICE packed(8:2);
    QTY packed(10:0);
    ACTIVE char(1);
end-ds;
dcl-ds Detail qualified;
    ID char(10);
    NAME char(64);
    PRICE packed(8:2);
    QTY packed(10:0);
    AMOUNT packed(18:2);
end-ds;
dcl-s Rejected ind inz(*off);
if Item.QTY < 0;
    Rejected = *on;
else;
    Item.QTY += 1;
    Detail.ID = Item.ID;
    Detail.NAME = Item.NAME;
    Detail.PRICE = Item.PRICE;
    Detail.QTY = Item.QTY;
    Detail.AMOUNT = Item.PRICE * Item.QTY;
endif;
