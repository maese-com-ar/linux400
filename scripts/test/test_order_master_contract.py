#!/usr/bin/env python3
"""Native small C/RPC contracts, NOT PostgreSQL transaction acceptance."""
import ctypes
from pathlib import Path
import subprocess
import tempfile
import unittest
from test_order_close_persistence_contract import MOCK
from test_order_entry_contract import sql

ROOT = Path(__file__).resolve().parents[2]


def master(article=False, rev=0, name="Customer three", active="Y", price="0.00"):
    table, key = ("articles", "sku") if article else ("customer", "cid")
    name = "'" + name.replace("'", "''") + "'"
    steps = [["begin", "STRCMTCTL", [], 0]]
    steps.append(["read",sql(f"SELECT {key},rev FROM ordapp.{table} WHERE {key}='NEW' FOR UPDATE"),[("NEW",str(rev))] if rev else [],0])
    if article and rev:
        steps.append(["stock_read",sql("SELECT sku,qty FROM ordapp.stock WHERE sku='NEW' FOR SHARE"),[("NEW","10")],0])
    if rev:
        statement = f"UPDATE ordapp.{table} SET name={name},active='{active}',"
        if article: statement += f"price={price},"
        statement += f"rev={rev+1} WHERE {key}='NEW' AND rev={rev} RETURNING {key}"
    else:
        fields = f"{key},name,active," + ("price," if article else "") + "rev"
        values = f"'NEW',{name},'{active}'," + (f"{price}," if article else "") + "1"
        statement = f"INSERT INTO ordapp.{table}({fields}) VALUES({values}) RETURNING {key}"
    steps.append(["write",sql(statement),[("NEW",)],0])
    if article and not rev:
        steps.append(["stock_create",sql("INSERT INTO ordapp.stock(sku,qty) VALUES('NEW',0) RETURNING sku"),[("NEW",)],0])
    steps.append(["commit","COMMIT",[],0])
    return steps


def receipt():
    return [["begin","STRCMTCTL",[],0],
            ["article",sql("SELECT sku,active FROM ordapp.articles WHERE sku='NEW' FOR SHARE"),[("NEW","Y")],0],
            ["read",sql("SELECT rid FROM ordapp.stkmove WHERE rid='R1' FOR UPDATE"),[],0],
            ["admit",sql("INSERT INTO ordapp.stkmove(rid,sku,qty,balance) VALUES('R1','NEW',3,0) RETURNING rid"),[("R1",)],0],
            ["stock",sql("UPDATE ordapp.stock SET qty=qty+3 WHERE sku='NEW' AND qty>=0 AND qty<=2147483644 RETURNING sku,qty"),[("NEW","13")],0],
            ["record",sql("UPDATE ordapp.stkmove SET balance=13 WHERE rid='R1' AND sku='NEW' AND qty=3 RETURNING rid"),[("R1",)],0],
            ["commit","COMMIT",[],0]]


