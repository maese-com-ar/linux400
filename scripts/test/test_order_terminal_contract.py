#!/usr/bin/env python3
"""Terminal-order C/RPC contracts only, NOT PostgreSQL durability/concurrency."""
import ctypes
from pathlib import Path
import subprocess
import tempfile
import unittest
from test_order_close_persistence_contract import MOCK
from test_order_entry_contract import sql

ROOT=Path(__file__).resolve().parents[2]


def scenario(cancel=True,replay=False):
    action,state=('CANCEL','CANCELED') if cancel else ('CLOSE','CLOSED')
    rev=2 if replay else 1
    steps=[['begin','STRCMTCTL',[],0]]
    def add(tag,statement,rows=()):steps.append([tag,sql(statement),list(rows),0])
    add('header',"SELECT cid,rev,net,lines,state FROM ordapp.ordhdr WHERE oid='O1' FOR UPDATE",[('C1',str(rev),'3.20','2',state if replay else 'OPEN')])
    add('detail','SELECT sku,qty,price,amount FROM ordapp.ordline WHERE oid=\'O1\' ORDER BY sku COLLATE "C" LIMIT 9 FOR UPDATE', [('NUT','2','1.25','2.50'),('TAPE','7','0.10','0.70')])
    add('receipt',"SELECT action,base,rev,cid,net,lines FROM ordapp.ordend WHERE oid='O1' FOR UPDATE",[(action,'1','2','C1','3.20','2')] if replay else [])
    add('history',"SELECT COALESCE(max(rev),0)::text FROM ordapp.ordmove WHERE oid='O1'",[('2' if replay and cancel else '1',)])
    if replay:
        add('retained','SELECT sku,oldq,newq,delta,balance FROM ordapp.ordmove WHERE oid=\'O1\' AND rev=2 ORDER BY sku COLLATE "C" LIMIT 9', [('NUT','2','0','2','100'),('TAPE','7','0','7','100')] if cancel else [])
    else:
        add('admit',f"INSERT INTO ordapp.ordend(oid,action,base,rev,cid,net,lines) VALUES('O1','{action}',1,2,'C1',3.20,2) RETURNING oid",[('O1',)])
    for sku,qty in [('NUT',2),('TAPE',7)]:
        if cancel and not replay:
            add('stock:'+sku,f"UPDATE ordapp.stock SET qty=qty+{qty} WHERE sku='{sku}' AND qty>=0 AND qty<={2147483647-qty} RETURNING sku,qty",[(sku,'100')])
            add('move:'+sku,f"INSERT INTO ordapp.ordmove(oid,rev,sku,oldq,newq,delta,balance) VALUES('O1',2,'{sku}',{qty},0,{qty},100) RETURNING sku",[(sku,)])
        else:
            add('stock:'+sku,f"SELECT sku,qty FROM ordapp.stock WHERE sku='{sku}' FOR SHARE",[(sku,str(100-qty))])
    if not replay:add('final',f"UPDATE ordapp.ordhdr SET state='{state}',rev=2 WHERE oid='O1' AND rev=1 AND state='OPEN' RETURNING oid",[('O1',)])
    steps.append(['commit','COMMIT',[],0])
    return steps


