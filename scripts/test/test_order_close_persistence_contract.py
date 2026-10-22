#!/usr/bin/env python3
"""Small native bridge contract tests. Mock transport; NOT PostgreSQL acceptance.

Compiles only service.c and a tiny scripted runtime ABI into a temporary DSO.
No Cargo, daemon, database, container or host configuration is involved.
"""
import ctypes
import os
from pathlib import Path
import subprocess
import tempfile
import unittest


ROOT = Path(__file__).resolve().parents[2]
PAYLOAD = "ORDER CLOSE DEMO BATCH B01\nNET 63.17 TAX 6.32 GROSS 69.49\n"
ROWS = [("1001", "WIDGET", "3", "19.99"), ("1002", "TAPE", "7", "0.10"), ("1003", "NUT", "2", "1.25")]


def sql(statement):
    return "RUNSQL SQL('" + statement.replace("'", "''") + "')"


MOCK = r'''
#include <stdint.h>
#include <stdio.h>
#include <string.h>
#include <stdbool.h>
static struct { char command[16400]; unsigned int code; char message[2048]; char fields[4][9][2050];
                bool present[4][9]; } steps[32];
static unsigned int count, next, current, cpf;
static char error[256];
void mock_reset(void) {count=next=current=cpf=0;error[0]=0;memset(steps,0,sizeof steps);}
void mock_step(const char *command,unsigned int code) {
 if(count>=32||strlen(command)>=16400){snprintf(error,sizeof error,"step limit");return;}
 strcpy(steps[count].command,command);steps[count++].code=code;
}
void mock_row_field(unsigned int row,unsigned int column,const char *value) {
 if(!count||row>=4||column>=9||strlen(value)>=2050){snprintf(error,sizeof error,"field limit");return;}
 strcpy(steps[count-1].fields[row][column],value);steps[count-1].present[row][column]=true;
}
void mock_message(const char *value) {
 if(!count||strlen(value)>=sizeof steps[0].message){snprintf(error,sizeof error,"message limit");return;}
 strcpy(steps[count-1].message,value);
}
uint32_t l400_result_message(unsigned char *buffer,uint32_t capacity,uint32_t *length) {
 const char *value=steps[current].message;*length=(uint32_t)strlen(value);
 if(*length>=capacity)return 3;
 memcpy(buffer,value,*length);return 0;
}
void mock_field(unsigned int column,const char *value) {mock_row_field(0,column,value);}
const char *mock_error(void) {return error;}
unsigned int mock_remaining(void) {return count-next;}
uint32_t l400_command_buffer(const unsigned char *command,uint32_t length) {
 if(next>=count||strlen(steps[next].command)!=length||memcmp(steps[next].command,command,length)) {
  snprintf(error,sizeof error,"Unexpected command %u: %.180s",next,command);return cpf=9898;
 }
 current=next++;return cpf=steps[current].code;
}
uint32_t l400_result_cstring(uint32_t table,uint32_t row,uint32_t column,
 unsigned char *buffer,uint32_t capacity,uint32_t *length) {
 if(table||row>=4||column>=9||!steps[current].present[row][column]){*length=0;return 2;}
 const char *value=steps[current].fields[row][column];*length=(uint32_t)strlen(value);
 if(*length>=capacity)return 3;
 memcpy(buffer,value,*length+1);return 0;
}
unsigned int l400_last_cpf_code(void) {return cpf;}
void l400_clear_status(void) {cpf=0;}
void l400_set_status_cpf(const char *value) {unsigned int code=0;sscanf(value,"CPF%u",&code);cpf=code;}
unsigned int l400_finish_program(void) {return cpf?1:0;}
bool l400_runtime_configured(void) {return true;}
'''


