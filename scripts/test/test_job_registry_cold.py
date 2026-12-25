#!/usr/bin/env python3
from pathlib import Path
import subprocess,json,hashlib,argparse,tempfile
parser=argparse.ArgumentParser(description="Actual offline registry CLI over reviewed synthetic documents; never opens a Scheduler or runs embedded commands")
parser.add_argument('--binary',required=True,type=Path)
parser.add_argument('--input',type=Path,default=Path(__file__).resolve().parents[2]/'libl400/tests/fixtures/job-registry-cohort.json')
parser.add_argument('--evidence',required=True,type=Path)
args=parser.parse_args();O=args.evidence;O.mkdir(parents=True,exist_ok=False)
binary=args.binary.resolve();source=json.loads(args.input.read_text());cases=[]
working=tempfile.TemporaryDirectory(prefix="l400-registry-cli-")
def run(label,args,payload):
 p=subprocess.run([str(binary),*args],input=payload,stdout=subprocess.PIPE,stderr=subprocess.PIPE,timeout=15,cwd=working.name)
 cases.append({'label':label,'args':args,'input_sha256':hashlib.sha256(payload).hexdigest(),'rc':p.returncode,'stdout_sha256':hashlib.sha256(p.stdout).hexdigest(),'stderr':p.stderr.decode()})
 return p
p=run('legacy-cohort',['--cold-candidate'],json.dumps(source).encode());assert p.returncode==0,p.stderr
out=json.loads(p.stdout);assert out['candidate_version']==1
scheduler=json.loads(out['scheduler']);sessions=json.loads(out['sessions']);pools=json.loads(out['pools'])
assert scheduler['version']==17 and sessions['bindings'][0]['queue']=='QSYS/WORK'
assert pools['routes'][0]['binding']==scheduler['catalog_queues']['QSYS/WORK']
assert pools['members'][0]['binding']==scheduler['jobs']['3']['binding']
for field in ['scheduler','sessions','pools']:
 assert out['input_sha256'][field]==hashlib.sha256(source[field].encode()).hexdigest()
 assert out['output_sha256'][field]==hashlib.sha256(out[field].encode()).hexdigest()
(O/'cohort-cli-candidate.json').write_bytes(p.stdout)
qualified={field:out[field] for field in ['directory','scheduler','sessions','pools']}
p=run('qualified-idempotent',['--cold-candidate'],json.dumps(qualified).encode());assert p.returncode==0,p.stderr
again=json.loads(p.stdout)
for field in ['scheduler','sessions','pools']:assert again[field]==out[field]
for label in ['queue-mismatch','replacement-id','changed-context','wrong-directory','unknown-field','missing-sidecar','duplicate-json','unsupported-version','bad-args','duplicate-envelope']:
 bad=json.loads(json.dumps(source));args=['--cold-candidate']
 if label=='queue-mismatch':
  v=json.loads(bad['sessions']);v['bindings'][0]['queue']='OTHER';bad['sessions']=json.dumps(v)
 elif label=='replacement-id':
  v=json.loads(bad['pools']);v['routes'][0]['binding']['queue_id']='replacement';bad['pools']=json.dumps(v)
 elif label=='changed-context':
  v=json.loads(bad['pools']);v['members'][0]['context']['uid']=111;bad['pools']=json.dumps(v)
 elif label=='wrong-directory':bad['directory']['inode']+=1
 elif label=='unknown-field':bad['unknown']=True
 elif label=='missing-sidecar':del bad['pools']
 elif label=='duplicate-json':bad['pools']=bad['pools'].replace('{','{"version":1,',1)
 elif label=='unsupported-version':
  v=json.loads(bad['scheduler']);v['version']=99;bad['scheduler']=json.dumps(v)
 elif label=='bad-args':args=['--activate']
 payload=json.dumps(bad).encode()
 if label=='duplicate-envelope':payload=payload.replace(b'{',b'{"sessions":"{}",',1)
 p=run(label,args,payload);assert p.returncode==2 and not p.stdout,(label,p.returncode,p.stdout,p.stderr)
p=run('help',['--help'],b'');assert p.returncode==0 and b'offline candidate' in p.stdout
assert not list(Path(working.name).iterdir()), "CLI wrote files in its private working directory"
working.cleanup()
(O/'cli-verified.json').write_text(json.dumps({'binary':str(binary),'binary_sha256':hashlib.sha256(binary.read_bytes()).hexdigest(),'PASS':len(cases),'cases':cases,'scope':'actual CLI and typed codecs, synthetic documents only; no files/schedulers opened by CLI'},indent=2)+'\n')
print(json.dumps({'PASS':len(cases),'scope':'actual CLI, synthetic cohort data only'}))
