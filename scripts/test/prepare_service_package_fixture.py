#!/usr/bin/env python3
"""Build the known project C fixture with c400c; never load catalog/foreign code."""
import argparse, hashlib, json, os, pathlib, platform, struct, subprocess, sys
p=argparse.ArgumentParser();p.add_argument('--c400c',type=pathlib.Path,required=True);p.add_argument('--directory',type=pathlib.Path,required=True);p.add_argument('--target-env',choices=['gnu','musl'],required=True);a=p.parse_args()
repo=pathlib.Path(__file__).resolve().parents[2];source=repo/'libl400/src/service/activation/binder/c/fixture.c';a.directory.mkdir(mode=0o700,parents=False,exist_ok=False)
scalar={'kind':'int16'}
exports=[{'name':'POST','native_symbol':'fixture_post_v1','semantic_version':1,'parameters':[{'name':'DELTA','mode':'value','scalar':scalar},{'name':'NOTE','mode':'copy_in_out','scalar':{'kind':'character','length':8}},{'name':'RECEIPT','mode':'copy_out','scalar':scalar}],'result':scalar,'context':'none'},{'name':'READ','native_symbol':'fixture_read_v1','semantic_version':1,'parameters':[],'result':scalar,'context':'none'}]
descriptor={'descriptor_version':1,'abi':'l400-service-text-static-v1','provider':'CCOUNTER','producer':'c400c-service1','target':{'operating_system':'linux','architecture':{'arm64':'aarch64'}.get(platform.machine(),platform.machine()),'endian':sys.byteorder,'pointer_bits':struct.calcsize('P')*8,'environment':a.target_env},'exports':exports}
config=a.directory/'descriptor.json';config.write_text(json.dumps(descriptor));package=a.directory/'fixture.srvpkg';env=os.environ.copy();env['L400_TOOLCHAIN_ARTIFACT_ONLY']='1'
command=[str(a.c400c),'--srvpgm','--service-descriptor',str(config),'--input',str(source),'--output',str(package),'-I',str(repo/'libl400/include'),'-I',str(source.parent)]
r=subprocess.run(command,env=env,capture_output=True);(a.directory/'compiler.stdout').write_bytes(r.stdout);(a.directory/'compiler.stderr').write_bytes(r.stderr)
if r.returncode:raise SystemExit(r.stderr.decode(errors='replace'))
data=package.read_bytes();assert data[:12]==b'L400SERVICE1';n=struct.unpack('<I',data[12:16])[0];header=json.loads(data[16:16+n]);payload=data[16+n:];assert header['descriptor']==descriptor and hashlib.sha256(payload).hexdigest()==header['payload_sha256'];assert payload[:9]==b'L400SRVC1';n=struct.unpack('<I',payload[9:13])[0];recipe=json.loads(payload[13:13+n]);module=payload[13+n:];assert recipe['version']==1 and recipe['source_sha256']==hashlib.sha256(source.read_bytes()).hexdigest() and recipe['module_sha256']==hashlib.sha256(module).hexdigest();assert module[:7]==b'\x7fELF\x02\x01\x01' and struct.unpack('<H',module[16:18])[0]==1
output=a.directory/'fixture.o';output.write_bytes(module)
manifest={'source':str(source),'source_sha256':recipe['source_sha256'],'module':str(output),'module_sha256':recipe['module_sha256'],'package':str(package),'package_sha256':hashlib.sha256(data).hexdigest(),'c400c':str(a.c400c),'c400c_sha256':hashlib.sha256(a.c400c.read_bytes()).hexdigest(),'command':command,'catalog_module_execution':False}
(a.directory/'manifest.json').write_text(json.dumps(manifest,indent=2)+'\n');print(json.dumps(manifest,indent=2))
