"""Pure reference business oracle and evidence validation; never runs a service."""
import copy
import re
from decimal import Decimal
from order_close_observations import blocked_workers, concurrent_overlap, require_new_runtime

CONTRACT="order-entry-faults-v3"
RACE_CONTRACT="order-entry-races-v1"
OBJECTS="CUSTOMER ARTICLES STOCK STKMOVE ORDHDR ORDLINE ORDMOVE ORDSRC ORDPUT ORDRUN MASPUT MASTRUN RECEIVE ORDEND ENDPUT ENDRUN".split()
QUERIES={
 "customers":"SELECT cid,name,active,rev FROM ordapp.customer ORDER BY cid",
 "articles":"SELECT sku,name,price,active,rev FROM ordapp.articles ORDER BY sku",
 "stock":"SELECT sku,qty FROM ordapp.stock ORDER BY sku",
 "receipts":"SELECT rid,sku,qty,balance FROM ordapp.stkmove ORDER BY rid",
 "terminal":"SELECT oid,action,base,rev,cid,net,lines FROM ordapp.ordend ORDER BY oid",
 "headers":"SELECT oid,cid,rev,net,lines,state FROM ordapp.ordhdr ORDER BY oid",
 "lines":"SELECT oid,sku,qty,price,amount FROM ordapp.ordline ORDER BY oid,sku",
 "movements":"SELECT oid,rev,sku,oldq,newq,delta,balance FROM ordapp.ordmove ORDER BY oid,rev,sku"}
FIELDS="NUMBER UID STATE RESULT SESSION_ID COMMAND DATABASE_CONTEXT JOBQ".split()
RACE_LABELS={'create','edit','edit-cancel','edit-close','cancel-twice','close-twice','opposite','receipt','scarcity','customer','article'}
CUT_LABELS={'create','edit','create-customer','create-article','edit-customer','edit-article','receipt','cancel','close'}

def integer(s):
 if not isinstance(s,str) or not s.isascii() or not s.isdecimal() or str(int(s))!=s or int(s)>2147483647:raise ValueError("Noncanonical INT")
 return int(s)

def apply(before,op):
 """Decimal/quantity oracle, independent of emitted SQL. Raises on conflicts."""
 s=copy.deepcopy(before)
 def get(t,k):
  rows=[r for r in s[t] if r[0]==k]
  if len(rows)>1:raise ValueError("Duplicate identity")
  return rows[0] if rows else None
 def put(t,k,row):s[t]=[r for r in s[t] if r[0]!=k]+[row]
 def stock(k,d):
  row=get('stock',k)
  if row is None or not 0<=integer(row[1])+d<=2147483647:raise ValueError("Stock bounds")
  row[1]=str(integer(row[1])+d);return row[1]
 kind=op['kind'];a=op['args']
 if kind=='MAS':
  mode,k,rev,name,active,price=a;rev=integer(rev);t='customers' if mode=='C' else 'articles';old=get(t,k)
  if (not rev and old is not None) or (rev and (old is None or integer(old[-1])!=rev)):raise ValueError("Master revision")
  if mode=='C':put(t,k,[k,name,active,str(rev+1)])
  elif mode=='A':
   put(t,k,[k,name,price,active,str(rev+1)])
   if not rev:
    if get('stock',k) is not None:raise ValueError("Orphan stock")
    put('stock',k,[k,'0'])
  else:raise ValueError("Master mode")
 elif kind=='REC':
  rid,sku,q=a;q=integer(q);art=get('articles',sku)
  if not q or get('receipts',rid) is not None or art is None or art[3]!='Y':raise ValueError("Receipt conflict")
  put('receipts',rid,[rid,sku,str(q),stock(sku,q)])
 elif kind=='PUT':
  oid,cid,rev,items=a;rev=integer(rev);old=get('headers',oid);customer=get('customers',cid)
  if customer is None or customer[2]!='Y':raise ValueError("Inactive customer")
  if (not rev and old is not None) or (rev and (old is None or integer(old[2])!=rev or old[5]!='OPEN')):raise ValueError("Order revision")
  previous={r[1]:integer(r[2]) for r in s['lines'] if r[0]==oid};current={};lines=[];net=Decimal(0)
  for token in items.split(','):
   sku,q=token.split(':');q=integer(q);art=get('articles',sku)
   if not q or sku in current or art is None or art[3]!='Y':raise ValueError("Article")
   price=Decimal(art[2]);value=price*q;net+=value;current[sku]=q
   lines.append([oid,sku,str(q),format(price,'.2f'),format(value,'.2f')])
  if not 1<=len(lines)<=8 or net>Decimal('9999999999999999.99'):raise ValueError("Money/lines")
  for sku in sorted(set(previous)|set(current)):
   oldq,newq=previous.get(sku,0),current.get(sku,0);d=oldq-newq;balance=stock(sku,d)
   if d:s['movements'].append([oid,str(rev+1),sku,str(oldq),str(newq),str(d),balance])
  s['lines']=[r for r in s['lines'] if r[0]!=oid]+lines
  put('headers',oid,[oid,cid,str(rev+1),format(net,'.2f'),str(len(lines)),'OPEN'])
 elif kind=='END':
  action,oid,base=a;base=integer(base);h=get('headers',oid)
  if h is None or not base:raise ValueError("Missing order")
  state={'CANCEL':'CANCELED','CLOSE':'CLOSED'}[action];receipt=[oid,action,str(base),str(base+1),h[1],h[3],h[4]]
  if h[5]!='OPEN':
   if h[5]!=state or integer(h[2])!=base+1 or get('terminal',oid)!=receipt:raise ValueError("Opposite terminal/base")
   return s
  if integer(h[2])!=base or get('terminal',oid) is not None:raise ValueError("Terminal revision")
  if action=='CANCEL':
   for r in sorted([r for r in s['lines'] if r[0]==oid]):
    q=integer(r[2]);s['movements'].append([oid,str(base+1),r[1],str(q),'0',str(q),stock(r[1],q)])
  put('terminal',oid,receipt);h[2]=str(base+1);h[5]=state
 else:raise ValueError("Unsupported operation")
 for key in QUERIES:s[key].sort()
 return s