class PersistenceContract(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.temporary = tempfile.TemporaryDirectory(prefix="order-close-contract-")
        directory = Path(cls.temporary.name)
        (directory / "mock.c").write_text(MOCK)
        subprocess.run(["cc", "-std=c17", "-Wall", "-Wextra", "-Werror", "-fPIC", "-shared",
                        str(ROOT / "examples/order_close/service.c"), str(directory / "mock.c"),
                        "-o", str(directory / "bridge.so")], check=True, timeout=30)
        cls.bridge = ctypes.CDLL(str(directory / "bridge.so"))
        cls.bridge.mock_step.argtypes = [ctypes.c_char_p, ctypes.c_uint]
        cls.bridge.mock_message.argtypes = [ctypes.c_char_p]
        cls.bridge.mock_field.argtypes = [ctypes.c_uint, ctypes.c_char_p]
        cls.bridge.mock_row_field.argtypes = [ctypes.c_uint, ctypes.c_uint, ctypes.c_char_p]
        cls.bridge.order_load.argtypes = [ctypes.c_char_p, ctypes.c_int32, ctypes.c_char_p, ctypes.c_int32, ctypes.POINTER(ctypes.c_int32)]
        cls.bridge.mock_error.restype = ctypes.c_char_p
        cls.bridge.order_begin.argtypes = [ctypes.c_char_p, ctypes.c_int32, ctypes.c_char_p, ctypes.c_int32]
        cls.bridge.order_validate_line.argtypes = [ctypes.c_char_p, ctypes.c_int32, ctypes.c_int32]
        cls.bridge.order_publish.argtypes = [ctypes.c_char_p, ctypes.c_int32, ctypes.c_char_p, ctypes.c_int32]

    @classmethod
    def tearDownClass(cls):
        cls.temporary.cleanup()

    def setUp(self):
        self.bridge.mock_reset()
        self.payload = PAYLOAD

    def tearDown(self):
        self.assertEqual(self.bridge.mock_error(), b"")
        self.assertEqual(self.bridge.mock_remaining(), 0)

    def step(self, command, code=0, fields=None):
        self.bridge.mock_step(command.encode(), code)
        for column, value in (fields or {}).items():
            self.bridge.mock_field(column, value.encode())

    def load(self, rows=ROWS, expected=0, begin_code=0, query_code=0, start=True):
        if start:
            self.assertEqual(self.bridge.order_begin(b"B01", 3, b"DB", 2), 0)
        records = ctypes.create_string_buffer(b"?" * 72, 72)
        count = ctypes.c_int32(-17)
        self.step("STRCMTCTL", begin_code)
        if not begin_code:
            self.step(sql("SELECT ordid,sku,quantity,price FROM orddemo.orders WHERE batch='B01' ORDER BY ordid LIMIT 4 FOR SHARE"), query_code)
            for row, fields in enumerate(rows):
                for column, field in enumerate(fields):
                    if field is not None:
                        self.bridge.mock_row_field(row, column, field.encode())
            if expected:
                self.step("ROLLBACK")
        self.assertEqual(self.bridge.order_load(b"B01", 3, records, 72, ctypes.byref(count)), expected)
        if expected:
            self.assertEqual(records.raw, b"?" * 72)
            self.assertEqual(count.value, -17)
        return records.raw, count.value

    def begin(self, mode=b"DB", rows=ROWS):
        self.assertEqual(self.bridge.order_begin(b"B01", 3, mode, len(mode)), 0)
        if mode == b"DB":
            self.load(rows, start=False)
        for _, sku, quantity, _ in rows:
            sku = sku.encode()
            self.assertEqual(self.bridge.order_validate_line(sku, len(sku), int(quantity)), 0)

    def queue(self):
        self.step("DSPOUTQ OUTQ(ORDDEMO/ORDOUT)", fields={1: "queue-1"})

    def read_ledger(self, payload=None, receipt="", queue_id="queue-1"):
        self.queue()
        self.step(sql("SELECT payload,receipt,queueid FROM orddemo.ordclose WHERE batch='B01' FOR UPDATE"),
                  fields=None if payload is None else {0: payload, 1: receipt, 2: queue_id})

    def reserve(self, shortage=None, commit=0):
        self.read_ledger()
        escaped = self.payload.replace("'", "''")
        self.step(sql(f"INSERT INTO orddemo.ordclose(batch,payload,receipt,queueid) VALUES('B01','{escaped}','','queue-1')"))
        for sku, quantity in [("NUT", 2), ("TAPE", 7), ("WIDGET", 3)]:
            self.step(sql(f"UPDATE orddemo.ordstock SET quantity=quantity-{quantity} WHERE sku='{sku}' AND quantity>={quantity} RETURNING sku"),
                      fields=None if sku == shortage else {0: sku})
            if sku == shortage:
                return
        self.step("COMMIT", commit)

    def spool(self, code=0, state="Ready", queue_id="queue-1"):
        escaped = self.payload.replace("'", "''")
        self.step(f"L400SPOOL OUTQ(ORDDEMO/ORDOUT) NAME(ORDCLOSE) KEY(order-close-db-B01) TEXT('{escaped}')",
                  code, {0: "7", 7: queue_id, 8: state})

    def save_receipt(self, code=0, present=True):
        escaped = self.payload.replace("'", "''")
        self.step(sql(f"UPDATE orddemo.ordclose SET receipt='7' WHERE batch='B01' AND payload='{escaped}' AND queueid='queue-1' AND (receipt='' OR receipt='7') RETURNING batch"),
                  code, {0: "B01"} if present else None)

    def control(self, code=0):
        self.step("CHGDTAARA DTAARA(ORDDEMO/LASTRUN) VALUE('B01:7')", code)

    def publish(self, code=0):
        payload = self.payload.encode()
        self.assertEqual(self.bridge.order_publish(b"B01", 3, payload, len(payload)), code)
        self.assertEqual(self.bridge.order_finish(), 0 if code == 0 else 1)

    def test_fresh_commit_precedes_output_and_receipt(self):
        self.begin(); self.reserve(); self.spool(); self.save_receipt(); self.control(); self.publish()

    def test_retry_pending_output_never_updates_stock(self):
        self.begin(); self.read_ledger(self.payload); self.step("COMMIT")
        self.spool(); self.save_receipt(); self.control(); self.publish()

    def test_retained_receipt_is_inspected_without_republishing(self):
        self.begin(); self.read_ledger(self.payload, "7"); self.step("COMMIT")
        self.step("DSPSPLF SPLF(7)", fields={1: self.payload, 3: "Delivered"})
        self.save_receipt(); self.control(); self.publish()

    def test_missing_retained_report_is_not_replaced(self):
        self.begin(); self.read_ledger(self.payload, "7"); self.step("COMMIT")
        self.step("DSPSPLF SPLF(7)", 9801); self.publish(9801)

    def test_cancelled_report_is_not_a_successful_close(self):
        self.begin(); self.read_ledger(self.payload, "7"); self.step("COMMIT")
        self.step("DSPSPLF SPLF(7)", fields={1: self.payload, 3: "Cancelled"}); self.publish(6)

    def test_changed_payload_rolls_back_without_output(self):
        self.begin(); self.read_ledger("DIFFERENT"); self.step("ROLLBACK"); self.publish(6)

    def test_shortage_rolls_back_earlier_stock_and_outbox(self):
        self.begin(); self.reserve(shortage="TAPE"); self.step("ROLLBACK"); self.publish(6)

    def test_existing_caller_transaction_is_never_ended(self):
        self.load(expected=1234, begin_code=1234)
        self.assertEqual(self.bridge.order_finish(), 1)
        self.assertEqual(self.bridge.l400_last_cpf_code(), 1234)

    def test_sql_failure_preserves_cpf_across_rollback(self):
        self.begin(); self.queue()
        self.step(sql("SELECT payload,receipt,queueid FROM orddemo.ordclose WHERE batch='B01' FOR UPDATE"), 4321)
        self.step("ROLLBACK"); self.publish(4321)

    def test_sqlstate_is_logged_before_rollback_replaces_last_result(self):
        self.begin(); self.read_ledger()
        escaped = self.payload.replace("'", "''")
        self.step(sql(f"INSERT INTO orddemo.ordclose(batch,payload,receipt,queueid) VALUES('B01','{escaped}','','queue-1')"), 1)
        self.bridge.mock_message(b"SQLSTATE(23505) duplicate synthetic batch")
        self.step("ROLLBACK")
        with tempfile.TemporaryFile() as captured:
            original = os.dup(2)
            try:
                os.dup2(captured.fileno(), 2)
                self.publish(1)
            finally:
                os.dup2(original, 2)
                os.close(original)
            captured.seek(0)
            self.assertIn(b"Order-close SQL CPF0001: SQLSTATE(23505)", captured.read())
        self.assertEqual(self.bridge.l400_last_cpf_code(), 1)

    def test_unconfirmed_rollback_preserves_original_failure(self):
        self.begin(); self.reserve(shortage="WIDGET"); self.step("ROLLBACK", 9898); self.publish(6)

    def test_changed_queue_identity_rejects_pending_retry(self):
        self.begin(); self.read_ledger(self.payload, queue_id="different-queue")
        self.step("ROLLBACK"); self.publish(6)

    def test_queue_replaced_during_publish_is_reported_as_partial(self):
        self.begin(); self.reserve(); self.spool(queue_id="different-queue"); self.publish(6)

    def test_malformed_receipt_never_becomes_a_command(self):
        self.begin(); self.read_ledger(self.payload, "7) EXTRA(X)")
        self.step("ROLLBACK"); self.publish(6)

    def test_changed_retained_report_cannot_update_control(self):
        self.begin(); self.read_ledger(self.payload, "7"); self.step("COMMIT")
        self.step("DSPSPLF SPLF(7)", fields={1: "CHANGED", 3: "Ready"}); self.publish(6)

    def test_exact_payload_retains_trailing_spaces(self):
        self.payload += "  "
        self.begin(); self.read_ledger(self.payload); self.step("COMMIT")
        self.spool(); self.save_receipt(); self.control(); self.publish()

    def test_lost_commit_reply_has_no_automatic_retry_or_output(self):
        self.begin(); self.reserve(commit=9898); self.publish(9898)

    def test_spool_failure_leaves_committed_pending_report(self):
        self.begin(); self.reserve(); self.spool(code=9801); self.publish(9801)

    def test_receipt_failure_preserves_spool_effect_and_cpf(self):
        self.begin(); self.reserve(); self.spool(); self.save_receipt(code=9802); self.publish(9802)

    def test_missing_ledger_at_receipt_write_does_not_mark_control(self):
        self.begin(); self.reserve(); self.spool(); self.save_receipt(present=False); self.publish(6)

    def test_control_failure_occurs_after_retained_receipt(self):
        self.begin(); self.reserve(); self.spool(); self.save_receipt(); self.control(code=9801); self.publish(9801)

    def test_sql_and_cl_literals_are_escaped_independently(self):
        self.payload = "CUSTOMER O'BRIEN\n"
        self.begin(); self.reserve(); self.spool(); self.save_receipt(); self.control(); self.publish()

    def test_loaded_display_bytes_are_exact_and_decimal(self):
        records, count = self.load()
        self.assertEqual(count, 3)
        self.assertEqual(records, b"1001WIDGET  0003000019991002TAPE    0007000000101003NUT     000200000125")
        self.step("ROLLBACK")
        self.assertEqual(self.bridge.order_finish(), 1)
        self.assertEqual(self.bridge.l400_last_cpf_code(), 9898)

    def test_single_row_count_and_maximum_display_values(self):
        records, count = self.load([("A001", "WIDGET", "9999", "999999.99")])
        self.assertEqual(count, 1)
        self.assertEqual(records, b"A001WIDGET  999999999999" + b" " * 48)
        self.step("ROLLBACK"); self.assertEqual(self.bridge.order_finish(), 1)

    def test_empty_batch_never_uses_the_copybook(self):
        self.load(rows=[], expected=6)

    def test_fourth_row_rejects_entire_batch_without_truncating(self):
        self.load(rows=ROWS + [("1004", "NUT", "1", "0.01")], expected=6)

    def test_missing_required_field_keeps_caller_buffers(self):
        self.load(rows=[("1001", "NUT", "2", None)], expected=6)

    def test_duplicate_order_ids_are_rejected(self):
        self.load(rows=[ROWS[0], ROWS[0]], expected=6)

    def test_invalid_quantities_do_not_truncate_or_wrap(self):
        for quantity in ["0", "-1", "10000", "1x", "1.0", "999999999999999999999999"]:
            with self.subTest(quantity=quantity):
                self.bridge.mock_reset()
                self.load(rows=[("1001", "NUT", quantity, "1.00")], expected=6)

    def test_invalid_prices_never_use_float_or_partial_values(self):
        for price in ["-0.01", "1", "1.1", "1.001", "1000000.00", "NaN", "1e2", "0.10');COMMIT;--"]:
            with self.subTest(price=price):
                self.bridge.mock_reset()
                self.load(rows=[("1001", "NUT", "1", price)], expected=6)

    def test_invalid_ids_and_skus_are_not_silently_padded_or_cut(self):
        for order_id, sku in [("10001", "NUT"), ("1001", "LOWERcase"), ("1001", "NUT "), ("1001", "TOOLONGSKU"), ("", "NUT")]:
            with self.subTest(order_id=order_id, sku=sku):
                self.bridge.mock_reset()
                self.load(rows=[(order_id, sku, "1", "1.00")], expected=6)

    def test_load_query_error_rolls_back_only_owned_unit(self):
        self.load(expected=4321, query_code=4321)
        self.assertEqual(self.bridge.order_finish(), 1)
        self.assertEqual(self.bridge.l400_last_cpf_code(), 4321)

    def test_calculation_failure_rolls_back_loaded_unit_on_finish(self):
        self.load()
        self.assertEqual(self.bridge.order_fail(), 6)
        self.step("ROLLBACK")
        self.assertEqual(self.bridge.order_finish(), 1)
        self.assertEqual(self.bridge.l400_last_cpf_code(), 6)
        self.assertEqual(self.bridge.order_finish(), 1)

    def test_changed_quantity_is_not_accepted_after_input_load(self):
        self.load()
        self.assertEqual(self.bridge.order_validate_line(b"WIDGET", 6, 4), 6)
        self.step("ROLLBACK"); self.assertEqual(self.bridge.order_finish(), 1)

    def test_publish_requires_input_load_without_copybook_fallback(self):
        self.assertEqual(self.bridge.order_begin(b"B01", 3, b"DB", 2), 0)
        self.publish(6)

    def test_publish_requires_all_loaded_lines_to_be_validated(self):
        self.load()
        self.assertEqual(self.bridge.order_validate_line(b"WIDGET", 6, 3), 0)
        self.step("ROLLBACK"); self.publish(6)

    def test_queue_error_unwinds_loaded_unit_on_finish(self):
        self.begin(); self.step("DSPOUTQ OUTQ(ORDDEMO/ORDOUT)", 9801)
        self.step("ROLLBACK"); self.publish(9801)

    def test_single_persistent_order_updates_only_its_stock(self):
        self.begin(rows=[("2001", "NUT", "1", "0.01")])
        self.read_ledger()
        escaped = self.payload.replace("'", "''")
        self.step(sql(f"INSERT INTO orddemo.ordclose(batch,payload,receipt,queueid) VALUES('B01','{escaped}','','queue-1')"))
        self.step(sql("UPDATE orddemo.ordstock SET quantity=quantity-1 WHERE sku='NUT' AND quantity>=1 RETURNING sku"), fields={0: "NUT"})
        self.step("COMMIT"); self.spool(); self.save_receipt(); self.control(); self.publish()

    def test_invalid_record_capacity_is_rejected_before_sql(self):
        self.assertEqual(self.bridge.order_begin(b"B01", 3, b"DB", 2), 0)
        records = ctypes.create_string_buffer(b"?" * 72, 72)
        count = ctypes.c_int32(-17)
        self.assertEqual(self.bridge.order_load(b"B01", 3, records, 71, ctypes.byref(count)), 6)
        self.assertEqual(records.raw, b"?" * 72)
        self.assertEqual(count.value, -17)
        self.assertEqual(self.bridge.order_finish(), 1)

    def test_mismatched_batch_is_rejected_before_sql(self):
        self.assertEqual(self.bridge.order_begin(b"B01", 3, b"DB", 2), 0)
        records = ctypes.create_string_buffer(72)
        count = ctypes.c_int32(-17)
        self.assertEqual(self.bridge.order_load(b"B02", 3, records, 72, ctypes.byref(count)), 6)
        self.assertEqual(self.bridge.order_finish(), 1)

    def test_two_rows_clear_unused_copybook_record(self):
        records, count = self.load(rows=ROWS[:2])
        self.assertEqual(count, 2)
        self.assertEqual(records, b"1001WIDGET  0003000019991002TAPE    000700000010" + b" " * 24)
        self.step("ROLLBACK"); self.assertEqual(self.bridge.order_finish(), 1)

    def test_zero_price_and_minimum_quantity_keep_exact_display(self):
        records, count = self.load(rows=[("2001", "NUT", "1", "0.00")])
        self.assertEqual(count, 1)
        self.assertEqual(records, b"2001NUT     000100000000" + b" " * 48)
        self.step("ROLLBACK"); self.assertEqual(self.bridge.order_finish(), 1)

    def test_repeated_sku_shortage_rolls_back_both_order_lines(self):
        self.begin(rows=[("1001", "NUT", "2", "1.25"), ("1002", "NUT", "3", "1.25")])
        self.read_ledger()
        escaped = self.payload.replace("'", "''")
        self.step(sql(f"INSERT INTO orddemo.ordclose(batch,payload,receipt,queueid) VALUES('B01','{escaped}','','queue-1')"))
        self.step(sql("UPDATE orddemo.ordstock SET quantity=quantity-2 WHERE sku='NUT' AND quantity>=2 RETURNING sku"), fields={0: "NUT"})
        self.step(sql("UPDATE orddemo.ordstock SET quantity=quantity-3 WHERE sku='NUT' AND quantity>=3 RETURNING sku"))
        self.step("ROLLBACK"); self.publish(6)

    def test_oversized_sql_field_is_rejected_without_partial_input(self):
        self.load(rows=[("1001", "N" * 70, "1", "1.00")], expected=6)

    def test_legacy_mode_keeps_original_key_without_sql(self):
        self.begin(b"OK")
        escaped = self.payload.replace("'", "''")
        self.step(f"L400SPOOL OUTQ(ORDDEMO/ORDOUT) NAME(ORDCLOSE) KEY(order-close-B01) TEXT('{escaped}')", fields={0: "7", 8: "Ready"})
        self.control(); self.publish()


if __name__ == "__main__":
    unittest.main()
