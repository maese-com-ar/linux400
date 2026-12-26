#!/usr/bin/env python3
"""Prepared C/RPC contracts. Running this module COMPILES a small DSO.
Not executed in D11N's no-compilation window; no PostgreSQL acceptance.
"""
import ctypes
import os
from pathlib import Path
import subprocess
import tempfile
import unittest
from order_entry_search_support import request,parse_output

ROOT=Path(__file__).resolve().parents[2]
MOCK=r"""
#include <stdint.h>
#include <stdbool.h>
#include <stdio.h>
#include <string.h>
static struct {char cmd[512];unsigned code;char fields[2][2][8][129];bool present[2][2][8];} steps[64];
static unsigned count,next,current,cpf;static bool configured=true;static char error[256];
void mock_reset(void){memset(steps,0,sizeof steps);count=next=current=cpf=0;error[0]=0;configured=true;}
void mock_configured(bool value){configured=value;}
bool l400_runtime_configured(void){return configured;}
void mock_step(const char *s,unsigned code){if(count>=64||strlen(s)>=512){strcpy(error,"mock bound");return;}strcpy(steps[count].cmd,s);steps[count++].code=code;}
void mock_field(unsigned t,unsigned r,unsigned c,const char *s){if(!count||t>=2||r>=2||c>=8||strlen(s)>=129){strcpy(error,"field bound");return;}strcpy(steps[count-1].fields[t][r][c],s);steps[count-1].present[t][r][c]=true;}
uint32_t l400_command_buffer(const unsigned char *s,uint32_t n){if(next>=count||strlen(steps[next].cmd)!=n||memcmp(s,steps[next].cmd,n)){snprintf(error,sizeof error,"unexpected RPC%u %.180s",next,s);return cpf=9898;}current=next++;return cpf=steps[current].code;}
uint32_t l400_result_cstring(uint32_t t,uint32_t r,uint32_t c,unsigned char *out,uint32_t cap,uint32_t *n){if(t>=2||r>=2||c>=8||!steps[current].present[t][r][c]){*n=0;return 2;}const char *s=steps[current].fields[t][r][c];*n=strlen(s);if(*n>=cap)return 3;memcpy(out,s,*n+1);return 0;}
uint32_t l400_result_message(unsigned char *out,uint32_t cap,uint32_t *n){const char *s="synthetic RPC error";*n=strlen(s);if(*n>=cap)return 3;memcpy(out,s,*n);return 0;}
unsigned l400_last_cpf_code(void){return cpf;}
void l400_clear_status(void){cpf=0;}
void l400_set_status_cpf(const char *s){unsigned v=0;sscanf(s,"CPF%u",&v);cpf=v;}
unsigned l400_finish_program(void){return cpf?1:0;}
unsigned mock_remaining(void){return count-next;}
const char *mock_error(void){return error;}
"""

def record(kind='C',identifier='C1',key='Same',rrn='1'):
 if kind=='C':return [rrn,identifier,key,'Y','1']
 if kind=='A':return [rrn,identifier,key,'999999.99','N','1']
 return [rrn,identifier,key,'1','9999999999999999.99','8','CLOSED']

def steps(kind='C',key='Same',after='',limit='10',rows=None):
 q=request(kind,key,after,limit);rows=[record(kind,key=key)] if rows is None else rows
 result=[(q['commands'][0],'00',None,0),(q['commands'][1],'00',None,0)]
 for r in rows[:q['limit']+1]:result.append((q['commands'][2],'00',r,0))
 if len(rows)<=q['limit']:result.append((q['commands'][2],'10',None,0))
 result.append((q['commands'][3],'00',None,0));return result