def params(op):
 args=list(op['args'])
 if op['kind']=='REC':args=['R',*args]
 return 'PARM('+' '.join("'"+v.replace("'","''")+"'" for v in args)+')'

def marker(op):
 a=op['args'];kind=op['kind']
 if kind=='PUT':return f'ORDER_ENTRY_COMMITTED OID({a[0]})'
 if kind=='REC':return f'STOCK_RECEIVED RID({a[0]})'
 if kind=='MAS':return f'MASTER_COMMITTED TYPE({a[0]}) ID({a[1]})'
 return f'ORDER_TERMINAL OID({a[1]}) ACTION({a[0]})'

def event(text,stage,uid):
 fields=text.split(':')
 if len(fields)!=4 or fields[0]!=stage:raise ValueError("Malformed gate stage")
 native,owner,backend=fields[1:]
 if not integer(native) or integer(owner)!=uid or not integer(backend):raise ValueError("Gate identity/backend")
 return {'native':native,'uid':owner,'backend':backend,'stage':stage}

def live(job,e,uid):
 expected={'STATE':'Running','PROCESS_OBSERVATION':'CURRENT','DATABASE_CONTEXT':'POSTGRESQL','UID':str(uid),'PID':e['native']}
 if any(job.get(k)!=v for k,v in expected.items()) or not integer(job['NUMBER']):raise ValueError("Not this live owned native job")

def before_event(active,locks,uid):
 """Bind a transaction-only marker to the exact native worker and SQL job."""
 if (not isinstance(locks,list) or len(locks)!=1 or not isinstance(locks[0],list)
     or len(locks[0])!=5 or not all(isinstance(field,str) for field in locks[0])):
  raise ValueError("Missing or ambiguous private transaction marker")
 pid,owner,backend,database,role=locks[0]
 session=active.get('SESSION_ID') or ''
 if (not re.fullmatch('[0-9a-f]{32}',session) or not re.fullmatch('[1-9][0-9]{0,9}',database)
     or role!=f'l400_{database}_j_{session}'):
  raise ValueError("Unexpected transaction marker owner")
 result=event(f'BEFORE:{pid}:{owner}:{backend}','BEFORE',uid)
 live(active,result,uid)
 return result

def same_worker(original,observed):
 if any(original[k]!=observed[k] for k in ('NUMBER','UID','SESSION_ID','COMMAND','DATABASE_CONTEXT','JOBQ')):
  raise ValueError("Worker context or identity changed")

