identification division.
program-id. dayrun.
data division.
working-storage section.
01 argument-count-in binary-long.
01 report-key pic x(4096).
01 status-code binary-long.
01 order-count binary-long.
01 order-index binary-long.
01 amount-text pic x(18).
01 amount-decimal redefines amount-text pic 9(16)v99.
01 grand-total pic 9(20)v99 comp-3 value 0.
01 total-text pic z(19)9.99.
procedure division.
 accept argument-count-in from argument-number
 if argument-count-in not = 1
  call static "day_fail" returning status-code
  perform finish-run
 end-if
 accept report-key from argument-value
 call static "day_load" using
  by reference report-key by value length of report-key
  by reference order-count returning status-code
 if status-code not = 0 perform finish-run end-if
 perform varying order-index from 1 by 1 until order-index > order-count
  call static "day_amount" using
   by value order-index by reference amount-text
   by value length of amount-text returning status-code
  if status-code not = 0 perform finish-run end-if
  if amount-text is not numeric
   call static "day_fail" returning status-code
   perform finish-run
  end-if
  add amount-decimal to grand-total
   on size error
    call static "day_fail" returning status-code
    perform finish-run
  end-add
 end-perform
 move grand-total to total-text
 call static "day_print" using
  by reference total-text by value length of total-text
  returning status-code
 if status-code = 0
  display "ORDAPP CLOSED " function trim(report-key)
          " NET " function trim(total-text)
 end-if
 perform finish-run.
finish-run.
 call static "day_finish" returning status-code
 move status-code to return-code
 goback.