class NativeSearchContract(unittest.TestCase):
 @classmethod
 def setUpClass(cls):
  cls.tmp=tempfile.TemporaryDirectory(prefix='order-search-contract-');d=Path(cls.tmp.name);(d/'mock.c').write_text(MOCK)
  subprocess.run(['cc','-std=c17','-Wall','-Wextra','-Werror','-fPIC','-shared','-Dmain=search_main',str(ROOT/'examples/order_entry/search.c'),str(d/'mock.c'),'-o',str(d/'search.so')],check=True,timeout=30)
  cls.c=ctypes.CDLL(str(d/'search.so'));cls.c.search_main.argtypes=[ctypes.c_int,ctypes.POINTER(ctypes.c_char_p)]
  cls.c.mock_step.argtypes=[ctypes.c_char_p,ctypes.c_uint];cls.c.mock_field.argtypes=[ctypes.c_uint,ctypes.c_uint,ctypes.c_uint,ctypes.c_char_p];cls.c.mock_configured.argtypes=[ctypes.c_bool];cls.c.mock_error.restype=ctypes.c_char_p
 @classmethod
 def tearDownClass(cls):cls.tmp.cleanup()
 def setUp(self):self.c.mock_reset()
 def tearDown(self):self.assertEqual(self.c.mock_error(),b'');self.assertEqual(self.c.mock_remaining(),0)
 def run_search(self,script,args=('C','Same','','10'),cpf=0):
  for command,status,data,code in script:
   self.c.mock_step(command.encode(),code)
   if status is not None:self.c.mock_field(0,0,0,status.encode())
   if data is not None:
    for i,value in enumerate(data):
     if value is not None:self.c.mock_field(1,0,i,value.encode())
  raw=[b'SEARCH',*(v.encode() for v in args)];argv=(ctypes.c_char_p*(len(raw)+1))(*raw,None)
  ctypes.CDLL(None).fflush(None);saved=os.dup(1)
  try:
   with tempfile.TemporaryFile() as output:
    os.dup2(output.fileno(),1)
    result=self.c.search_main(len(raw),argv);ctypes.CDLL(None).fflush(None);output.seek(0);text=output.read().decode()
  finally:os.dup2(saved,1);os.close(saved)
  self.assertEqual(result,1 if cpf else 0);self.assertEqual(self.c.l400_last_cpf_code(),cpf)
  self.assertEqual(self.c.mock_error(),b'');self.assertEqual(self.c.mock_remaining(),0)
  if cpf:self.assertNotIn('ORDSEARCH_',text)
  else:parse_output(text,request(*args))
  return text
 def test_exact_group_uses_input_lf_and_native_read_equal(self):self.run_search(steps())
 def test_all_three_native_row_shapes_and_decimal_strings(self):
  for kind,key in [('A','Same'),('O','C1')]:self.c.mock_reset();self.run_search(steps(kind,key),args=(kind,key,'','10'))
 def test_duplicate_names_and_lookahead_page_token(self):
  text=self.run_search(steps(limit='1',rows=[record(),record(identifier='C2',rrn='2')]),args=('C','Same','','1'));self.assertIn('"after":"C1"',text);self.assertNotIn('"id":"C2"',text)
 def test_full_exclusive_after_key(self):self.run_search(steps(after='C0'),args=('C','Same','C0','10'))
 def test_apostrophe_backslash_quote_and_cl_padding(self):
  key='O\'Brien "quoted" \\';self.run_search(steps(key=key),args=('C ',key+' ','  ','10'))
 def test_empty_group_and_exact_full_page(self):
  self.run_search(steps(rows=[]));self.c.mock_reset();self.run_search(steps(limit='1'),args=('C','Same','','1'))
 def test_max_page_reads_only_one_extra_record(self):
  rows=[record(identifier='C'+str(i),rrn=str(i+1)) for i in range(21)];self.run_search(steps(limit='20',rows=rows),args=('C','Same','','20'))
 def test_invalid_inputs_have_no_rpc(self):
  for args in [('C','Same','','0'),('C','Same','','21'),('C','Same','','01'),('X','Same','','1'),('C','Name\n','','1'),('C','á','','1'),('O','BAD ID','','1'),('C','N'*65,'','1')]:self.c.mock_reset();self.run_search([],args=args,cpf=6)
 def test_unconfigured_runtime_has_no_fallback(self):self.c.mock_configured(False);self.run_search([],cpf=6)
 def test_failed_open_does_not_close_callers_cursor(self):self.run_search([(request('C','Same')['commands'][0],None,None,9898)],cpf=9898)
 def test_failed_position_closes_only_owned_cursor_and_preserves_cpf(self):
  s=steps();self.run_search([s[0],(s[1][0],None,None,100),s[-1]],cpf=100)
 def test_partial_rows_never_escape_after_read_error(self):
  s=steps();self.run_search(s[:3]+[(s[2][0],None,None,100),s[-1]],cpf=100)
 def test_failed_close_is_not_retried_and_has_no_page_ack(self):
  s=steps();self.run_search(s[:-1]+[(s[-1][0],None,None,9898)],cpf=9898)
 def test_cleanup_failure_does_not_replace_primary_cpf(self):
  s=steps();self.run_search([s[0],(s[1][0],None,None,100),(s[-1][0],None,None,9898)],cpf=100)
 def test_bad_read_status_or_eof_payload_is_rejected(self):
  for status,data in [('23',None),('10',record())]:
   self.c.mock_reset();s=steps();self.run_search(s[:2]+[(s[2][0],status,data,0),s[-1]],cpf=6)
 def test_bad_row_group_duplicate_id_and_excluded_id_are_rejected(self):
  for data,args in [([record(key='Other')],('C','Same','','10')),([record(),record()],('C','Same','','10')),([record()],('C','Same','C1','10'))]:
   self.c.mock_reset();s=steps(*args,rows=data);self.run_search(s[:-2]+[s[-1]] if len(data)>1 else s[:3]+[s[-1]],args=args,cpf=6)
 def test_invalid_lines_nine_and_bad_price_null_or_rrn(self):
  cases=[('O','C1',{5:'9'}),('A','Same',{3:'1000000.00'}),('C','Same',{0:'0'}),('C','Same',{3:None}),('C','Same',{4:'01'})]
  for kind,key,change in cases:
   self.c.mock_reset();data=record(kind,key=key)
   for i,value in change.items():data[i]=value
   s=steps(kind,key,rows=[data]);self.run_search(s[:3]+[s[-1]],args=(kind,key,'','10'),cpf=6)

if __name__=='__main__':unittest.main()
