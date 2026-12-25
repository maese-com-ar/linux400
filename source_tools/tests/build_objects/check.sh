#!/usr/bin/env bash
set -euo pipefail
project_root=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/../../.." && pwd)
cd -- "$project_root"
: "${CARGO_TARGET_DIR:?Set an own absolute fresh target directory}"
[[ "$CARGO_TARGET_DIR" = /* ]] || exit 2
# Existing independent producer; compile/source observations only, no runtime.
bash source_tools/tests/source_objects/check.sh
cargo build --locked --offline --manifest-path source_tools/Cargo.toml --bin build-references
python3 -B - "$CARGO_TARGET_DIR" <<'PY'
import hashlib,json,pathlib,subprocess,sys
root=pathlib.Path.cwd();target=pathlib.Path(sys.argv[1]);fixture=target/'source-prototypes-fixture'
from scripts.test.rpg_object_inputs import artifact
observed=json.loads((fixture/'source-reference-summary.json').read_text())
module=artifact(target,observed['generated_rpg_source'])
assert module.name=='records.rs' and hashlib.sha256(module.read_bytes()).hexdigest()==observed['generated_rpg_source_sha256']
for name in ['RPG.o','COBOL.o','BRIDGE.o']:
 assert hashlib.sha256((fixture/name).read_bytes()).hexdigest()==observed['object_sha256'][name]
subprocess.run(['cargo','run','--locked','--offline','--manifest-path','source_tools/Cargo.toml','--example','build_navigation_preview','--',str(fixture),str(module)],check=True)
# Trusted, task-created recipe from the example's explicit producer inputs, not a
# product manifest reader. Validate the full exact set before passing CLI args.
recipe=[line.split('\t') for line in (fixture/'explicit-current-files.args').read_text().splitlines()]
expected={'RPG':root/'rpg_frontend/examples/line_amount.rpgle','COBOL':root/'rpg_frontend/native_example/tests/cobol/caller.cob','BRIDGE':root/'rpg_frontend/native_example/tests/record_bridge.c','DSP':fixture/'orddsp.format-file','PRT':fixture/'ordprt.format-file','CONTRACT':fixture/'ordline.rpg-record-build','RPG_API':root/'rpg_frontend/include/l400_rpg_v1.h','FORMAT_API':root/'format_bindings/include/l400_format_v1.h','HEADER':fixture/'ordline_records.h','CGEN':fixture/'caller.c','CHDR':fixture/'caller.c.h','CLHDR':fixture/'caller.c.l.h','ITEM':fixture/'item_storage.cpy','DETAIL':fixture/'detail_storage.cpy','MODULE':module}
for name,stem,ext in [('OBJ_COBOL','COBOL','o'),('OBJ_C','BRIDGE','o'),('OBJ_RPG','RPG','o'),('AUX_COBOL','COBOL','aux'),('CI_COBOL','COBOL','ci'),('AUX_C','BRIDGE','aux'),('CI_C','BRIDGE','ci')]:expected[name]=fixture/(stem+'.'+ext)
assert len(recipe)==len(expected) and {name:pathlib.Path(path) for name,path in recipe}==expected
exe=str(target/'debug/build-references');receipt=str(fixture/'ordline.build-references')
def args(mapping):return ['--receipt',receipt]+[v for name,path in mapping.items() for v in ['--file',name,str(path)]]
current=args(expected)
verify=subprocess.run([exe,'verify',*current],check=True,capture_output=True,text=True);(fixture/'verified-build-cli.log').write_text(verify.stdout)
# Independent digest/length verification against the explicit producer file map.
manifest=(fixture/'ordline.build-references').read_bytes()
records={p[2]:(int(p[3]),p[4]) for line in manifest.decode().splitlines() if (p:=line.split(' '))[0]=='FILE'}
assert set(records)==set(expected)
for id,path in expected.items():
 data=path.read_bytes();assert records[id]==(len(data),hashlib.sha256(data).hexdigest())
assert hashlib.sha256(manifest).hexdigest()==verify.stdout.split()[2]
listing=subprocess.run([exe,'list',*current],check=True,capture_output=True,text=True);(fixture/'build-references.tsv').write_text(listing.stdout)
rows=[line.split('\t') for line in listing.stdout.splitlines() if line.startswith('ROW\t')]
header=next(row for row in rows if row[3]=='Call' and row[4]=='ordline_invoke' and row[8]=='Ready')
locate=subprocess.run([exe,'locate',*current,'--row',header[1]],check=True,capture_output=True,text=True);(fixture/'build-locate.tsv').write_text(locate.stdout)
assert locate.stdout.startswith('LOCATE\tHEADER\t');parts=locate.stdout.strip().split('\t');line=int(parts[4]);column=int(parts[5]);assert (fixture/'ordline_records.h').read_text().splitlines()[line-1][column-1:].startswith('ordline_invoke')
# A few bytes suffice to test changed-artifact/dependency rejection; no object copy.
negative=fixture/'negative-current.bin'
if negative.exists():assert negative.is_file() and not negative.is_symlink() and negative.read_bytes()==b'changed'
else:
 with negative.open('xb') as out:out.write(b'changed')
failures=[]
for id in ['OBJ_RPG','CONTRACT']:
 changed=dict(expected);changed[id]=negative;r=subprocess.run([exe,'locate',*args(changed),'--row',header[1]],capture_output=True,text=True);assert r.returncode!=0 and r.stdout=='' and id in r.stderr;failures.append({'case':id,'exit':r.returncode,'stderr':r.stderr})
missing=dict(expected);del missing['RPG'];r=subprocess.run([exe,'verify',*args(missing)],capture_output=True,text=True);assert r.returncode!=0 and not r.stdout;failures.append({'case':'missing input','exit':r.returncode,'stderr':r.stderr})
unmapped=next(row for row in rows if row[8]=='Unmapped');r=subprocess.run([exe,'locate',*current,'--row',unmapped[1]],capture_output=True,text=True);assert r.returncode!=0 and not r.stdout;failures.append({'case':'unmapped compiler path','exit':r.returncode,'stderr':r.stderr})
(fixture/'negative-build-cli.json').write_text(json.dumps(failures,indent=2)+'\n')
summary={'scope':'explicit byte association + sealed multifile navigation; no compiler causality/installed authority or runtime acceptance','independent_Python_hashlib_verification':True,'files_verified':len(expected),'receipt_bytes':(fixture/'ordline.build-references').stat().st_size,'build_revision':verify.stdout.split()[2],'reference_rows':len(rows),'ready':sum(row[8]=='Ready' for row in rows),'unmapped':sum(row[8]=='Unmapped' for row in rows),'invalid_positions':sum(row[8]=='InvalidPosition' for row in rows),'actual_header_target':{'file':'HEADER','line':line,'column':column},'negative_cases':[x['case'] for x in failures],'RecordBuild_source_schema_header_emitted_module_equality':True,'headless_Frame':True,'runtime_execution':False,'system_dependency_closure':'not claimed; declared project input/output set only'}
(fixture/'build-navigation-summary.json').write_text(json.dumps(summary,indent=2)+'\n')
print('PASS real build receipt CLI verify/list/locate;22declared inputs/outputs; header target and cross-file Frame; changed output/dependency/missing input/unmapped compiler path rejected without partial stdout; no runtime')
PY