class MasterContract(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.temporary=tempfile.TemporaryDirectory(prefix="order-master-contract-")
        folder=Path(cls.temporary.name)
        (folder/'mock.c').write_text(MOCK.replace('bool l400_runtime_configured(void) {return true;}',
              'static bool configured=true; void mock_configured(bool v){configured=v;} bool l400_runtime_configured(void){return configured;}'))
        subprocess.run(['cc','-std=c17','-Wall','-Wextra','-Werror','-fPIC','-shared','-Dmain=master_main',
                        str(ROOT/'examples/order_entry/master.c'),str(folder/'mock.c'),'-o',str(folder/'master.so')],check=True,timeout=30)
        cls.c=ctypes.CDLL(str(folder/'master.so'))
        cls.c.master_main.argtypes=[ctypes.c_int,ctypes.POINTER(ctypes.c_char_p)]
        cls.c.mock_step.argtypes=[ctypes.c_char_p,ctypes.c_uint]
        cls.c.mock_row_field.argtypes=[ctypes.c_uint,ctypes.c_uint,ctypes.c_char_p]
        cls.c.mock_message.argtypes=[ctypes.c_char_p]
        cls.c.mock_configured.argtypes=[ctypes.c_bool]
        cls.c.mock_error.restype=ctypes.c_char_p

    @classmethod
    def tearDownClass(cls): cls.temporary.cleanup()

    def setUp(self): self.c.mock_reset();self.c.mock_configured(True)

    def tearDown(self):
        self.assertEqual(self.c.mock_error(),b'')
        self.assertEqual(self.c.mock_remaining(),0)

    def run_master(self,steps,args=('C','NEW','0','Customer three','Y','0.00'),cpf=0):
        for _,command,rows,code in steps:
            self.c.mock_step(command.encode(),code)
            if code:self.c.mock_message(b'SQLSTATE(23505) synthetic failure')
            for row,fields in enumerate(rows):
                for column,value in enumerate(fields):
                    if value is not None:self.c.mock_row_field(row,column,str(value).encode())
        raw=[b'MASPUT',*(v.encode() for v in args)]
        argv=(ctypes.c_char_p*(len(raw)+1))(*raw,None)
        self.assertEqual(self.c.master_main(len(raw),argv),1 if cpf else 0)
        self.assertEqual(self.c.l400_last_cpf_code(),cpf)
        self.assertEqual(self.c.mock_remaining(),0)
        self.assertEqual(self.c.mock_error(),b'')

    def fail(self,steps,tag,args,rows=None,code=0,rollback=0):
        index=next(i for i,s in enumerate(steps) if s[0]==tag)
        steps=steps[:index+1]
        if rows is not None:steps[-1][2]=rows
        steps[-1][3]=code
        if tag not in ('begin','commit'):steps.append(['rollback','ROLLBACK',[],rollback])
        self.run_master(steps,args,code or 6)

    def test_create_customer_escapes_name_as_sql_literal(self):
        self.run_master(master(name="O'Brien; SELECT 1--"),('C','NEW','0',"O'Brien; SELECT 1--",'Y','0.00'))

    def test_edit_customer_preserves_identity_and_checks_revision(self):
        self.run_master(master(rev=1,active='N'),('C','NEW','1','Customer three','N','0.00'))

    def test_create_article_admits_zero_stock_in_same_unit(self):
        self.run_master(master(article=True,name='New article',price='2.35'),('A','NEW','0','New article','Y','2.35'))

    def test_edit_article_price_and_activation_never_reset_stock(self):
        self.run_master(master(article=True,rev=1,name='New article',active='N',price='999999.99'),('A','NEW','1','New article','N','999999.99'))

    def test_receipt_claims_unique_id_before_stock_and_records_result_before_commit(self):
        self.run_master(receipt(),('R','R1','NEW','3'))

    def test_padding_in_master_and_receipt_cl_arguments(self):
        self.run_master(master(),('C','NEW       ','0         ','Customer three'+' '*50,'Y','0.00'+' '*12))
        self.c.mock_reset();self.run_master(receipt(),('R','R1        ','NEW       ','3         '))

    def test_invalid_arguments_have_no_rpc_effects(self):
        values=[(),('X','NEW','0','Name','Y','0.00'),('C','NEW','01','Name','Y','0.00'),
                ('C','NEW','0','Name','Y','1.00'),('C','NEW','0','','Y','0.00'),
                ('A','NEW','0','N'*65,'Y','2.35'),('A','NEW','0','New\narticle','Y','2.35'),
                ('A','NEW','0','Artícle','Y','2.35'),('A','NEW','0','Name','YES','2.35'),
                ('A','NEW','0','Name','Y','2.3'),('A','NEW','0','Name','Y','1000000.00'),
                ('A','NEW','2147483647','Name','Y','2.35'),('R','R1','NEW','0'),
                ('R','R1','NEW','03'),('R','R1','NEW','2147483648'),('R',"R'1",'NEW','3')]
        for args in values:
            with self.subTest(args=args):self.c.mock_reset();self.run_master([],args,6)

    def test_create_cannot_adopt_an_existing_master(self):
        self.fail(master(),'read',('C','NEW','0','Customer three','Y','0.00'),rows=[('NEW','1')])

    def test_edit_requires_exact_revision_and_one_row(self):
        for rows in [[],[('NEW','2')],[('OTHER','1')],[('NEW','1'),('NEW','1')],[('NEW',None)]]:
            with self.subTest(rows=rows):
                self.c.mock_reset();self.fail(master(rev=1),'read',('C','NEW','1','Customer three','Y','0.00'),rows=rows)

    def test_existing_article_requires_consistent_stock(self):
        for rows in [[],[('NEW','-1')],[('NEW','2147483648')],[('OTHER','10')]]:
            with self.subTest(rows=rows):
                self.c.mock_reset();self.fail(master(article=True,rev=1,price='2.35'),'stock_read',('A','NEW','1','Customer three','Y','2.35'),rows=rows)

    def test_stock_creation_error_rolls_back_article_creation(self):
        self.fail(master(article=True,price='2.35'),'stock_create',('A','NEW','0','Customer three','Y','2.35'),code=4321)

    def test_missing_master_returning_row_is_not_confirmed(self):
        self.fail(master(),'write',('C','NEW','0','Customer three','Y','0.00'),rows=[])

    def test_missing_or_inactive_article_prevents_receipt(self):
        for rows in [[],[('NEW','N')],[('OTHER','Y')]]:
            with self.subTest(rows=rows):
                self.c.mock_reset();self.fail(receipt(),'article',('R','R1','NEW','3'),rows=rows)

    def test_retained_receipt_identifier_never_reapplies(self):
        self.fail(receipt(),'read',('R','R1','NEW','3'),rows=[('R1',)])

    def test_racing_receipt_unique_failure_has_no_stock_command(self):
        self.fail(receipt(),'admit',('R','R1','NEW','3'),code=4321)

    def test_receipt_rejects_absent_negative_or_overflowed_stock(self):
        for rows in [[],[('NEW','-1')],[('NEW','2147483648')],[('NEW','2')],[('OTHER','13')]]:
            with self.subTest(rows=rows):
                self.c.mock_reset();self.fail(receipt(),'stock',('R','R1','NEW','3'),rows=rows)

    def test_receipt_record_failure_rolls_back_prior_stock(self):
        self.fail(receipt(),'record',('R','R1','NEW','3'),code=4321)

    def test_commit_uncertainty_does_not_rollback_or_resubmit(self):
        self.fail(master(),'commit',('C','NEW','0','Customer three','Y','0.00'),code=9898)
        self.c.mock_reset();self.fail(receipt(),'commit',('R','R1','NEW','3'),code=9898)

    def test_rollback_uncertainty_preserves_original_cpf(self):
        self.fail(receipt(),'stock',('R','R1','NEW','3'),code=4321,rollback=9898)

    def test_outer_transaction_is_never_ended(self):
        self.fail(master(),'begin',('C','NEW','0','Customer three','Y','0.00'),code=1234)
        self.c.mock_reset();self.fail(receipt(),'begin',('R','R1','NEW','3'),code=1234)

    def test_configured_runtime_required_without_local_fallback(self):
        self.c.mock_configured(False)
        self.run_master([],cpf=6)


if __name__=='__main__':unittest.main()
