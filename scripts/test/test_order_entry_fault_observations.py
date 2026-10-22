#!/usr/bin/env python3
"""OFFLINE synthetic evidence validators only. No compiler/runtime/socket/PG."""
import copy
from pathlib import Path
import unittest
from order_entry_fault_support import *
from order_entry_fault_sources import instrument

def worker(number,pid,state='Running',result=None):
 return {'NUMBER':str(number),'PID':str(pid),'UID':'1000','STATE':state,'RESULT':result,
         'PROCESS_OBSERVATION':'CURRENT','DATABASE_CONTEXT':'POSTGRESQL',
         'SESSION_ID':'s'+str(number),'COMMAND':'CALL fixed-fixture','JOBQ':'OWNQ'}

def proof():
 state={k:[] for k in QUERIES};state['ids']={n:'fake-'+n for n in OBJECTS}
 p={'contract':CONTRACT,'result':'PASS','runtime_peer':{'pid':100,'uid':1000,'gid':1000},
    'peer_history':[{'pid':100,'uid':1000,'gid':1000}],'initial_snapshot':copy.deepcopy(state),
    'steps':[],'races':[],'cuts':[],'jobs':[],'job_logs':{}}
 def fixture(operation):
  nonlocal state
  after=apply(state,operation)
  p['steps'].append({'kind':'fixture','before':state,'after':after,'op':operation});state=after
 fixture(op('MAS','C','JC1',0,'Probe customer','Y','0.00'))
 for sku,q in [('JSA',100),('JLOW',1)]:
  fixture(op('MAS','A',sku,0,'Probe article','Y','1.25'));fixture(op('REC','JSEED'+sku,sku,q))
 for index,(label,ops,setup,both,failures) in enumerate(race_plan()):
  for operation in setup:fixture(operation)
  number=1000+2*index;active=[worker(number,500+2*index),worker(number+1,501+2*index)]
  r={'label':label,'ops':ops,'before':state,'both_complete':both,'allowed_failures':failures,
     'numbers':[j['NUMBER'] for j in active],'overlap':active,
     'events':[event(f'BEGIN:{500+2*index}:1000:{700+2*index}','BEGIN',1000),event(f'BEGIN:{501+2*index}:1000:{701+2*index}','BEGIN',1000)],
     'blocker':'900','blocked':[[str(700+2*index),'900'],[str(701+2*index),str(700+2*index)]],'result':'PASS'}
  state=apply(state,ops[0])
  if both:state=apply(state,ops[1])
  r['after']=state
  r['terminal']=[{**j,'STATE':'Completed' if i==0 or both else 'Failed','RESULT':'Exit(0)' if i==0 or both else 'Exit(6)'} for i,j in enumerate(active)]
  r['logs']={j['NUMBER']:marker(ops[i]) if i==0 or both else failures[0] for i,j in enumerate(r['terminal'])}
  p['races'].append(r);p['steps'].append({'kind':'race','index':index})
  p['jobs'] += [durable(j) for j in r['terminal']];p['job_logs'].update(r['logs'])
 for phase in ['BEFORE','AFTER']:
  tag='JB' if phase=='BEFORE' else 'JA'
  for suffix in ['EDIT','CAN','CLO']:fixture(op('PUT',tag+suffix,'JC1',0,'JSA:2'))
  for label,operation in cut_plan(state,phase).items():
   index=len(p['cuts']);n=1100+index;active=worker(n,n+500)
   r={'label':label,'phase':phase,'op':operation,'before':state,'number':str(n),'active':active,
      'event':event(f'{phase}:{n+500}:1000:{n+700}',phase,1000),
      'terminal':{**active,'STATE':'Ended','RESULT':'Signal(9)'},'log':'owned test termination',
      'control_identity':copy.deepcopy(active),'control_acknowledged':True,
      'xid_at_gate':1 if phase=='BEFORE' else 0,'xid_after':0,'result':'PASS'}
   state=state if phase=='BEFORE' else apply(state,operation)
   r.update(after=state);p['cuts'].append(r);p['steps'].append({'kind':'cut','index':index})
   p['jobs'].append(durable(r['terminal']));p['job_logs'][str(n)]=r['log']
 p['snapshot']=state
 return p