class TerminalContract(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.temporary=tempfile.TemporaryDirectory(prefix='order-terminal-contract-')
        folder=Path(cls.temporary.name)
        mock=MOCK.replace('steps[32]','steps[64]').replace('count>=32','count>=64').replace('[4][9]','[10][9]').replace('row>=4','row>=10')
        mock=mock.replace('bool l400_runtime_configured(void) {return true;}', 'static bool configured=true; void mock_configured(bool v){configured=v;} bool l400_runtime_configured(void){return configured;}')
        mock += r'''
uint32_t l400_result_actor(unsigned char *out,uint32_t cap,uint32_t *n){
 *n=8;if(cap<8)return 3;memcpy(out,"42:ALICE",8);return 0;
}'''
        (folder/'mock.c').write_text(mock)
        subprocess.run(['cc','-std=c17','-Wall','-Wextra','-Werror','-fPIC','-shared','-Dmain=terminal_main',str(ROOT/'examples/order_entry/finish.c'),str(folder/'mock.c'),'-o',str(folder/'terminal.so')],check=True,timeout=30)
        cls.c=ctypes.CDLL(str(folder/'terminal.so'))
        cls.c.terminal_main.argtypes=[ctypes.c_int,ctypes.POINTER(ctypes.c_char_p)]
        cls.c.mock_step.argtypes=[ctypes.c_char_p,ctypes.c_uint]
        cls.c.mock_row_field.argtypes=[ctypes.c_uint,ctypes.c_uint,ctypes.c_char_p]
        cls.c.mock_message.argtypes=[ctypes.c_char_p]
        cls.c.mock_configured.argtypes=[ctypes.c_bool]
        cls.c.mock_error.restype=ctypes.c_char_p

    @classmethod
    def tearDownClass(cls):cls.temporary.cleanup()

    def setUp(self):self.c.mock_reset();self.c.mock_configured(True)

    def tearDown(self):
        self.assertEqual(self.c.mock_error(),b'');self.assertEqual(self.c.mock_remaining(),0)

    def run_terminal(self,steps,args=('CANCEL','O1','1'),cpf=0):
        for _,command,rows,code in steps:
            self.c.mock_step(command.encode(),code)
            if code:self.c.mock_message(b'SQLSTATE(23505) synthetic failure')
            for row,values in enumerate(rows):
                for column,value in enumerate(values):
                    if value is not None:self.c.mock_row_field(row,column,str(value).encode())
        raw=[b'ENDPUT',*(a.encode() for a in args)]
        argv=(ctypes.c_char_p*(len(raw)+1))(*raw,None)
        self.assertEqual(self.c.terminal_main(len(raw),argv),1 if cpf else 0)
        self.assertEqual(self.c.l400_last_cpf_code(),cpf)
        self.assertEqual(self.c.mock_error(),b'');self.assertEqual(self.c.mock_remaining(),0)

    def fail(self,tag,rows=None,code=0,steps=None,args=('CANCEL','O1','1'),rollback=0):
        steps=scenario() if steps is None else steps
        index=next(i for i,s in enumerate(steps) if s[0]==tag)
        steps=steps[:index+1]
        if rows is not None:steps[-1][2]=rows
        steps[-1][3]=code
        if tag not in ('begin','commit'):steps.append(['rollback','ROLLBACK',[],rollback])
        self.run_terminal(steps,args,code or 6)

    def test_cancel_returns_each_snapshot_quantity_and_records_it_once(self):self.run_terminal(scenario())

    def test_close_keeps_consumed_stock_and_adds_no_inventory_movements(self):
        self.run_terminal(scenario(cancel=False),('CLOSE','O1','1'))

    def test_repeated_cancel_matches_original_receipt_without_writes(self):self.run_terminal(scenario(replay=True))

    def test_repeated_close_matches_original_receipt_without_writes(self):
        self.run_terminal(scenario(cancel=False,replay=True),('CLOSE','O1','1'))

    def report(self, replay=False, receipt='', altered=False):
        text = ('ORDER O1 REV 2 CUSTOMER C1\n'
                'ITEM NUT QTY 2 PRICE 1.25 NET 2.50\n'
                'ITEM TAPE QTY 7 PRICE 0.10 NET 0.70\n'
                'LINES 2 NET 3.20\n')
        steps = [['queue', 'DSPOUTQ OUTQ(ORDAPP/ORDOUT)', [('ORDAPP/ORDOUT', 'a4b0')], 0]]
        steps.extend(scenario(False, replay)[:-1])
        if replay:
            steps.append(['ledger', sql("SELECT oid,payload,receipt FROM ordapp.ordprint WHERE oid='O1' AND rev=2 AND origin='42:ALICE' AND queueid='a4b0' FOR UPDATE"),
                          [('O1', text + ('!' if altered else ''), receipt)], 0])
        else:
            steps.append(['ledger', sql("INSERT INTO ordapp.ordprint(oid,rev,origin,queueid,payload,receipt) VALUES('O1',2,'42:ALICE','a4b0','" + text + "','') RETURNING oid"), [('O1',)], 0])
        steps.append(['commit','COMMIT',[],0])
        if receipt:
            steps.append(['inspect', f'DSPSPLF SPLF({receipt}) OUTQID(a4b0) KEY(ordapp-O1-2)', [(receipt, text, '', 'Delivered')], 0])
        else:
            steps.append(['admit-report', f"L400SPOOL OUTQ(ORDAPP/ORDOUT) OUTQID(a4b0) KEY(ordapp-O1-2) NAME(ORDCLOSE) TEXT('{text}')",
                          [('81', None, None, None, None, None, None, 'a4b0', 'Held')], 0])
        steps.append(['save', sql("UPDATE ordapp.ordprint SET receipt='81' WHERE oid='O1' AND rev=2 AND origin='42:ALICE' AND queueid='a4b0' AND payload='" + text + "' AND receipt='' RETURNING oid"), [] if receipt else [('O1',)], 0])
        if receipt:
            steps.append(['verify', sql("SELECT oid FROM ordapp.ordprint WHERE oid='O1' AND rev=2 AND origin='42:ALICE' AND queueid='a4b0' AND payload='" + text + "' AND receipt='81'"), [('O1',)], 0])
        return steps

    def test_report_uses_original_lines_and_same_key_after_a_missing_receipt(self):
        for replay, receipt in [(False, ''), (True, ''), (True, '81')]:
            with self.subTest(replay=replay, receipt=receipt):
                self.c.mock_reset()
                self.run_terminal(self.report(replay, receipt), ('REPORT','O1','1'))

    def test_report_never_publishes_before_known_commit_or_retries_an_uncertain_effect(self):
        args = ('REPORT','O1','1')
        for tag in ['ledger', 'commit', 'admit-report', 'save', 'inspect']:
            with self.subTest(tag=tag):
                self.c.mock_reset()
                steps = self.report(True, '81') if tag == 'inspect' else self.report()
                steps = steps[:1 + next(i for i,s in enumerate(steps) if s[0] == tag)]
                steps[-1][3] = 9876
                if tag == 'ledger':
                    steps.append(['rollback', 'ROLLBACK', [], 0])
                self.run_terminal(steps, args, 9876)
        self.c.mock_reset()
        self.fail('ledger', steps=self.report(True, '81', altered=True), args=args)

    def test_cl_padding_is_accepted(self):self.run_terminal(scenario(),('CANCEL','O1        ','1         '))

    def test_invalid_arguments_fail_before_any_rpc(self):
        for args in [(),('cancel','O1','1'),('CLOSE','O1','0'),('CANCEL','O1','01'),('CANCEL','O1','2147483647'),('CLOSE',"O'1",'1'),('CANCEL','O1','1','extra')]:
            with self.subTest(args=args):self.c.mock_reset();self.run_terminal([],args,6)

    def test_missing_header_and_stale_open_revision_are_rejected(self):
        for rows in [[],[('C1','2','3.20','2','OPEN')],[('C1','0','3.20','2','OPEN')]]:
            with self.subTest(rows=rows):self.c.mock_reset();self.fail('header',rows)

    def test_opposite_action_or_wrong_terminal_base_cannot_reopen(self):
        for rows in [[('C1','2','3.20','2','CLOSED')],[('C1','3','3.20','2','CANCELED')],[('C1','2','3.20','2','UNKNOWN')]]:
            with self.subTest(rows=rows):self.c.mock_reset();self.fail('header',rows)

    def test_invalid_historical_quantity_or_amount_prevents_terminal_writes(self):
        for row in [('NUT','0','1.25','0.00'),('NUT','2','1.25','2.51'),('NUT','2','-1.25','-2.50')]:
            with self.subTest(row=row):self.c.mock_reset();self.fail('detail',[row])

    def test_header_detail_count_net_and_sort_must_match(self):
        for rows in [[],[('NUT','2','1.25','2.50')],[('TAPE','7','0.10','0.70'),('NUT','2','1.25','2.50')],[('NUT','2','1.25','2.50')]*9]:
            with self.subTest(rows=rows):self.c.mock_reset();self.fail('detail',rows)

    def test_open_header_cannot_adopt_a_retained_receipt(self):self.fail('receipt',[('CANCEL','1','2','C1','3.20','2')])

    def test_replay_requires_receipt_action_base_revision_customer_net_and_count(self):
        original=['CANCEL','1','2','C1','3.20','2']
        for column,value in enumerate(['CLOSE','2','3','C2','3.21','1']):
            row=original.copy();row[column]=value
            self.c.mock_reset();self.fail('receipt',[row],steps=scenario(replay=True))
        self.c.mock_reset();self.fail('receipt',[],steps=scenario(replay=True))

    def test_future_or_absent_history_is_rejected(self):
        for value in ['0','2','2147483648']:
            self.c.mock_reset();self.fail('history',[(value,)])
        self.c.mock_reset();self.fail('history',[('1',)],steps=scenario(replay=True))

    def test_replay_cancel_requires_exact_retained_quantity_movements(self):
        for rows in [[],[('NUT','2','0','2','100')],[('NUT','2','1','2','100'),('TAPE','7','0','7','100')],[('NUT','2','0','1','100'),('TAPE','7','0','7','100')],[('NUT','2','0','2','1'),('TAPE','7','0','7','100')],[('NUT','2','0','2','100'),('TAPE','7','0','7','100'),('EXTRA','1','0','1','100')]]:
            with self.subTest(rows=rows):self.c.mock_reset();self.fail('retained',rows,steps=scenario(replay=True))

    def test_close_receipt_with_inventory_movement_is_not_replayed(self):
        self.fail('retained',[('NUT','2','0','2','100')],steps=scenario(cancel=False,replay=True),args=('CLOSE','O1','1'))

    def test_replay_does_not_require_historical_balance_still_current(self):
        steps=scenario(replay=True)
        for step in steps:
            if step[0].startswith('stock:'):step[2]=[(step[0].split(':')[1],'0')]
        self.run_terminal(steps)

    def test_cancellation_stock_missing_or_overflow_rolls_back_admitted_receipt(self):
        for rows in [[],[('NUT','2147483648')],[('NUT','1')],[('OTHER','100')]]:
            self.c.mock_reset();self.fail('stock:NUT',rows)

    def test_error_after_first_return_or_movement_rolls_back_whole_unit(self):
        for tag in ['admit','stock:TAPE','move:NUT','move:TAPE','final']:
            self.c.mock_reset();self.fail(tag,code=4321)

    def test_missing_returning_row_is_not_success(self):
        for tag in ['admit','move:NUT','final']:
            self.c.mock_reset();self.fail(tag,rows=[])

    def test_close_still_checks_snapshot_stock_without_modifying_it(self):
        self.fail('stock:NUT',rows=[],steps=scenario(cancel=False),args=('CLOSE','O1','1'))

    def test_uncertain_commit_never_rolls_back_or_automatically_retries(self):self.fail('commit',code=9898)

    def test_explicit_retry_after_unknown_commit_can_match_confirmed_terminal(self):
        self.fail('commit',code=9898)
        self.c.mock_reset();self.run_terminal(scenario(replay=True))

    def test_rollback_uncertainty_preserves_original_cpf(self):self.fail('stock:TAPE',code=4321,rollback=9898)

    def test_outer_commitment_unit_is_not_ended(self):self.fail('begin',code=1234)

    def test_no_configured_runtime_has_no_local_fallback(self):
        self.c.mock_configured(False);self.run_terminal([],cpf=6)


if __name__=='__main__':unittest.main()
