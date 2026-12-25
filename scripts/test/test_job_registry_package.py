#!/usr/bin/env python3
"""Real candidate-package CLI on own finite fixtures; no installed runtime/recovery."""
from pathlib import Path
import argparse, hashlib, json, os, stat, subprocess, tempfile
p=argparse.ArgumentParser(description=__doc__)
p.add_argument('--binary',type=Path,required=True)
p.add_argument('--evidence',type=Path,required=True)
a=p.parse_args();a.evidence.mkdir(parents=True,exist_ok=False)
binary=a.binary.resolve();source=json.loads((Path(__file__).resolve().parents[2]/'libl400/tests/fixtures/job-registry-cohort.json').read_text());cases=[]
def run(label,args,data=None,ok=True):
    payload=b'' if data is None else json.dumps(data).encode()
    r=subprocess.run([str(binary),*map(str,args)],input=payload,stdout=subprocess.PIPE,stderr=subprocess.PIPE,timeout=15)
    cases.append(dict(label=label,args=list(map(str,args)),rc=r.returncode,input_sha256=hashlib.sha256(payload).hexdigest(),stdout_sha256=hashlib.sha256(r.stdout).hexdigest(),stderr=r.stderr.decode()))
    assert (r.returncode==0) if ok else (r.returncode==2 and not r.stdout),(label,r.returncode,r.stdout,r.stderr)
    return json.loads(r.stdout) if ok else None

def files(root):
    return {str(p.relative_to(root)):hashlib.sha256(p.read_bytes()).hexdigest() for p in root.rglob('*') if p.is_file()}
with tempfile.TemporaryDirectory(prefix='cohort17-cli-') as tmp:
    root=Path(tmp)/'candidate package'
    first=run('provision-new',['--package-new',root],source)
    choice=first['selection'];assert choice['revision']==1
    candidate=first['candidate'];assert json.loads(candidate['scheduler'])['version']==17
    assert candidate['directory']==source['directory']
    for name in ['scheduler','sessions','pools']:
        assert candidate['output_sha256'][name]==hashlib.sha256(candidate[name].encode()).hexdigest()
    assert run('inspect-successful-selection',['--package-inspect',root])==first
    old=files(root/choice['generation']);assert len(old)==4
    changed=json.loads(json.dumps(source));state=json.loads(changed['scheduler']);state['queues']['WORK']['max_active']=3;changed['scheduler']=json.dumps(state)
    second=run('replace-reviewed-selection',['--package-replace',root,choice['revision'],choice['generation']],changed)
    assert second['selection']['revision']==2 and second['selection']['generation']!=choice['generation']
    assert json.loads(second['candidate']['scheduler'])['queues']['QSYS/WORK']['max_active']==3
    assert files(root/choice['generation'])==old
    assert run('inspect-second-success',['--package-inspect',root])==second
    before=files(root)
    run('stale-reviewed-selection',['--package-replace',root,choice['revision'],choice['generation']],source,False)
    assert files(root)==before
    run('existing-root-not-overwritten',['--package-new',root],source,False);assert files(root)==before
    bad=json.loads(json.dumps(source));bad['sessions']='{}';new=Path(tmp)/'must-not-exist'
    run('invalid-input-before-create',['--package-new',new],bad,False);assert not new.exists()
    unrelated=Path(tmp)/'unrelated';unrelated.mkdir(mode=0o700)
    (unrelated/'state.json').write_bytes(b'own synthetic installed-style fixture')
    run('unmarked-root',['--package-inspect',unrelated],ok=False);assert not (unrelated/'.cohort.lock').exists()
    fd=os.open(unrelated/'package.json',os.O_WRONLY|os.O_CREAT|os.O_EXCL,0o600)
    with os.fdopen(fd,'w') as f:json.dump(dict(version=1,kind='L400_COHORT17_CANDIDATE'),f)
    run('marker-does-not-adopt-live-style-files',['--package-inspect',unrelated],ok=False);assert not (unrelated/'.cohort.lock').exists()
    run('no-activation-mode',['--activate',root],source,False)
    assert files(root)==before
    assert not (root/'state.json').exists() and not (root/'sessions.json').exists() and not (root/'pools').exists()
    for path in root.rglob('*'):
        assert not path.is_symlink()
        assert stat.S_IMODE(path.stat().st_mode)&0o077==0
    # Separate own package: one corrupt read fails; no reopen/recovery after it.
    broken=Path(tmp)/'corrupt';fresh=run('independent-corruption-fixture',['--package-new',broken],source)
    doc=broken/fresh['selection']['generation']/'pools.json'
    with doc.open('ab') as f:f.write(b' ')
    run('corrupt-selected-generation',['--package-inspect',broken],ok=False)
    (a.evidence/'selected-first.json').write_text(json.dumps(first,indent=2)+'\n')
    (a.evidence/'selected-second.json').write_text(json.dumps(second,indent=2)+'\n')
(a.evidence/'cli-verified.json').write_text(json.dumps(dict(PASS=len(cases),binary=str(binary),binary_sha256=hashlib.sha256(binary.read_bytes()).hexdigest(),cases=cases,scope='Private own candidate artifact stores only; no installed root/runtime/journal/recovery or stored commands executed'),indent=2)+'\n')
print(json.dumps(dict(PASS=len(cases),scope='actual candidate package CLI, synthetic cohort data')))
