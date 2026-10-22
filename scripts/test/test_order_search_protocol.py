#!/usr/bin/env python3
"""Pure lookup protocol/oracle tests. No C compiler, runtime, socket or database."""
import copy
import json
import unittest
from order_entry_search_support import request,parse_output,validate_row

def row(kind='C',identifier='C1',key='Same'):
 result={'type':kind,'id':identifier,'rev':'1'}
 if kind in ['C','A']:result.update(name=key,active='Y')
 if kind=='A':result['price']='999999.99'
 if kind=='O':result.update(cid=key,net='9999999999999999.99',lines='8',state='OPEN')
 return result

def output(rows,kind='C',key='Same',more=False):
 footer={'type':kind,'key':key,'count':len(rows),'more':more,'after':rows[-1]['id'] if more and rows else ''}
 return '\n'.join(['ORDSEARCH_ROW '+json.dumps(r) for r in rows]+['ORDSEARCH_PAGE '+json.dumps(footer)])

class SearchProtocol(unittest.TestCase):
 def test_native_exact_group_positioning_and_input_only(self):
  q=request('C','Same');self.assertIn('CUSTNAME',q['commands'][0]);self.assertIn('MODE(*INPUT)',q['commands'][0]);self.assertIn('OP(SETLL)',q['commands'][1]);self.assertIn('OP(READE)',q['commands'][2])
 def test_order_lookup_uses_customer_lf(self):self.assertIn('ORDCUST',request('O','C1')['commands'][0])
 def test_after_is_native_full_key_exclusive_bound(self):
  q=request('A','Same','SKU1');self.assertIn('OP(SETGT)',q['commands'][1]);self.assertIn('["Same","SKU1"]',q['commands'][1])
 def test_json_and_cl_quoting_remain_distinct(self):
  key='O\'Brien "quoted" \\ name';q=request('C',key);self.assertIn("O''Brien",q['commands'][1]);self.assertIn('\\"quoted\\"',q['commands'][1]);self.assertIn('\\\\ name',q['commands'][1])
 def test_cl_padding_does_not_become_key_content(self):self.assertEqual(request('C ','Same   ','   ','2 '),request('C','Same','','2'))
 def test_invalid_arguments_rejected_without_transport(self):
  for args in [('X','Same'),('C',''),('C',' '*64),('C','N'*65),('C','Name\n'),('C','á'),('O',"C'1"),('O','C1','bad'),('C','Same','','0'),('C','Same','','21'),('C','Same','','01')]:
   with self.subTest(args=args),self.assertRaises(ValueError):request(*args)
 def test_duplicate_names_preserve_distinct_ids(self):
  data=parse_output(output([row(),row(identifier='C2')]),request('C','Same'));self.assertEqual([r['id'] for r in data['rows']],['C1','C2'])
 def test_empty_group_is_successful_empty_page(self):self.assertEqual(parse_output(output([]),request('C','Same'))['rows'],[])
 def test_full_page_without_more_has_no_continuation(self):self.assertFalse(parse_output(output([row()]),request('C','Same','','1'))['page']['more'])
 def test_lookahead_continuation_is_last_emitted_id(self):self.assertEqual(parse_output(output([row()],more=True),request('C','Same','','1'))['page']['after'],'C1')
 def test_footer_required_for_buffered_page(self):
  with self.assertRaises(ValueError):parse_output('ORDSEARCH_ROW '+json.dumps(row()),request('C','Same'))
 def test_duplicate_footer_rejected(self):
  text=output([])
  with self.assertRaises(ValueError):parse_output(text+'\n'+text,request('C','Same'))
 def test_row_after_footer_rejected(self):
  with self.assertRaises(ValueError):parse_output(output([])+'\nORDSEARCH_ROW '+json.dumps(row()),request('C','Same'))
 def test_duplicate_ids_and_excluded_after_rejected(self):
  for rows,q in [([row(),row()],request('C','Same')),([row()],request('C','Same','C1'))]:
   with self.assertRaises(ValueError):parse_output(output(rows),q)
 def test_wrong_group_or_missing_field_rejected(self):
  for change in [dict(name='Other'),dict(active='X'),dict(rev='01'),dict(id='bad'),dict(extra='x')]:
   with self.subTest(change=change),self.assertRaises(ValueError):parse_output(output([{**row(),**change}]),request('C','Same'))
 def test_boolean_count_and_nonboolean_more_rejected(self):
  for key,value in [('count',True),('more',1),('count',-1)]:
   footer={'type':'C','key':'Same','count':0,'more':False,'after':''};footer[key]=value
   with self.assertRaises(ValueError):parse_output('ORDSEARCH_PAGE '+json.dumps(footer),request('C','Same'))
 def test_page_limit_and_short_lookahead_claim_rejected(self):
  for rows,more,q in [([row(),row(identifier='C2')],False,request('C','Same','','1')),([row()],True,request('C','Same','','2'))]:
   with self.assertRaises(ValueError):parse_output(output(rows,more=more),q)
 def test_duplicate_json_properties_rejected(self):
  text=output([]).replace('"count": 0','"count": 0,"count": 0')
  with self.assertRaises(ValueError):parse_output(text,request('C','Same'))
 def test_exact_decimal_strings_beyond_binary64(self):
  r=row('O','O1','C1');self.assertEqual(validate_row(r,'O','C1')['net'],'9999999999999999.99')
 def test_order_shape_and_line_bounds(self):
  for change in [dict(lines='9'),dict(lines='0'),dict(net='10000000000000000.00'),dict(net='1.0'),dict(state='REOPEN'),dict(cid='C2')]:
   with self.subTest(change=change),self.assertRaises(ValueError):validate_row({**row('O','O1','C1'),**change},'O','C1')
 def test_article_price_activation_and_revision(self):
  for change in [dict(price='1000000.00'),dict(price='1e2'),dict(active='NUL'),dict(rev='2147483648')]:
   with self.subTest(change=change),self.assertRaises(ValueError):validate_row({**row('A','A1'),**change},'A','Same')
 def test_inactive_and_terminal_rows_remain_visible(self):
  self.assertEqual(validate_row({**row(),'active':'N'},'C','Same')['active'],'N')
  for state in ['CANCELED','CLOSED']:self.assertEqual(validate_row({**row('O','O1','C1'),'state':state},'O','C1')['state'],state)

if __name__=='__main__':unittest.main()
