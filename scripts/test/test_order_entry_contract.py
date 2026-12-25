#!/usr/bin/env python3
"""Light native C order-entry contracts. Scripted RPC, NOT PostgreSQL acceptance."""
import ctypes
from decimal import Decimal
import os
from pathlib import Path
import subprocess
import tempfile
import unittest
from test_order_close_persistence_contract import MOCK

ROOT = Path(__file__).resolve().parents[2]
LIMIT = 2147483647
PRICES = {'NUT': '1.25', 'TAPE': '0.10', 'WIDGET': '19.99'}


def sql(s):
    return "RUNSQL SQL('" + s.replace("'", "''") + "')"


def money(qty, price):
    return format(Decimal(qty) * Decimal(price), '.2f')


def scenario(new=(('NUT', 2),), old=(), rev=0, cid='C1', prices=None, balances=None):
    """Declarative before/after quantities and Decimal oracle, no storage backend."""
    prices = dict(PRICES if prices is None else prices)
    balances = {} if balances is None else balances
    new = sorted(new)
    old = sorted(old)  # triples SKU, quantity, historical price
    steps = []
    def add(tag, statement, rows=()):
        steps.append([tag, sql(statement), list(rows), 0])
    steps.append(['begin', 'STRCMTCTL', [], 0])
    old_net = format(sum((Decimal(q)*Decimal(price) for _, q, price in old), Decimal(0)), '.2f')
    header = [('C1', str(rev), old_net, str(len(old)), 'OPEN')] if rev else []
    add('header', "SELECT cid,rev,net,lines,state FROM ordapp.ordhdr WHERE oid='O1' FOR UPDATE", header)
    add('old', 'SELECT sku,qty,price,amount FROM ordapp.ordline WHERE oid=\'O1\' ORDER BY sku COLLATE "C" LIMIT 9 FOR UPDATE',
        [(sku, str(q), price, money(q, price)) for sku, q, price in old])
    add('history', "SELECT COALESCE(max(rev),0)::text FROM ordapp.ordmove WHERE oid='O1'", [(str(rev),)])
    add('customer', f"SELECT cid,active FROM ordapp.customer WHERE cid='{cid}' FOR SHARE", [(cid, 'Y')])
    for sku, _ in new:
        add('article:'+sku, f"SELECT sku,price,active FROM ordapp.articles WHERE sku='{sku}' FOR SHARE", [(sku, prices[sku], 'Y')])
    if not rev:
        add('new_header', f"INSERT INTO ordapp.ordhdr(oid,cid,rev,net,lines,state) VALUES('O1','{cid}',1,0.00,0,'OPEN') RETURNING oid", [('O1',)])
    old_q = {sku: q for sku, q, _ in old}
    new_q = dict(new)
    for sku in sorted(set(old_q) | set(new_q)):
        before, after = old_q.get(sku, 0), new_q.get(sku, 0)
        delta = before-after
        lower, upper = max(0, -delta), LIMIT-max(0, delta)
        balance = balances.get(sku, 100-after)
        add('stock:'+sku, f"UPDATE ordapp.stock SET qty=qty+({delta}) WHERE sku='{sku}' AND qty>={lower} AND qty<={upper} RETURNING sku,qty", [(sku, str(balance))])
        if delta:
            add('move:'+sku, f"INSERT INTO ordapp.ordmove(oid,rev,sku,oldq,newq,delta,balance) VALUES('O1',{rev+1},'{sku}',{before},{after},{delta},{balance}) RETURNING sku", [(sku,)])
    add('delete', "DELETE FROM ordapp.ordline WHERE oid='O1' RETURNING sku", [(sku,) for sku, _, _ in reversed(old)])
    total = Decimal(0)
    for sku, qty in new:
        amount = money(qty, prices[sku]); total += Decimal(amount)
        add('line:'+sku, f"INSERT INTO ordapp.ordline(oid,sku,qty,price,amount) VALUES('O1','{sku}',{qty},{prices[sku]},{amount}) RETURNING sku", [(sku,)])
    add('header_update', f"UPDATE ordapp.ordhdr SET cid='{cid}',rev={rev+1},net={total:.2f},lines={len(new)} WHERE oid='O1' AND rev={rev or 1} RETURNING oid", [('O1',)])
    steps.append(['commit', 'COMMIT', [], 0])
    return steps