def race_effect(r,uid):
 jobs=r['overlap'];events=r['events']
 if not concurrent_overlap(jobs,uid) or len(events)!=2:raise ValueError("Distinct simultaneous jobs missing")
 by_pid={e['native']:e for e in events}
 if len(by_pid)!=2:raise ValueError("Duplicate gate PID")
 for job in jobs:
  if by_pid[job['PID']]['stage']!='BEGIN':raise ValueError('Wrong race gate stage')
  live(job,by_pid[job['PID']],uid)
 if not blocked_workers(r['blocked'],[e['backend'] for e in events],r['blocker']):raise ValueError("Actual backends not blocked by owned lock")
 if r.get('numbers')!=[j['NUMBER'] for j in jobs] or r['numbers']!=[j['NUMBER'] for j in r['terminal']]:raise ValueError("Terminal jobs are not the observed workers")
 for job,terminal in zip(jobs,r['terminal'],strict=True):same_worker(job,terminal)
 winners=[i for i,j in enumerate(r['terminal']) if j['STATE']=='Completed' and j['RESULT']=='Exit(0)']
 if len(winners)!=(2 if r['both_complete'] else 1):raise ValueError("Unexpected winners/uncertain results")
 if r['both_complete']!=(r['label'] in {'cancel-twice','close-twice'}):raise ValueError('Wrong winner count contract')
 expected=copy.deepcopy(r['before'])
 for i,j in enumerate(r['terminal']):
  log=r['logs'][j['NUMBER']]
  if i in winners:
   if marker(r['ops'][i]) not in log:raise ValueError("Native acknowledgement absent")
   expected=apply(expected,r['ops'][i])
  elif j['STATE']!='Failed' or not any(m in log for m in r['allowed_failures']):raise ValueError("Unknown failure")
 if expected!=r['after']:raise ValueError("Not exact unique effect or unrelated changes")

def cut_effect(r,uid):
 live(r['active'],r['event'],uid)
 live(r['control_identity'],r['event'],uid)
 if r['event']['stage']!=r['phase'] or not r['control_acknowledged']:raise ValueError('Missing exact boundary/control acknowledgement')
 if r['terminal']['NUMBER']!=r['active']['NUMBER'] or r['terminal']['STATE']!='Ended' or r['terminal']['RESULT']!='Signal(9)':raise ValueError("Owned immediate termination unproved")
 if r['active']['NUMBER']!=r['number']:raise ValueError("Wrong cut worker number")
 same_worker(r['active'],r['control_identity'])
 same_worker(r['active'],r['terminal'])
 if marker(r['op']) in r['log']:raise ValueError("Application already acknowledged")
 if r['phase']=='BEFORE':
  if before_event(r['active'],r.get('before_lock'),uid)!=r['event']:
   raise ValueError('Transaction marker and observed event disagree')
  if r.get('before_lock_after')!=[]:
   raise ValueError('Private transaction marker not released')
  expected=r['before']
  if r['xid_at_gate']<1:raise ValueError("Live write transaction unobserved")
 elif r['phase']=='AFTER':
  expected=apply(r['before'],r['op'])
  if r['xid_at_gate']!=0:raise ValueError("Commit not finished")
 else:raise ValueError("Unknown cut")
 # Keep the gate critical section bounded: no catalog/data snapshot while
 # the native worker waits. Full before/after snapshots still prove effects.
 if r['after']!=expected or r['xid_after']!=0:raise ValueError("Partial/lost effect or live transaction remains")

def durable(job):return {k:job[k] for k in FIELDS}