class FaultEvidence(unittest.TestCase):
 @classmethod
 def setUpClass(cls):cls.base=proof()
 def setUp(self):self.p=copy.deepcopy(self.base)
 def verify(self,peer=None):
  reopened(self.p,peer or {'pid':101,'uid':1000,'gid':1000},self.p['snapshot'],self.p['jobs'],self.p['job_logs'])
 def test_complete_synthetic_coverage_validates_offline(self):self.verify()
 def test_same_process_reconnection_cannot_be_a_reopen(self):
  with self.assertRaises(ValueError):self.verify(self.p['runtime_peer'])
 def test_repeated_newer_process_cannot_count_as_another_reopen(self):
  self.p['peer_history'].append({'pid':101,'uid':1000,'gid':1000});self.p['runtime_peer']=self.p['peer_history'][-1]
  with self.assertRaises(ValueError):self.verify({'pid':100,'uid':1000,'gid':1000})
 def test_identity_domain_change_is_rejected(self):
  with self.assertRaises(ValueError):self.verify({'pid':101,'uid':1001,'gid':1000})
 def test_partial_race_coverage_cannot_reopen_as_pass(self):
  self.p['races'].pop()
  with self.assertRaises(ValueError):self.verify()
 def test_duplicate_cut_label_is_not_full_coverage(self):
  self.p['cuts'][1]['label']=self.p['cuts'][0]['label']
  with self.assertRaises(ValueError):self.verify()
 def test_failed_case_cannot_be_adopted(self):
  self.p['cuts'][0]['result']='FAIL'
  with self.assertRaises(ValueError):self.verify()
 def test_one_native_process_is_not_two_workers(self):
  r=self.p['races'][0];r['overlap'][1]['PID']=r['overlap'][0]['PID']
  with self.assertRaises(ValueError):race_effect(r,1000)
 def test_two_gate_events_need_distinct_real_backends(self):
  r=self.p['races'][0];r['events'][1]['backend']=r['events'][0]['backend']
  with self.assertRaises(ValueError):race_effect(r,1000)
 def test_gate_pid_must_match_current_native_job(self):
  r=self.p['races'][0];r['events'][0]['native']='999'
  with self.assertRaises((ValueError,KeyError)):race_effect(r,1000)
 def test_one_blocked_worker_does_not_prove_overlap(self):
  r=self.p['races'][0];r['blocked'][1][1]=''
  with self.assertRaises(ValueError):race_effect(r,1000)
 def test_foreign_lock_graph_is_rejected(self):
  r=self.p['races'][0];r['blocked'][0][1]='9999'
  with self.assertRaises(ValueError):race_effect(r,1000)
 def test_substituted_terminal_job_is_rejected(self):
  r=self.p['races'][0];r['terminal'][0]['NUMBER']='9999'
  with self.assertRaises(ValueError):race_effect(r,1000)
 def test_unrecognized_worker_failure_is_not_a_conflict(self):
  r=self.p['races'][0];r['logs'][r['terminal'][1]['NUMBER']]='transport failed'
  with self.assertRaises(ValueError):race_effect(r,1000)
 def test_double_stock_effect_is_not_unique_success(self):
  r=self.p['races'][0];r['after']['stock'][0][1]='96'
  with self.assertRaises(ValueError):race_effect(r,1000)
 def test_no_native_acknowledgement_is_not_a_completed_winner(self):
  r=self.p['races'][0];r['logs'][r['terminal'][0]['NUMBER']]=''
  with self.assertRaises(ValueError):race_effect(r,1000)
 def test_before_cut_requires_live_write_transaction(self):
  r=self.p['cuts'][0];r['xid_at_gate']=0
  with self.assertRaises(ValueError):cut_effect(r,1000)
 def test_gate_stage_cannot_be_relabelled(self):
  r=self.p['cuts'][0];r['event']['stage']='AFTER'
  with self.assertRaises(ValueError):cut_effect(r,1000)
 def test_termination_control_must_be_acknowledged(self):
  r=self.p['cuts'][0];r['control_acknowledged']=False
  with self.assertRaises(ValueError):cut_effect(r,1000)
 def test_after_cut_requires_commit_finished(self):
  r=self.p['cuts'][9];r['xid_at_gate']=1
  with self.assertRaises(ValueError):cut_effect(r,1000)
 def test_termination_cannot_be_inferred_from_exit_or_timeout(self):
  r=self.p['cuts'][0];r['terminal']['RESULT']='Exit(1)'
  with self.assertRaises(ValueError):cut_effect(r,1000)
 def test_before_application_ack_cut_rejects_existing_ack(self):
  r=self.p['cuts'][9];r['log']=marker(r['op'])
  with self.assertRaises(ValueError):cut_effect(r,1000)
 def test_transaction_must_release_xid_lock_after_cut(self):
  r=self.p['cuts'][0];r['xid_after']=1
  with self.assertRaises(ValueError):cut_effect(r,1000)
 def test_disconnected_snapshot_chain_is_rejected(self):
  self.p['steps'][0]['before']['stock'].append(['FOREIGN','1'])
  with self.assertRaises(ValueError):self.verify()
 def test_missing_or_duplicate_durable_job_is_rejected(self):
  self.p['jobs'][-1]=self.p['jobs'][0]
  with self.assertRaises(ValueError):self.verify()
 def test_reopened_log_content_must_match(self):
  logs=copy.deepcopy(self.p['job_logs']);logs[next(iter(logs))]+=' changed'
  with self.assertRaises(ValueError):reopened(self.p,{'pid':101,'uid':1000,'gid':1000},self.p['snapshot'],self.p['jobs'],logs)
 def test_changed_baseline_log_cannot_replace_per_case_proof(self):
  key=next(iter(self.p['job_logs']));self.p['job_logs'][key]+=' altered'
  with self.assertRaises(ValueError):self.verify()
 def test_terminal_identity_must_still_be_same_authenticated_worker(self):
  r=self.p['cuts'][0];r['terminal']['SESSION_ID']='foreign'
  with self.assertRaises(ValueError):cut_effect(r,1000)
 def test_original_production_tree_is_still_exact_candidate(self):
  from order_entry_fault_sources import source_manifest
  repo=Path(__file__).resolve().parents[2]
  sources=source_manifest(repo,'d143528973012e5032fa7efadff608aa9574fe3c')
  self.assertEqual(set(sources),{'put.c','master.c','finish.c'})
 def test_source_generator_embeds_exact_candidate_span_without_compiling(self):
  repo=Path(__file__).resolve().parents[2]
  for name in ['put.c','master.c','finish.c']:
   source=(repo/'examples/order_entry'/name).read_text()
   for phase in ['BEGIN','BEFORE','AFTER']:
    result=instrument(source,phase)
    self.assertTrue(result.startswith('#define l400_command_buffer probe_command\n'+source))
    self.assertLess(len(result.encode()),30001)
    self.assertIn('RCVDTAQ DTAQ(ORDPROBE/GO) WAIT(10)',result)
 def test_terminal_replay_does_not_add_inventory_movements(self):
  state=copy.deepcopy(self.p['snapshot'])
  for r in self.p['cuts']:
   if r['phase']=='AFTER' and r['op']['kind']=='END':
    self.assertEqual(apply(state,r['op']),state)
 def test_oracle_preserves_money_beyond_binary64(self):
  state={k:[] for k in QUERIES};state['ids']={}
  state=apply(state,op('MAS','C','C',0,'Name','Y','0.00'))
  state=apply(state,op('MAS','A','A',0,'Article','Y','999999.99'))
  state=apply(state,op('REC','R','A',2147483647))
  state=apply(state,op('PUT','O','C',0,'A:2147483647'))
  self.assertEqual(state['headers'][0][3],'2147483625525163.53')

if __name__=='__main__':unittest.main()
