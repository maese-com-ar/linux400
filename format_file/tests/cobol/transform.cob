identification division.
program-id. FORMATDEMO.
data division.
working-storage section.
copy "item_storage.cpy".
copy "detail_storage.cpy".
copy "empty_storage.cpy".
01 SAVED-ITEM pic x(ORD-ITEM-RECORD-BYTES).
01 WS-ID pic x(10).
01 WS-ID-LEN binary-long unsigned.
01 WS-NAME pic x(64).
01 WS-NAME-LEN binary-long unsigned.
01 WS-PRICE-TEXT pic x(10).
01 WS-PRICE-LEN binary-long unsigned.
01 WS-PRICE pic s9(6)v99 comp-3.
01 WS-QTY pic s9(10) comp-3.
01 WS-QTY-EDIT pic -(10)9.
01 WS-QTY-LEN binary-long unsigned.
01 WS-AMOUNT pic s9(16)v99 comp-3.
01 WS-AMOUNT-EDIT pic -(16)9.99.
01 WS-CONTRACT binary-long unsigned.
linkage section.
copy "item_record.cpy".
copy "detail_record.cpy".
copy "empty_record.cpy".
procedure division using ORD-ITEM-RECORD ORD-DETAIL-RECORD
    ORD-EMPTY-RECORD.
    move length of ORD-ITEM-RECORD to WS-CONTRACT
    if WS-CONTRACT not = ORD-ITEM-RECORD-BYTES goback returning 70 end-if
    move length of ORD-DETAIL-RECORD to WS-CONTRACT
    if WS-CONTRACT not = ORD-DETAIL-RECORD-BYTES goback returning 70 end-if
    move ORD-ITEM-F-PRICE-PRECISION to WS-CONTRACT
    if WS-CONTRACT not = 8 goback returning 70 end-if
    move ORD-ITEM-F-PRICE-SCALE to WS-CONTRACT
    if WS-CONTRACT not = 2 goback returning 70 end-if
    move ORD-ITEM-F-QTY-PRECISION to WS-CONTRACT
    if WS-CONTRACT not = 10 goback returning 70 end-if
    move ORD-DETAIL-F-AMOUNT-PRECISION to WS-CONTRACT
    if WS-CONTRACT not = 18 goback returning 70 end-if
    perform ORD-ITEM-GET-ID
    if ORD-ITEM-STATUS not = 0 goback returning ORD-ITEM-STATUS end-if
    move ORD-ITEM-VALUE(1:10) to WS-ID
    move ORD-ITEM-LENGTH to WS-ID-LEN
    perform ORD-ITEM-GET-NAME
    if ORD-ITEM-STATUS not = 0 goback returning ORD-ITEM-STATUS end-if
    move ORD-ITEM-VALUE to WS-NAME
    move ORD-ITEM-LENGTH to WS-NAME-LEN
    perform ORD-ITEM-GET-PRICE
    if ORD-ITEM-STATUS not = 0 goback returning ORD-ITEM-STATUS end-if
    move ORD-ITEM-VALUE(1:10) to WS-PRICE-TEXT
    move ORD-ITEM-LENGTH to WS-PRICE-LEN
    compute WS-PRICE = function numval(ORD-ITEM-VALUE(1:ORD-ITEM-LENGTH))
    end-compute
    perform ORD-ITEM-GET-QTY
    if ORD-ITEM-STATUS not = 0 goback returning ORD-ITEM-STATUS end-if
    compute WS-QTY = function numval(ORD-ITEM-VALUE(1:ORD-ITEM-LENGTH))
    end-compute
    perform ORD-ITEM-GET-ACTIVE
    if ORD-ITEM-STATUS not = 0 goback returning ORD-ITEM-STATUS end-if

    *> Check generated setter failures preserve the complete caller record.
    move ORD-ITEM-RECORD to SAVED-ITEM
    compute ORD-ITEM-LENGTH = ORD-ITEM-F-ID-WIDTH + 1
    end-compute
    move all 'X' to ORD-ITEM-VALUE
    perform ORD-ITEM-SET-ID
    if ORD-ITEM-STATUS not = 4 or ORD-ITEM-RECORD not = SAVED-ITEM
        goback returning 71
    end-if
    move 1 to ORD-ITEM-LENGTH
    move low-values to ORD-ITEM-VALUE
    perform ORD-ITEM-SET-ID
    if ORD-ITEM-STATUS not = 5 or ORD-ITEM-RECORD not = SAVED-ITEM
        goback returning 72
    end-if

    add 1 to WS-QTY on size error goback returning 73 end-add
    compute WS-AMOUNT = WS-PRICE * WS-QTY
        on size error goback returning 74
    end-compute
    move WS-QTY to WS-QTY-EDIT
    move function trim(WS-QTY-EDIT leading) to ORD-ITEM-VALUE
    compute ORD-ITEM-LENGTH = function length(
        function trim(WS-QTY-EDIT leading))
    end-compute
    perform ORD-ITEM-SET-QTY
    if ORD-ITEM-STATUS not = 0 goback returning ORD-ITEM-STATUS end-if
    move ORD-ITEM-LENGTH to WS-QTY-LEN
    perform ORD-ITEM-GET-ACTIVE
    if ORD-ITEM-STATUS not = 0 goback returning ORD-ITEM-STATUS end-if
    perform ORD-ITEM-SET-ACTIVE
    if ORD-ITEM-STATUS not = 0 goback returning ORD-ITEM-STATUS end-if

    perform ORD-DETAIL-INIT
    move WS-ID to ORD-DETAIL-VALUE
    move WS-ID-LEN to ORD-DETAIL-LENGTH
    perform ORD-DETAIL-SET-ID
    if ORD-DETAIL-STATUS not = 0 goback returning ORD-DETAIL-STATUS end-if
    move WS-NAME to ORD-DETAIL-VALUE
    move WS-NAME-LEN to ORD-DETAIL-LENGTH
    perform ORD-DETAIL-SET-NAME
    if ORD-DETAIL-STATUS not = 0 goback returning ORD-DETAIL-STATUS end-if
    move WS-PRICE-TEXT to ORD-DETAIL-VALUE
    move WS-PRICE-LEN to ORD-DETAIL-LENGTH
    perform ORD-DETAIL-SET-PRICE
    if ORD-DETAIL-STATUS not = 0 goback returning ORD-DETAIL-STATUS end-if
    move function trim(WS-QTY-EDIT leading) to ORD-DETAIL-VALUE
    move WS-QTY-LEN to ORD-DETAIL-LENGTH
    perform ORD-DETAIL-SET-QTY
    if ORD-DETAIL-STATUS not = 0 goback returning ORD-DETAIL-STATUS end-if
    move WS-AMOUNT to WS-AMOUNT-EDIT
    move function trim(WS-AMOUNT-EDIT leading) to ORD-DETAIL-VALUE
    compute ORD-DETAIL-LENGTH = function length(
        function trim(WS-AMOUNT-EDIT leading))
    end-compute
    perform ORD-DETAIL-SET-AMOUNT
    if ORD-DETAIL-STATUS not = 0 goback returning ORD-DETAIL-STATUS end-if
    perform ORD-EMPTY-INIT
    goback returning 0.
copy "item_procedures.cpy".
copy "detail_procedures.cpy".
copy "empty_procedures.cpy".
end program FORMATDEMO.
