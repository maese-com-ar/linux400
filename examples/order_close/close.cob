identification division.
program-id. orderclose.
data division.
working-storage section.
copy "ORDERS".
01 raw-batch pic x(4096).
01 raw-mode pic x(4096).
01 batch-id pic x(16).
01 run-mode pic x(4).
01 argc binary-long.
01 status-code binary-long.
01 line-number binary-long.
01 order-count binary-long value 3.
01 quantity binary-long.
01 line-total pic 9(12)v99 comp-3.
01 net-total pic 9(12)v99 comp-3 value 0.
01 tax-total pic 9(12)v99 comp-3 value 0.
01 gross-total pic 9(12)v99 comp-3 value 0.
01 money-text pic z(11)9.99.
01 quantity-text pic zzz9.
01 report-text pic x(2048) value spaces.
01 report-position binary-long value 1.
01 report-length binary-long.
01 newline pic x value x"0a".
procedure division.
 accept argc from argument-number
 if argc not = 2
  call static "order_fail" returning status-code
  perform finish-run
 end-if
 accept raw-batch from argument-value
 accept raw-mode from argument-value
 call static "order_begin" using
  by reference raw-batch by value length of raw-batch
  by reference raw-mode by value length of raw-mode
  returning status-code
 if status-code not = 0 perform finish-run end-if
 move raw-batch to batch-id
 move raw-mode to run-mode
 if run-mode = "DB"
  call static "order_load" using
   by reference batch-id by value length of batch-id
   by reference orders by value length of orders
   by reference order-count returning status-code
  if status-code not = 0 perform finish-run end-if
 end-if
 if run-mode = "BAD" move 0 to order-quantity(2) end-if
 string "ORDER CLOSE DEMO BATCH " function trim(batch-id) newline
  into report-text with pointer report-position end-string
 perform varying line-number from 1 by 1 until line-number > order-count
  move order-quantity(line-number) to quantity
  call static "order_validate_line" using
   by reference order-sku(line-number)
   by value length of order-sku(line-number) by value quantity
   returning status-code
  if status-code not = 0 perform finish-run end-if
  compute line-total = order-quantity(line-number) * order-price(line-number)
   on size error call static "order_fail" returning status-code
    perform finish-run
  end-compute
  add line-total to net-total
   on size error call static "order_fail" returning status-code
    perform finish-run
  end-add
  move line-total to money-text
  move quantity to quantity-text
  string "ORDER " order-id(line-number) " ITEM "
   function trim(order-sku(line-number)) " QTY "
   function trim(quantity-text) " NET " function trim(money-text) newline
   into report-text with pointer report-position end-string
 end-perform
 compute tax-total rounded = net-total * 0.10
 compute gross-total = net-total + tax-total
 move net-total to money-text
 string "NET " function trim(money-text) into report-text
  with pointer report-position end-string
 move tax-total to money-text
 string " TAX " function trim(money-text) into report-text
  with pointer report-position end-string
 move gross-total to money-text
 string " GROSS " function trim(money-text) newline into report-text
  with pointer report-position end-string
 compute report-length = report-position - 1
 call static "order_publish" using
  by reference batch-id by value length of batch-id
  by reference report-text by value report-length
  returning status-code
 if status-code = 0 display "ORDER_CLOSE_COMPLETE" end-if
 perform finish-run.
finish-run.
 call static "order_finish" returning status-code
 move status-code to return-code
 goback.
