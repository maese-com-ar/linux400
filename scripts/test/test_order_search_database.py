#!/usr/bin/env python3
"""Qualify native ORDAPP SEARCH and reopens using an isolated PostgreSQL runtime.
Requires NEW ORDAPP installed with --with-search. Never starts/configures
services. Initial writes are explicit; --verify-restart is read-only.
Always use NEW evidence.
"""
import argparse
import hashlib
import json
from pathlib import Path
from order_close_observations import runtime_peer,require_new_runtime
from order_entry_fault_support import QUERIES,OBJECTS
from order_entry_search_support import CONTRACT,FILES,FIELDS,request,parse_output
from test_runtime_database import Session

SEARCH_OBJECTS=['CUSTNAME','ARTNAME','ORDCUST','SEARCH','FINDRUN']
TWIN='O\'Brien "Lookup" \\ A'

def literal(s):return "'"+s.replace("'","''")+"'"

def main():
 p=argparse.ArgumentParser(description=__doc__)
 p.add_argument('--runtime-socket',type=Path,required=True)
 p.add_argument('--evidence',type=Path,required=True)
 mode=p.add_mutually_exclusive_group(required=True)
 mode.add_argument('--prepare-fixture',action='store_true',help='Explicitly mutate a NEW isolated ORDAPP via its existing C/CL writers')
 mode.add_argument('--verify-restart',type=Path,help='Read-only comparison with a successful previous report; requires new runtime PID')
 args=p.parse_args();session=None;metadata=None;other=None
 report={'result':'FAIL','contract':CONTRACT,'checks':[],'commands':[],'cases':[],
         'scope':'C/CL LF lookup in a dedicated configured PG runtime; no SDK/installed/global recovery/RPG/DSPF acceptance'}
 with args.evidence.open('x') as evidence:
  def checkpoint():
   evidence.seek(0);json.dump(report,evidence,indent=2);evidence.truncate();evidence.flush()
  checkpoint()
  def check(label,value):
   report['checks'].append({'label':label,'pass':bool(value)});checkpoint()
   print(('PASS ' if value else 'FAIL ')+label,flush=True)
   if not value:raise AssertionError(label)
  def call(command,*arguments,success=True,client=None):
   response=(session if client is None else client).call(command,*arguments,structured=True,succeeds=success)
   report['commands'].append({'command':command,'arguments':arguments,'response':response});return response
  def rows(sql,client=None):return call('STRSQL',sql,client=client)['tables'][0]['rows']
  def snapshot():
   result={k:rows(sql) for k,sql in QUERIES.items()}
   # Read object identity via a separate catalog job, without unbinding or
   # replacing the retained SQL/record context of the job under test.
   result['ids']={name:call('DSPOBJD',f'OBJ(ORDAPP/{name})',client=metadata)['tables'][0]['rows'][0][11] for name in [*OBJECTS,*SEARCH_OBJECTS]}
   return result
  def lf_metadata():
   result={}
   for kind,(logical,physical,group,identity) in FILES.items():
    tables=call('DSPFD',f'FILE(ORDAPP/{logical})','TYPE(*ATR *ACCPTH)')['tables']
    attributes=dict(zip(tables[0]['columns'],tables[0]['rows'][0]))
    check('lookup object is LF over the selected PF with two native ascending keys',attributes['ATTRIBUTE']=='LF' and attributes['BASE_LIBRARY']=='ORDAPP' and attributes['BASE_FILE']==physical and attributes['KEYS']=='2' and tables[1]['rows']==[['1',group,'ASC','LAST'],['2',identity,'ASC','LAST']])
    result[logical]=tables
   return result
  def find(kind,key,after='',limit='10',retain=True):
   q=request(kind,key,after,limit);before=snapshot()
   _,base,group,identity=FILES[kind]
   cols={'C':'cid,name,active,rev','A':'sku,name,price,active,rev','O':'oid,cid,rev,net,lines,state'}[kind]
   predicate=group.lower()+'='+literal(q['key'])
   if q['after']:predicate+=' AND '+identity.lower()+'>'+literal(q['after'])
   values=rows('SELECT '+cols+' FROM ordapp.'+base.lower()+' WHERE '+predicate+' ORDER BY '+group.lower()+','+identity.lower()+' LIMIT '+str(q['limit']+1))
   expected_rows=[{'type':kind,**dict(zip(FIELDS[kind],row))} for row in values[:q['limit']]]
   more=len(values)>q['limit'];expected={'rows':expected_rows,'page':{'type':kind,'key':q['key'],'count':len(expected_rows),'more':more,'after':expected_rows[-1]['id'] if more else ''}}
   response=call('CALL','PGM(ORDAPP/FINDRUN)','PARM('+ ' '.join(literal(x) for x in [kind,key,after,limit])+')')
   actual=parse_output(response['message'],q)
   check('LF native group/page equals independently queried PF SQL order and exact values',actual==expected)
   check('lookup preserves all business rows and object identities',snapshot()==before)
   if retain:report['cases'].append({'args':[kind,key,after,limit],'result':actual})
   return actual
  try:
   session=Session(args.runtime_socket);report['runtime_peer']=runtime_peer(session.socket)
   metadata=Session(args.runtime_socket)
   root=Path(__file__).resolve().parents[2]
   report['client_sources']={name:hashlib.sha256((root/'examples/order_entry'/name).read_bytes()).hexdigest() for name in ['search.c','search.clp']}
   report['lf_metadata']=lf_metadata()
   if args.verify_restart:
    prior=json.loads(args.verify_restart.read_text())
    check('successful same-contract previous source/evidence required',prior['result']=='PASS' and prior['contract']==CONTRACT and prior['client_sources']==report['client_sources'])
    check('LF metadata preserved',report['lf_metadata']==prior['lf_metadata'])
    history=prior['peer_history'];check('whole prior process history is unique and ends at previous peer',bool(history) and history[-1]==prior['runtime_peer'] and len({x['pid'] for x in history})==len(history))
    for previous,current in zip(history,history[1:]):require_new_runtime(previous,current)
    require_new_runtime(prior['runtime_peer'],report['runtime_peer'])
    check('new peer never reused earlier process PID',report['runtime_peer']['pid'] not in {x['pid'] for x in history})
    check('all8PF/21object IDs survived reapertura',snapshot()==prior['snapshot'])
    report['peer_history']=history+[report['runtime_peer']]
    for case in prior['cases']:check('persisted LF lookup page unchanged',find(*case['args'])==case['result'])
   else:
    initial=snapshot();check('new default kit with empty business history',
      [r[0] for r in initial['customers']]==['C1','C2'] and [r[0] for r in initial['articles']]==['NUT','TAPE','WIDGET'] and
      initial['stock']==[['NUT','100'],['TAPE','100'],['WIDGET','100']] and all(not initial[k] for k in ['receipts','terminal','headers','lines','movements']))
    report['peer_history']=[report['runtime_peer']]
    def run(program,values):return call('CALL','PGM(ORDAPP/'+program+')','PARM('+' '.join(literal(str(x)) for x in values)+')')
    for index in range(1,23):run('MASTRUN',['C','LC'+str(index),0,TWIN,'N' if index==2 else 'Y','0.00'])
    for sku in ['LA1','LA2']:
     run('MASTRUN',['A',sku,0,TWIN,'Y','1.25']);run('RECEIVE',['LR'+sku,sku,10])
    run('MASTRUN',['A','LA2',1,TWIN,'N','1.25'])
    for oid in ['LO1','LO2','LO3']:run('ORDRUN',[oid,'LC1',0,'LA1:1'])
    run('ENDRUN',['CANCEL','LO2',1]);run('ENDRUN',['CLOSE','LO3',1])
    for values in [('C',TWIN,'','1'),('C',TWIN,'LC1','1'),('C',TWIN,'LC0','20'),('A',TWIN,'','1'),('A',TWIN,'LA1','1'),('O','LC1','','2'),('O','LC1','LO2','20'),('C','Missing lookup','','10'),('O','MISSING','','10')]:find(*values)
    first_page=find('C',TWIN,'','20');check('native maximum page retains a lookahead',first_page['page']['more'] and len(first_page['rows'])==20)
    second_page=find('C',TWIN,first_page['page']['after'],'20')
    check('two pages preserve all22duplicate names without repeated identities',len({r['id'] for r in first_page['rows']+second_page['rows']})==22 and not second_page['page']['more'])
    before=snapshot();call('L400RCD','OP(OPEN)','ID(OASEARCH)','FILE(ORDAPP/CUSTNAME)','MODE(*INPUT)')
    call('CALL','PGM(ORDAPP/FINDRUN)','PARM('+ ' '.join(literal(x) for x in ['C',TWIN,'','1'])+')',success=False)
    keys=literal(json.dumps([TWIN]));call('L400RCD','OP(SETLL)','ID(OASEARCH)','KEYS('+keys+')')
    result=call('L400RCD','OP(READE)','ID(OASEARCH)','KEYS('+keys+')')
    check('failed OPEN preserves pre-existing caller cursor',result['tables'][0]['rows'][0][0]=='00')
    call('L400RCD','OP(CLOSE)','ID(OASEARCH)');check('collision has no business effect',snapshot()==before)
    other=Session(args.runtime_socket);call('STRCMTCTL')
    call('STRSQL',"UPDATE ordapp.customer SET name='Private lookup',rev=rev+1 WHERE cid='LC1'")
    find('C','Private lookup',retain=False)
    check('lookup did not commit caller unit',rows("SELECT name FROM ordapp.customer WHERE cid='LC1'",client=other)==[[TWIN]])
    call('STRCMTCTL',success=False);call('ROLLBACK');check('caller can roll back own changes after lookup',snapshot()==before)
    call('CALL','PGM(ORDAPP/FINDRUN)',"PARM(C 'Missing lookup' '' 21)",success=False)
    check('invalid lookup leaves business and identities unchanged',snapshot()==before)
   report['snapshot']=snapshot();report['result']='PASS'
  except Exception as error:report['error']=repr(error)
  finally:
   if other is not None:other.close()
   if metadata is not None:metadata.close()
   if session is not None:session.close()
   checkpoint()
 if report['result']!='PASS':raise SystemExit(report.get('error','FAIL'))

if __name__=='__main__':main()
