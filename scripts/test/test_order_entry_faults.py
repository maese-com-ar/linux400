#!/usr/bin/env python3
"""Isolated runtime races and native process cuts, or read-only reopen.
Never starts services or changes limits. Initial run creates NEW ORDPROBE and J*
fixtures in a previously installed ORDAPP. Failed attempts are never retried.
"""
import argparse, hashlib, json, re, time
from pathlib import Path
from test_runtime_database import Session
from order_close_observations import blocked_workers, concurrent_overlap, runtime_peer
from order_entry_fault_support import CONTRACT, RACE_CONTRACT, OBJECTS, QUERIES, apply, params, marker, event, live, before_event, same_worker, race_effect, cut_effect, durable, reopened, race_plan, cut_plan, observe_startup
from order_entry_fault_sources import instrument, source_manifest, artifacts

END_STATES={'Completed','Failed','Ended','Interrupted','Cancelled'}
PROGRAM={'PUT':'ORDRUN','MAS':'MASTRUN','REC':'RECEIVE','END':'ENDRUN'}
SOURCE={'PUT':'put.c','MAS':'master.c','REC':'master.c','END':'finish.c'}
STEM={'put.c':'PUT','master.c':'MAS','finish.c':'END'}
FAIL_REV=['Revision conflict or invalid existing header','OPEN revision conflict','Terminal state/action/revision conflict']

def op(kind,*args):return {'kind':kind,'args':[str(a) for a in args]}