def reopened(prior,peer,snapshot,jobs,logs,*,races_only=False):
 # The caller selects the exercise independently of the receipt being read.
 contract=RACE_CONTRACT if races_only else CONTRACT
 if prior.get('contract')!=contract or prior.get('result')!='PASS' or not prior.get('races'):raise ValueError("Successful proof for the selected exercise required")
 if len(prior['races'])!=11 or {r['label'] for r in prior['races']}!=RACE_LABELS:raise ValueError("Incomplete or duplicate race coverage")
 if races_only:
  if prior.get('cuts')!=[] or any(c['command'] in ('ENDJOB','HLDJOB','RLSJOB') for c in prior['commands']):
   raise ValueError("Unexpected worker control in race evidence")
 elif not prior.get('cuts') or len(prior['cuts'])!=18 or {(r['phase'],r['label']) for r in prior['cuts']}!={(p,l) for p in ['BEFORE','AFTER'] for l in CUT_LABELS}:raise ValueError("Incomplete or duplicate COMMIT boundary coverage")
 if any(r.get('result')!='PASS' for r in prior['races']+prior['cuts']):raise ValueError("Incomplete per-case proof")
 uid=prior['runtime_peer']['uid']
 plan={label:(ops,both,failures) for label,ops,setup,both,failures in race_plan()}
 for r in prior['races']:
  if (r['ops'],r['both_complete'],r['allowed_failures'])!=plan[r['label']]:raise ValueError('Race differs from selected fixture contract')
  race_effect(r,uid)
 for r in prior['cuts']:
  if r['op']!=cut_plan(r['before'],r['phase'])[r['label']]:raise ValueError('Cut differs from selected boundary contract')
  cut_effect(r,uid)
 history=prior.get('peer_history',[])
 if not history or history[-1]!=prior['runtime_peer'] or len({p['pid'] for p in history})!=len(history):raise ValueError("Runtime peer history invalid")
 for previous,current in zip(history,history[1:]):require_new_runtime(previous,current)
 require_new_runtime(prior['runtime_peer'],peer)
 if peer['pid'] in {p['pid'] for p in history}:raise ValueError("Same previously observed process cannot count as another reopen")
 current=prior['initial_snapshot'];races=[];cuts=[]
 for step in prior['steps']:
  if step['kind']=='fixture':
   if step['before']!=current or apply(current,step['op'])!=step['after']:raise ValueError("Fixture oracle chain changed")
   current=step['after']
  elif step['kind']=='race' or (step['kind']=='cut' and not races_only):
   kind=step['kind'];index=step['index'];record=prior['races' if kind=='race' else 'cuts'][index]
   if record['before']!=current:raise ValueError("Disconnected effect proof")
   (races if kind=='race' else cuts).append(index);current=record['after']
  else:raise ValueError("Unknown evidence step")
 if races!=list(range(11)) or cuts!=list(range(0 if races_only else 18)) or current!=prior['snapshot']:raise ValueError("Incomplete effect/persistence chain")
 numbers=[j['NUMBER'] for j in prior['jobs']]
 expected=[n for r in prior['races'] for n in r['numbers']]+[r['number'] for r in prior['cuts']]
 required=22 if races_only else 40
 if len(numbers)!=required or len(set(numbers))!=required or numbers!=expected:raise ValueError("Missing or duplicate durable worker coverage")
 by_number={j['NUMBER']:j for j in prior['jobs']}
 for r in prior['races']:
  if any(durable(j)!=by_number[j['NUMBER']] or r['logs'][j['NUMBER']]!=prior['job_logs'][j['NUMBER']] for j in r['terminal']):raise ValueError('Race terminal/log not retained in durable baseline')
 for r in prior['cuts']:
  if durable(r['terminal'])!=by_number[r['number']] or r['log']!=prior['job_logs'][r['number']]:raise ValueError('Cut terminal/log not retained in durable baseline')
 if prior['snapshot']!=snapshot or prior['jobs']!=[durable(j) for j in jobs] or prior['job_logs']!=logs:raise ValueError("Business, IDs, jobs or logs changed after reopen")

FAIL_REV=["Revision conflict or invalid existing header","OPEN revision conflict","Terminal state/action/revision conflict"]
def op(kind,*args):return {"kind":kind,"args":[str(a) for a in args]}

def race_plan():
 cases=[
  ('create',[op('PUT','JR0','JC1',0,'JSA:1')]*2,[],False,["SQLSTATE(23505)",'Revision conflict or invalid existing header']),
  ('edit',[op('PUT','JR1','JC1',1,'JSA:3'),op('PUT','JR1','JC1',1,'JSA:4')],[op('PUT','JR1','JC1',0,'JSA:2')],False,FAIL_REV),
  ('edit-cancel',[op('PUT','JR2','JC1',1,'JSA:3'),op('END','CANCEL','JR2',1)],[op('PUT','JR2','JC1',0,'JSA:2')],False,FAIL_REV),
  ('edit-close',[op('PUT','JR3','JC1',1,'JSA:3'),op('END','CLOSE','JR3',1)],[op('PUT','JR3','JC1',0,'JSA:2')],False,FAIL_REV),
  ('cancel-twice',[op('END','CANCEL','JR4',1)]*2,[op('PUT','JR4','JC1',0,'JSA:2')],True,[]),
  ('close-twice',[op('END','CLOSE','JR5',1)]*2,[op('PUT','JR5','JC1',0,'JSA:2')],True,[]),
  ('opposite',[op('END','CANCEL','JR6',1),op('END','CLOSE','JR6',1)],[op('PUT','JR6','JC1',0,'JSA:2')],False,FAIL_REV),
  ('receipt',[op('REC','JRREC','JSA',3)]*2,[],False,["SQLSTATE(23505)",'Receipt identifier exists or is invalid']),
  ('scarcity',[op('PUT','JR7','JC1',0,'JLOW:1'),op('PUT','JR8','JC1',0,'JLOW:1')],[],False,['Stock missing, insufficient or outside INT bounds']),
  ('customer',[op('MAS','C','JC1',1,'Name one','Y','0.00'),op('MAS','C','JC1',1,'Name two','Y','0.00')],[],False,['Master revision conflict or invalid row']),
  ('article',[op('MAS','A','JSA',1,'Name one','Y','1.25'),op('MAS','A','JSA',1,'Name two','Y','1.25')],[],False,['Master revision conflict or invalid row'])]
 return cases

