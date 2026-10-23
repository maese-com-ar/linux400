#!/usr/bin/env bash
set -euo pipefail
project_root=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/../../.." && pwd)
cd -- "$project_root"
: "${CARGO_TARGET_DIR:?Set an own absolute target directory}"
[[ "$CARGO_TARGET_DIR" = /* ]] || exit 2
fixture_dir="$CARGO_TARGET_DIR/source-prototypes-fixture"
[[ ! -e "$fixture_dir" ]] || { echo "Fixture already exists; inspect the previous result before repeating" >&2; exit 2; }
# Reuse the existing typed source/build/record contracts; prepare does not run a job.
cargo run --locked --offline --manifest-path rpg_frontend/native_example/Cargo.toml --example cobol_records -- prepare "$fixture_dir"
cargo build --locked --offline --manifest-path source_tools/Cargo.toml --bin native-xref
(cd -- "$fixture_dir"; "${L400_COBOL_COMPILER:-cobc}" -free -C -g -I "$fixture_dir" "$project_root/rpg_frontend/native_example/tests/cobol/caller.cob" -o "$fixture_dir/caller.c")
python3 - "$CARGO_TARGET_DIR" "$fixture_dir" "${L400_COBOL_INCLUDE:-/usr/include}" <<'PY'
import hashlib,json,os,pathlib,subprocess,sys
root=pathlib.Path.cwd();target=pathlib.Path(sys.argv[1]);fixture=pathlib.Path(sys.argv[2]);include=sys.argv[3]
commands=[]
def run(command,**kw):
 commands.append(command);return subprocess.run(command,check=True,**kw)
for unit,source in [('COBOL',str(fixture/'caller.c')),('BRIDGE','rpg_frontend/native_example/tests/record_bridge.c')]:
 run(['cc','-std=gnu11','-O0','-g','-c','-fcallgraph-info','-aux-info',str(fixture/(unit+'.aux')),'-I',str(fixture),'-I',include,'-I','rpg_frontend/include','-I','format_bindings/include',source,'-o',str(fixture/(unit+'.o'))])
modules=list((target/'debug/build').glob('l400-rpg-native-example-*/out/records.rs'));assert modules and all(p.read_bytes()==modules[0].read_bytes() for p in modules)
meta=run(['cargo','build','--locked','--offline','--manifest-path','rpg_frontend/Cargo.toml','--lib','--message-format=json'],capture_output=True,text=True)
messages=[json.loads(line) for line in meta.stdout.splitlines()]
libs=[pathlib.Path(f) for m in messages if m.get('reason')=='compiler-artifact' and m['target']['name']=='l400_rpg_frontend' for f in m['filenames'] if f.endswith('.rlib')];assert len(libs)==1
run(['rustc','--edition=2024','--crate-type=lib','--crate-name=observed_rpg','--emit=obj',str(modules[0]),'--extern','l400_rpg_frontend='+str(libs[0]),'-L','dependency='+str(target/'debug/deps'),'-o',str(fixture/'RPG.o')])
common=[str(target/'debug/native-xref')]
for unit,language in [('COBOL','cobol'),('BRIDGE','c'),('RPG','rpg')]:
 with (fixture/(unit+'.readelf')).open('w') as out:
  run(['readelf','-h','-s','-W','--sym-base=16','--no-demangle',str(fixture/(unit+'.o'))],stdout=out,env={**os.environ,'LC_ALL':'C'})
 common+=['--unit',unit,language,str(fixture/(unit+'.readelf'))]
for unit in ['COBOL','BRIDGE']:common+=['--source',unit,str(fixture/(unit+'.aux')),str(fixture/(unit+'.ci'))]
result=run(common,capture_output=True,text=True)
(fixture/'source-references.tsv').write_text(result.stdout)
lines=result.stdout.splitlines()
def call(unit,symbol):return [line for line in lines if line.startswith('CALLSITE\t'+unit+'\t') and '\t'+symbol+'\t' in line]
def prototype(unit,symbol):return [line for line in lines if line.startswith('PROTOTYPE\t'+unit+'\t'+symbol+'\t')]
assert any('UniqueCandidate("BRIDGE")' in line for line in call('COBOL','rpg_record_transform'))
assert any('UniqueCandidate("RPG")' in line for line in call('BRIDGE','ordline_invoke'))
# The compiler actually reports a generated C call site; do not label it as original COBOL.
foreign=call('COBOL','rpg_record_transform');assert foreign and all(str(fixture/'caller.c') in line for line in foreign)
assert any('\tOC\t' in line and '(/* ??? */)' in line for line in prototype('COBOL','rpg_record_transform'))
assert any('\tNC\t' in line and 'const l400_rpg_call_v1 *' in line for line in prototype('BRIDGE','ordline_invoke'))
# Validation reads only this explicit, known fixture/source allowlist, never paths inferred from observations.
known_files=[fixture/'caller.c',fixture/'ordline_records.h',fixture/'item_storage.cpy',fixture/'detail_storage.cpy',root/'rpg_frontend/native_example/tests/record_bridge.c',root/'rpg_frontend/native_example/tests/cobol/caller.cob',root/'format_bindings/include/l400_format_v1.h',root/'rpg_frontend/include/l400_rpg_v1.h']
known_lines={}
for path in known_files:
 if path.is_file():
  known_lines[str(path)]=path.read_text().splitlines()
  if path.is_relative_to(root):known_lines[str(path.relative_to(root))]=known_lines[str(path)]
# GnuCOBOL may label its known COPY inputs relative to the fixture working directory.
for name in ['item_storage.cpy','detail_storage.cpy']:known_lines[name]=known_lines[str(fixture/name)]
for unit in ['COBOL','BRIDGE']:
 for line in [line for line in lines if line.startswith('CALLSITE\t'+unit+'\t')]:
  parts=line.split('\t');number=int(parts[4]);column=int(parts[5])
  assert parts[3] in known_lines,parts[3]
  source_lines=known_lines[parts[3]];assert 0<number<=len(source_lines) and 0<column<=len(source_lines[number-1])+1,line
# A bad C caller is checked by GCC against the actual generated RPG header.
bad=fixture/'bad-prototype.c';bad.write_text('#include "ordline_records.h"\nuint32_t bad(void) { return ordline_invoke(123); }\n')
command=['cc','-std=c11','-Wall','-Wextra','-Werror','-c','-I',str(fixture),'-I','rpg_frontend/include','-I','format_bindings/include',str(bad),'-o',str(fixture/'bad-prototype.o')]
commands.append(command);negative=subprocess.run(command,capture_output=True,text=True)
(fixture/'bad-prototype.log').write_text(negative.stdout+negative.stderr)
assert negative.returncode!=0 and 'ordline_invoke' in negative.stderr and 'int-conversion' in negative.stderr
assert not (fixture/'bad-prototype.o').exists()
filtered=run(common+['--symbol','ordline_invoke'],capture_output=True,text=True);assert 'PROTOTYPE\tBRIDGE\tordline_invoke\t' in filtered.stdout
(fixture/'ordline-reference.tsv').write_text(filtered.stdout)
summary={'scope':'real compiler source/prototype observations joined to actual native candidates, not ABI or installed acceptance','edges':{'COBOL/rpg_record_transform':'UniqueCandidate BRIDGE; OC unprototyped; generated C source coordinates','BRIDGE/ordline_invoke':'UniqueCandidate RPG; NC prototype from actual generated record header'},'call_sites':sum(line.startswith('CALLSITE\t') for line in lines),'prototypes':sum(line.startswith('PROTOTYPE\t') for line in lines),'compiler_rejected_bad_RPG_caller':True,'actual_runtime_execution':False,'original_COBOL_CALL_position':'not inferred; GCC location retained exactly','object_sha256':{name:hashlib.sha256((fixture/name).read_bytes()).hexdigest() for name in ['COBOL.o','BRIDGE.o','RPG.o']},'commands':commands}
(fixture/'source-reference-summary.json').write_text(json.dumps(summary,indent=2)+'\n')
print('PASS real GCC/GnuCOBOL/RPG source-prototype join; external calls and header prototypes; unprototyped COBOL preserved; invalid C caller rejected; source positions checked; no runtime execution')
PY