class OrderEntryContract(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.temporary = tempfile.TemporaryDirectory(prefix='order-entry-contract-')
        folder = Path(cls.temporary.name)
        mock = MOCK.replace('steps[32]', 'steps[128]').replace('count>=32', 'count>=128').replace('[4][9]', '[10][9]').replace('row>=4', 'row>=10')
        mock = mock.replace('bool l400_runtime_configured(void) {return true;}',
                            'static bool configured=true; void mock_configured(bool v){configured=v;} bool l400_runtime_configured(void){return configured;}')
        (folder/'mock.c').write_text(mock)
        subprocess.run(['cc', '-std=c17', '-Wall', '-Wextra', '-Werror', '-fPIC', '-shared', '-Dmain=order_entry_main',
                        str(ROOT/'examples/order_entry/put.c'), str(folder/'mock.c'), '-o', str(folder/'entry.so')], check=True, timeout=30)
        cls.c = ctypes.CDLL(str(folder/'entry.so'))
        cls.c.order_entry_main.argtypes = [ctypes.c_int, ctypes.POINTER(ctypes.c_char_p)]
        cls.c.mock_step.argtypes = [ctypes.c_char_p, ctypes.c_uint]
        cls.c.mock_row_field.argtypes = [ctypes.c_uint, ctypes.c_uint, ctypes.c_char_p]
        cls.c.mock_message.argtypes = [ctypes.c_char_p]
        cls.c.mock_configured.argtypes = [ctypes.c_bool]
        cls.c.mock_error.restype = ctypes.c_char_p

    @classmethod
    def tearDownClass(cls):
        cls.temporary.cleanup()

    def setUp(self):
        self.c.mock_reset(); self.c.mock_configured(True)

    def tearDown(self):
        self.assertEqual(self.c.mock_error(), b'')
        self.assertEqual(self.c.mock_remaining(), 0)

    def queue(self, steps):
        for _, command, rows, code in steps:
            self.c.mock_step(command.encode(), code)
            if code:
                self.c.mock_message(b'SQLSTATE(23505) synthetic failure')
            for r, row in enumerate(rows):
                for column, value in enumerate(row):
                    if value is not None:
                        self.c.mock_row_field(r, column, str(value).encode())

    def run_entry(self, args=('O1', 'C1', '0', 'NUT:2'), cpf=0):
        raw = [b'ORDPUT', *(a.encode() for a in args)]
        argv = (ctypes.c_char_p*(len(raw)+1))(*raw, None)
        result = self.c.order_entry_main(len(raw), argv)
        self.assertEqual(result, 1 if cpf else 0)
        self.assertEqual(self.c.l400_last_cpf_code(), cpf)

    def fail_at(self, tag, rows=None, code=0, steps=None, args=('O1','C1','0','NUT:2'), rollback=0):
        steps = scenario() if steps is None else steps
        index = next(i for i,s in enumerate(steps) if s[0] == tag)
        steps = steps[:index+1]
        if rows is not None: steps[-1][2] = rows
        steps[-1][3] = code
        if tag not in ('begin', 'commit'):
            steps.append(['rollback','ROLLBACK',[],rollback])
        self.queue(steps)
        self.run_entry(args, code or 6)

    def test_create_commits_header_detail_stock_and_movement_in_one_owned_unit(self):
        self.queue(scenario()); self.run_entry()

    def test_display_quote_is_checked_while_article_is_locked(self):
        self.queue(scenario())
        self.run_entry(('O1', 'C1', '0', 'NUT:2@1.25'))

    def test_changed_display_price_rolls_back_before_header_insert(self):
        self.fail_at('article:NUT', args=('O1', 'C1', '0', 'NUT:2@1.24'))

    def test_second_display_price_change_cannot_publish_any_part_of_the_order(self):
        self.fail_at('article:TAPE', steps=scenario(new=(('NUT', 2), ('TAPE', 1))),
                     args=('O1', 'C1', '0', 'TAPE:1@0.11,NUT:2@1.25'))

    def test_edit_uses_revision_and_current_article_price(self):
        self.queue(scenario(new=[('NUT',3)], old=[('NUT',2,'1.25')], rev=1, cid='C2', prices={'NUT':'1.50'}, balances={'NUT':97}))
        self.run_entry(('O1','C2','1','NUT:3'))

    def test_removed_lines_restore_stock_and_added_lines_decrease_it_in_common_order(self):
        self.queue(scenario(new=[('WIDGET',1)], old=[('NUT',2,'1.25'),('TAPE',7,'0.10')], rev=1))
        self.run_entry(('O1','C1','1','WIDGET:1'))

    def test_repricing_same_quantity_does_not_admit_an_inventory_movement(self):
        self.queue(scenario(old=[('NUT',2,'1.25')], rev=1, prices={'NUT':'1.50'}))
        self.run_entry(('O1','C1','1','NUT:2'))

    def test_padding_from_cl_character_arguments_is_accepted(self):
        self.queue(scenario()); self.run_entry(('O1        ','C1        ','0         ','NUT:2'+' '*1995))

    def test_conflicting_revision_has_no_writes_and_never_retries(self):
        self.fail_at('header', [('C1','2','2.50','1','OPEN')], args=('O1','C1','1','NUT:2'))

    def test_create_cannot_adopt_an_existing_order(self):
        self.fail_at('header', [('C1','1','2.50','1','OPEN')])

    def test_missing_expected_order_is_rejected(self):
        self.fail_at('header', [], args=('O1','C1','1','NUT:2'))

    def test_orphan_detail_prevents_reusing_an_order_id(self):
        self.fail_at('old', [('NUT','2','1.25','2.50')])

    def test_retained_movements_prevent_reusing_an_order_id(self):
        self.fail_at('history', [('1',)])

    def test_future_movement_revision_is_rejected_before_any_write(self):
        self.fail_at('history', [('2',)], steps=scenario(old=[('NUT',2,'1.25')],rev=1), args=('O1','C1','1','NUT:2'))

    def test_inactive_customer_is_rejected_before_header_admission(self):
        self.fail_at('customer', [('C1','N')])

    def test_inactive_or_invalid_priced_article_is_rejected_before_writes(self):
        for price, active in [('1.25','N'),('1.2','Y'),('1.250','Y'),('-0.01','Y'),('1000000.00','Y')]:
            with self.subTest(price=price,active=active):
                self.c.mock_reset();self.fail_at('article:NUT',[('NUT',price,active)])
                self.assertEqual(self.c.mock_remaining(),0);self.assertEqual(self.c.mock_error(),b'')

    def test_stock_shortage_after_an_earlier_sku_requires_owned_rollback(self):
        self.fail_at('stock:TAPE', [], steps=scenario(new=[('NUT',2),('TAPE',7)]), args=('O1','C1','0','TAPE:7,NUT:2'))

    def test_stock_balance_overflow_or_missing_identity_cannot_be_accepted(self):
        for row in [('NUT','2147483648'),('NUT','-1'),('OTHER','98')]:
            with self.subTest(row=row):
                self.c.mock_reset();self.fail_at('stock:NUT',[row]);self.assertEqual(self.c.mock_remaining(),0);self.assertEqual(self.c.mock_error(),b'')

    def test_failure_after_movement_or_detail_never_commits(self):
        for tag in ['move:NUT','delete','line:NUT','header_update']:
            with self.subTest(tag=tag):
                self.c.mock_reset();self.fail_at(tag,code=4321);self.assertEqual(self.c.mock_remaining(),0);self.assertEqual(self.c.mock_error(),b'')

    def test_unconfirmed_rollback_preserves_original_sql_cpf(self):
        self.fail_at('stock:NUT',code=4321,rollback=9898)

    def test_unconfirmed_commit_never_rolls_back_or_resubmits(self):
        self.fail_at('commit',code=9898)

    def test_caller_transaction_is_never_ended(self):
        self.fail_at('begin',code=1234)

    def test_existing_detail_amount_must_match_header_and_integer_money(self):
        self.fail_at('old',[('NUT','2','1.25','2.51')],steps=scenario(old=[('NUT',2,'1.25')],rev=1),args=('O1','C1','1','NUT:2'))

    def test_delete_cardinality_is_checked_before_new_detail_publication(self):
        self.fail_at('delete',[],steps=scenario(old=[('NUT',2,'1.25')],rev=1),args=('O1','C1','1','NUT:2'))

    def test_more_than_eight_existing_lines_are_not_silently_truncated(self):
        rows=[(f'S{i}', '1','0.01','0.01') for i in range(9)]
        steps=scenario(old=[('NUT',2,'1.25')],rev=1)
        steps[1][2]=[('C1','1','0.09','8','OPEN')]
        self.fail_at('old',rows,steps=steps,args=('O1','C1','1','NUT:2'))

    def test_large_exact_amount_beyond_binary64_integer_precision(self):
        price='999999.99';expected='2147483625525163.53'
        self.assertEqual(money(LIMIT,price),expected)
        self.queue(scenario(new=[('NUT',LIMIT)],prices={'NUT':price},balances={'NUT':0}))
        self.run_entry(('O1','C1','0',f'NUT:{LIMIT}'))

    def test_aggregate_decimal_overflow_is_rejected_before_first_write(self):
        entries=[(f'S{i}',LIMIT) for i in range(5)]
        prices={sku:'999999.99' for sku,_ in entries}
        steps=scenario(new=entries,prices=prices)
        index=next(i for i,s in enumerate(steps) if s[0]=='article:S4')
        self.queue(steps[:index+1]+[['rollback','ROLLBACK',[],0]])
        self.run_entry(('O1','C1','0',','.join(f'{s}:{q}' for s,q in entries)),6)

    def test_unconfigured_runtime_has_no_local_storage_fallback(self):
        self.c.mock_configured(False);self.run_entry(cpf=6)

    def test_bad_arguments_and_duplicates_have_no_rpc_or_partial_input(self):
        cases=[('O1','C1','0','NUT:0'),('O1','C1','0','NUT:01'),('O1','C1','0','NUT:-1'),
               ('O1','C1','0','NUT:2147483648'),('O1','C1','0','NUT:1,NUT:2'),
               ('O1','C1','0','NUT:1,'),('O1','C1','0','NUT:1,,TAPE:2'),
               ('O1','C1','0',','.join(f'S{i}:1' for i in range(9))),('O1','C1','2147483647','NUT:1'),
               ("O1'",'C1','0','NUT:1'),('o1','C1','0','NUT:1'),('O1','C1','0','NUT:1:2')]
        cases += [('O1','C1','0','NUT:1@' + value) for value in
                  ['', '1.2', '-1.00', '01.00', '1000000.00', '1.00@0.00', '1.00:1', "1.00'"]]
        for args in cases:
            with self.subTest(args=args):
                self.c.mock_reset();self.run_entry(args,6);self.assertEqual(self.c.mock_remaining(),0);self.assertEqual(self.c.mock_error(),b'')


if __name__=='__main__':
    unittest.main()