def cut_plan(state,phase):
 tag={'BEFORE':'JB','AFTER':'JA'}[phase]
 crev=next(r[-1] for r in state['customers'] if r[0]=='JC1')
 arev=next(r[-1] for r in state['articles'] if r[0]=='JSA')
 return {
 'create':op('PUT',tag+'NEW','JC1',0,'JSA:1'),
 'edit':op('PUT',tag+'EDIT','JC1',1,'JSA:3'),
 'create-customer':op('MAS','C',tag+'CUST',0,'Cut customer','Y','0.00'),
 'create-article':op('MAS','A',tag+'ART',0,'Cut article','Y','2.35'),
 'edit-customer':op('MAS','C','JC1',crev,'Edited customer','Y','0.00'),
 'edit-article':op('MAS','A','JSA',arev,'Edited article','Y','2.50'),
 'receipt':op('REC',tag+'REC','JSA',3),
 'cancel':op('END','CANCEL',tag+'CAN',1),
 'close':op('END','CLOSE',tag+'CLO',1)}

def observe_startup(numbers,uid,get_job,get_ready_count,samples,*,clock,pause):
 """Read-only startup evidence, not concurrency qualification.
 Always sample both submitted jobs before READY, including READY=0.
 Exceptions retain the observation made so far and are never retried here.
 The existing8s budget and50ms polling remain fixed; late samples cannot pass.
 """
 if len(numbers)!=2 or len(set(numbers))!=2 or any(not isinstance(n,str) or not n.isascii() or not n.isdecimal() or str(int(n))!=n or int(n)<=0 for n in numbers):
  raise ValueError("Two distinct canonical submitted jobs required")
 if type(uid) is not int or uid<0:raise ValueError("Authenticated UID required")
 started=clock()
 terminal={'Completed','Failed','Ended','Interrupted','Cancelled'}
 while clock()-started<8:
  sample={'elapsed':clock()-started,'jobs':[]};samples.append(sample)
  for number in numbers:
   try:
    row=get_job(number);sample['jobs'].append(copy.deepcopy(row))
    if not isinstance(row,dict) or row.get('NUMBER')!=number:raise ValueError("WRKJOB returned another identity")
    if row.get('UID')!=str(uid):raise ValueError("Submitted worker identity domain changed")
   except Exception as error:
    sample['elapsed']=clock()-started
    sample['observation_error']={'command':'WRKJOB','job':number,'detail':repr(error)}
    raise
  try:
   count=get_ready_count();sample['ready_count']=count
   if type(count) is not int or not 0<=count<=2:raise ValueError("READY count outside owned two-entry gate")
  except Exception as error:
   sample['elapsed']=clock()-started
   sample['observation_error']={'command':'DSPDTAQ READY','detail':repr(error)}
   raise
  sample['elapsed']=clock()-started
  if sample['elapsed']>=8:return {'ready':False,'reason':'deadline','elapsed':sample['elapsed'],'limit_seconds':8}
  if any(row['STATE'] in terminal for row in sample['jobs']):
   return {'ready':False,'reason':'terminal','elapsed':sample['elapsed'],'limit_seconds':8}
  if concurrent_overlap(sample['jobs'],uid) and count==2:
   return {'ready':True,'reason':'ready-for-lock-observation','elapsed':sample['elapsed'],'limit_seconds':8}
  pause(.05)
 return {'ready':False,'reason':'deadline','elapsed':clock()-started,'limit_seconds':8}
