#!/usr/bin/env python3
"""Bounded kernel fixture: no privileged mode, host cgroup mounts or host changes."""
import argparse,json,subprocess,uuid
from pathlib import Path
from runtime_binary_fixture import stage_executables
IMAGE="ubuntu@sha256:3595d7fc4286a33fad0fd853a4063e654287a9c3787437d7937c94ca3f7a804e"
def main():
    p=argparse.ArgumentParser(description=__doc__);p.add_argument("--bin-dir",type=Path,default=Path("target/debug"));p.add_argument("--evidence",type=Path,required=True);a=p.parse_args()
    owner,staged=stage_executables([a.bin_dir/"examples/cgroup_isolation_probe"]);name="linux400-cgroup-"+uuid.uuid4().hex[:12]
    result={"scope":"Ephemeral Docker constraints only; no L400 runtime delegation/full gate or host configuration changes","result":"failed","checks":[]}
    try:
        command=["docker","run","--pull=never","--name",name,"--network=none","--read-only","--cap-drop=ALL","--security-opt=no-new-privileges","--cgroupns=private","--user","65534:65534","--memory=128m","--memory-swap=128m","--cpus=0.5","--pids-limit=32","--tmpfs","/tmp:rw,nosuid,nodev,size=8m","--volume",str(staged["cgroup_isolation_probe"])+":/opt/probe:ro","--entrypoint","/opt/probe",IMAGE,"--synthetic-fixture"]
        run=subprocess.run(command,capture_output=True,text=True,timeout=45)
        result.update({"stdout":run.stdout,"stderr":run.stderr,"returncode":run.returncode})
        if run.returncode:
            # A missing kernel feature is a reported blocker, never a fake pass.
            raise RuntimeError("Kernel fixture unavailable/failed; see recorded stdout/stderr; no privileged retry")
        data=json.loads(run.stdout.strip());assert data["result"]=="passed";result.update(data)
        print("PASS kernel isolation:",len(data["checks"]),"checks")
    finally:
        subprocess.run(["docker","rm","-f",name],capture_output=True,text=True,timeout=30)
        owner.cleanup();a.evidence.parent.mkdir(parents=True,exist_ok=True);a.evidence.write_text(json.dumps(result,indent=2)+"\n")
if __name__=="__main__":main()
