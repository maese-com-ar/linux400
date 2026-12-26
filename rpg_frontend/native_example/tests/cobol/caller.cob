identification division.
program-id. RPGRECORD.
data division.
working-storage section.
copy "item_storage.cpy".
copy "detail_storage.cpy".
01 IN-LENGTH binary-long unsigned value ORD-ITEM-RECORD-BYTES.
01 OUT-CAPACITY binary-long unsigned value ORD-DETAIL-RECORD-BYTES.
01 RESULT-CODE binary-long unsigned.
linkage section.
copy "item_record.cpy".
copy "detail_record.cpy".
01 WRITTEN binary-long unsigned.
procedure division using ORD-ITEM-RECORD ORD-DETAIL-RECORD WRITTEN.
    call static "rpg_record_transform" using
        by reference ORD-ITEM-RECORD
        by value IN-LENGTH
        by reference ORD-DETAIL-RECORD
        by value OUT-CAPACITY
        by reference WRITTEN
        returning RESULT-CODE
    end-call
    goback returning RESULT-CODE.
end program RPGRECORD.