def main():
 p=argparse.ArgumentParser(description=__doc__,allow_abbrev=False)
 p.add_argument('--runtime-socket',type=Path,required=True)
 p.add_argument('--evidence',type=Path,required=True)
 p.add_argument('--candidate',required=True)
 p.add_argument('--candidate-manifest',type=Path,required=True)
 p.add_argument('--jobq',required=True)
 p.add_argument('--verify-restart',type=Path)
 scope=p.add_mutually_exclusive_group(required=True)
 scope.add_argument('--races-only',action='store_true',help='Run the eleven races without native worker cuts')
 scope.add_argument('--include-cuts',action='store_true',help='Also end owned test workers at the two commit boundaries')
 args=p.parse_args()
 if not re.fullmatch('[A-Z][A-Z0-9_]{0,9}',args.jobq):p.error('Explicit canonical owned test queue required')
 phases=['BEGIN'] if args.races_only else ['BEGIN','BEFORE','AFTER']
 report={'result':'FAIL','contract':RACE_CONTRACT if args.races_only else CONTRACT,'commands':[],'races':[],'cuts':[],'checks':[],
         'scope':'Instrumented exact business source, current UID only; no in-flight COMMIT, runtime kill at COMMIT, powerloss, full/multiUID acceptance',
         'automatic_retries':False,'explicit_business_retries':False,'jobq':args.jobq,'submitted':[],'steps':[]}
 if args.races_only:
  report['scope']='Instrumented business races with two workers under one UID. No worker control or COMMIT interruption.'
 session=None
 with args.evidence.open('x') as evidence:
  def checkpoint():
   evidence.seek(0);json.dump(report,evidence,indent=2);evidence.truncate();evidence.flush()
  checkpoint()
  def check(label,value):
   report['checks'].append({'label':label,'pass':bool(value)})
   print(('PASS ' if value else 'FAIL ')+label,flush=True)
   checkpoint()
   if not value:raise AssertionError(label)
  def call(command,*arguments,client=None):
   if args.races_only and command in ('ENDJOB','HLDJOB','RLSJOB'):
    raise ValueError('Worker control is not part of the race exercise')
   client=session if client is None else client
   response=client.call(command,*arguments,structured=True)
   report['commands'].append({'command':command,'arguments':arguments,'response':response})
   return response
  def rows(sql,client=None):return call('STRSQL',sql,client=client)['tables'][0]['rows']
  def job(number):
   t=call('WRKJOB',f'JOB({number})')['tables'][0]
   if len(t['rows'])!=1:raise ValueError('Ambiguous submitted job')
   result=dict(zip(t['columns'],t['rows'][0]))
   if result['NUMBER']!=number:raise ValueError('Wrong durable job identity')
   return result
  def object_id(name):return call('DSPOBJD',f'OBJ({name})')['tables'][0]['rows'][0][11]
  def snapshot():
   result={k:rows(sql) for k,sql in QUERIES.items()}
   result['ids']={n:object_id('ORDAPP/'+n) for n in OBJECTS}
   return result
  def count(name):
   t=call('DSPDTAQ',f'DTAQ(ORDPROBE/{name})')['tables'][0]
   return int(dict(zip(t['columns'],t['rows'][0]))['COUNT'])
  def wait(predicate,label,seconds):
   until=time.monotonic()+seconds
   while time.monotonic()<until:
    value=predicate()
    if value:return value
    time.sleep(.03)
   raise TimeoutError(label+'; inspect retained jobs, no resubmit or foreign cancellation')
  def terminal(numbers):
   result=wait(lambda:([job(n) for n in numbers] if all(job(n)['STATE'] in END_STATES for n in numbers) else None),'worker terminal state',30)
   return result,{n:call('DSPJOBLOG',f'JOB({n})')['message'] for n in numbers}
  def normal(operation):
   before=snapshot()
   call('CALL',f"PGM(ORDAPP/{PROGRAM[operation['kind']]})",params(operation) if operation['kind']!='REC' else params({'kind':'END','args':operation['args']}))
   after=snapshot()
   check('normal fixture operation matches independent business oracle',after==apply(before,operation))
   report['steps'].append({'kind':'fixture','op':operation,'before':before,'after':after})
  def submit(operation,phase):
   if count('READY') or count('GO'):raise ValueError('Gate queues not empty; no adoption')
   program=STEM[SOURCE[operation['kind']]]+phase
   response=call('SBMJOB',f'CMD(CALL PGM(ORDPROBE/{program}) {params(operation)})','JOB(OAPROBE)',f'JOBQ({args.jobq})')
   number=response['message'].split()[1]
   if not number.isascii() or not number.isdecimal() or str(int(number))!=number or int(number)<=0:raise ValueError('Uncertain submission; inspect response, do not retry')
   if number in submitted:raise ValueError('Duplicate submission identity')
   submitted.append(number);report['submitted'].append(number);checkpoint()
   return number
  def queue_event(stage):
   return event(call('RCVDTAQ','DTAQ(ORDPROBE/READY)')['message'],stage,uid)
  def before_locks(pid):
   if not isinstance(pid,str) or not re.fullmatch('[1-9][0-9]{0,9}',pid):
    raise ValueError('Invalid native worker PID')
   return rows("SELECT l.classid::text,l.objid::text,l.pid::text,l.database::text,a.usename "
               "FROM pg_locks l JOIN pg_stat_activity a ON l.pid=a.pid AND a.datid=l.database "
               "WHERE l.locktype='advisory' AND l.objsubid=2 AND l.mode='ExclusiveLock' AND l.granted "
               "AND a.datname=current_database() "
               f"AND l.classid={pid}::oid AND l.objid={uid}::oid")
  def before_ready(number):
   active=job(number)
   if active['STATE'] in END_STATES:raise ValueError('Worker ended before the transaction marker')
   if active['STATE']!='Running' or active['PROCESS_OBSERVATION']!='CURRENT':return None
   locks=before_locks(active['PID'])
   if not locks:return None
   return active,locks,before_event(active,locks,uid)
  def xid(backend):
   return int(rows("SELECT count(*)::text FROM pg_locks WHERE pid="+backend+" AND locktype='transactionid' AND mode='ExclusiveLock' AND granted")[0][0])
  try:
   repo=Path(__file__).resolve().parents[2]
   sources=source_manifest(repo,args.candidate)
   manifest=json.loads(args.candidate_manifest.read_text())
   check('same source candidate and artifact manifest',manifest['commit']==args.candidate)
   report['candidate']={'commit':args.candidate,'files':artifacts(manifest),
                        'business_sources':{n:d['sha256'] for n,d in sources.items()}}
   report['instrumented_sources']={STEM[n]+phase:hashlib.sha256(instrument(d['source'],phase).encode()).hexdigest() for n,d in sources.items() for phase in phases}
   session=Session(args.runtime_socket);uid=session.info['uid']
   report['runtime_peer']=runtime_peer(session.socket)
   submitted=[]
   if args.verify_restart:
    prior=json.loads(args.verify_restart.read_text())
    check('candidate, instrumentation and identity unchanged',prior['candidate']==report['candidate'] and prior['instrumented_sources']==report['instrumented_sources'])
    report['probe_objects']={n:object_id('ORDPROBE/'+n) for n in prior['probe_objects']}
    check('probe catalog preserved',report['probe_objects']==prior['probe_objects'])
    report['snapshot']=snapshot()
    numbers=[j['NUMBER'] for j in prior['jobs']]
    jobs=[job(n) for n in numbers];logs={n:call('DSPJOBLOG',f'JOB({n})')['message'] for n in numbers}
    reopened(prior,report['runtime_peer'],report['snapshot'],jobs,logs,races_only=args.races_only)
    report['peer_history']=prior['peer_history']+[report['runtime_peer']]
    report['steps']=prior['steps'];report['initial_snapshot']=prior['initial_snapshot']
    report.update(races=prior['races'],cuts=prior['cuts'],jobs=[durable(j) for j in jobs],job_logs=logs)
    check('new runtime peer preserves exact business/IDs and all durable results/context/logs without retries',True)
   else:
    baseline=snapshot();report['initial_snapshot']=baseline
    report['peer_history']=[report['runtime_peer']]
    check('reserved J fixture prefix unused',not any(r[0].startswith('J') for k in QUERIES for r in baseline[k]))
    call('CRTLIB','LIB(ORDPROBE)',"TEXT('Reference application probes; test only')")
    call('CRTSRCPF','FILE(ORDPROBE/SOURCES)')
    for name,size in [('READY',128),('GO',1)]:
     call('CRTDTAQ',f'DTAQ(ORDPROBE/{name})',f'MAXLEN({size})','MAXENTRIES(2)',f'MAXBYTES({size*2})')
    for name,data in sources.items():
     for phase in phases:
      member=STEM[name]+phase
      call('ADDPFM','FILE(ORDPROBE/SOURCES)',f'MBR({member})','SRCTYPE(C)')
      revision=call('L400SRC','OP(READ)','FILE(ORDPROBE/SOURCES)',f'MBR({member})')['tables'][0]['rows'][0][1]
      content=instrument(data['source'],phase)
      call('L400SRC','OP(WRITE)','FILE(ORDPROBE/SOURCES)',f'MBR({member})',f'REVISION({revision})',"CONTENT('"+content.replace("'","''")+"')")
      call('CRTPGM',f'PGM(ORDPROBE/{member})','SRCFILE(ORDPROBE/SOURCES)',f'SRCMBR({member})')
    report['probe_objects']={n:object_id('ORDPROBE/'+n) for n in ['SOURCES','READY','GO',*report['instrumented_sources']]}
    normal(op('MAS','C','JC1',0,'Probe customer','Y','0.00'))
    for sku,qty in [('JSA',100),('JLOW',1)]:
     normal(op('MAS','A',sku,0,'Probe article','Y','1.25'))
     normal(op('REC','JSEED'+sku,sku,qty))
    cases=race_plan()
    for label,operations,setup,both,failures in cases:
     for operation in setup:normal(operation)
     record={'label':label,'ops':operations,'before':snapshot(),'both_complete':both,'allowed_failures':failures}
     report['races'].append(record);blocker=None
     try:
      # Submission two shares the gate queues. Neither worker is released until
      # both live identities/backends are observed; no queue/limit reconfiguration.
      numbers=[submit(operations[0],'BEGIN')];record['numbers']=numbers
      response=call('SBMJOB',f'CMD(CALL PGM(ORDPROBE/{STEM[SOURCE[operations[1]["kind"]]]}BEGIN) {params(operations[1])})','JOB(OAPROBE)',f'JOBQ({args.jobq})')
      number=response['message'].split()[1]
      if not number.isascii() or not number.isdecimal() or str(int(number))!=number or int(number)<=0:raise ValueError('Uncertain second submission')
      if number in submitted:raise ValueError('Duplicate second submission identity')
      numbers.append(number);submitted.append(number);report['submitted'].append(number);checkpoint()
      record['startup_samples']=[]
      record['startup_result']=observe_startup(numbers,uid,job,lambda:count('READY'),
          record['startup_samples'],clock=time.monotonic,pause=time.sleep)
      ready=record['startup_result']['ready']
      if not ready:
       record['startup_failure_logs']={}
       for number in numbers:
        try:record['startup_failure_logs'][number]=call('DSPJOBLOG',f'JOB({number})')['message']
        except Exception as error:record.setdefault('startup_log_errors',{})[number]=repr(error)
       for command,arguments in [('WRKJOBQ',[f'JOBQ({args.jobq})']),('WRKACTJOB',[])]:
        try:record.setdefault('startup_dispatch_diagnostics',{})[command]=call(command,*arguments)
        except Exception as error:record.setdefault('startup_dispatch_errors',{})[command]=repr(error)
       checkpoint()
       raise TimeoutError('two current native gate workers; states/logs captured, no resubmit or cancellation')
      record['events']=[queue_event('BEGIN'),queue_event('BEGIN')]
      active=[job(n) for n in numbers]
      identities={e['native']:e for e in record['events']}
      for j in active:live(j,identities[j['PID']],uid)
      blocker=Session(args.runtime_socket);call('STRCMTCTL',client=blocker)
      record['blocker']=rows('SELECT pg_backend_pid()::text',client=blocker)[0][0]
      if label=='customer':lock="SELECT cid FROM ordapp.customer WHERE cid='JC1' FOR UPDATE"
      elif label=='article':lock="SELECT sku FROM ordapp.articles WHERE sku='JSA' FOR UPDATE"
      else:lock="SELECT sku FROM ordapp.stock WHERE sku='"+('JLOW' if label=='scarcity' else 'JSA')+"' FOR UPDATE"
      rows(lock,client=blocker)
      for _ in range(2):call('SNDDTAQ','DTAQ(ORDPROBE/GO)','MSG(G)')
      pids=[e['backend'] for e in record['events']];started=None;until=time.monotonic()+12
      while time.monotonic()<until:
       observed=rows("SELECT p::text,array_to_string(pg_blocking_pids(p),',') FROM unnest(ARRAY["+','.join(pids)+"]) p ORDER BY p")
       jobs=[job(n) for n in numbers];record['last_blocked']=observed
       if any(r[1] for r in observed) and started is None:started=time.monotonic()
       if blocked_workers(observed,pids,record['blocker']) and concurrent_overlap(jobs,uid):
        record.update(blocked=observed,overlap=jobs);break
       if started is not None and time.monotonic()-started>=1.5:break
       if any(j['STATE'] in END_STATES for j in jobs):break
       time.sleep(.03)
      call('ROLLBACK',client=blocker);blocker.close();blocker=None
      record['terminal'],record['logs']=terminal(numbers);record['after']=snapshot()
      check('both gate releases consumed exactly once',count('GO')==0)
      race_effect(record,uid);record['result']='PASS'
      report['steps'].append({'kind':'race','index':len(report['races'])-1});checkpoint()
     finally:
      if blocker is not None:blocker.close()
    for phase in phases[1:]:
     tag='JB' if phase=='BEFORE' else 'JA'
     normal(op('PUT',tag+'EDIT','JC1',0,'JSA:2'))
     normal(op('PUT',tag+'CAN','JC1',0,'JSA:2'))
     normal(op('PUT',tag+'CLO','JC1',0,'JSA:2'))
     for label,operation in cut_plan(snapshot(),phase).items():
      record={'label':label,'phase':phase,'op':operation,'before':snapshot()};report['cuts'].append(record)
      number=submit(operation,phase);record['number']=number
      if phase=='BEFORE':
       record['active'],record['before_lock'],record['event']=wait(lambda:before_ready(number),'known BEFORE transaction marker',8)
       gate_observed=time.monotonic()
      else:
       wait(lambda:count('READY')==1,'known AFTER boundary',8)
       gate_observed=time.monotonic()
       record['event']=queue_event(phase);record['active']=job(number)
      live(record['active'],record['event'],uid)
      record['xid_at_gate']=xid(record['event']['backend'])
      # Only this just-observed, authenticated, submitted worker may be ended.
      # No host signal, service restart, foreign PID or stale job lookup.
      record['control_identity']=job(number)
      live(record['control_identity'],record['event'],uid)
      same_worker(record['active'],record['control_identity'])
      record['control_acknowledged']=False
      call('ENDJOB',f'JOB({number})','OPTION(*IMMED)')
      record['control_acknowledged']=True
      record['observed_event_to_control_seconds']=time.monotonic()-gate_observed
      checkpoint()
      jobs,logs=terminal([number]);record['terminal']=jobs[0];record['log']=logs[number]
      record['xid_after']=xid(record['event']['backend']);record['after']=snapshot()
      if phase=='BEFORE':record['before_lock_after']=before_locks(record['event']['native'])
      cut_effect(record,uid);record['result']='PASS'
      report['steps'].append({'kind':'cut','index':len(report['cuts'])-1})
      check('cut leaves both owned gate queues empty',count('READY')==0 and count('GO')==0)
    report['snapshot']=snapshot()
    jobs=[job(n) for n in submitted];report['jobs']=[durable(j) for j in jobs]
    report['job_logs']={n:call('DSPJOBLOG',f'JOB({n})')['message'] for n in submitted}
    if args.races_only:
     check('eleven races and 22 distinct jobs without worker control',
           len(report['races'])==11 and len(set(submitted))==22 and not report['cuts'])
    else:
     check('all selected races and COMMIT boundaries covered',len(report['races'])==11 and len(report['cuts'])==18)
   report['result']='PASS'
  except Exception as error:report['error']=repr(error)
  finally:
   if session is not None:session.close()
   checkpoint()
 if report['result']!='PASS':raise SystemExit(report.get('error','FAIL'))

if __name__=='__main__':main()
