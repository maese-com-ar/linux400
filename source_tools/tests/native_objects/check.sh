#!/usr/bin/env bash
set -euo pipefail
project_root=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/../../.." && pwd)
cd -- "$project_root"
: "${CARGO_TARGET_DIR:?Set an own absolute target directory}"
[[ "$CARGO_TARGET_DIR" = /* ]] || exit 2
fixture_dir="$CARGO_TARGET_DIR/native-external-fixture"
[[ ! -e "$fixture_dir" ]] || { echo "Fixture directory already exists; inspect before repeating" >&2; exit 2; }
# Existing real GnuCOBOL -> C record adapter -> compiled RPG contract fixture.
# It does not depend on libl400 or an installed service. No endpoint or host setup.
L400_COBOL_FIXTURE_DIR="$fixture_dir" bash rpg_frontend/native_example/tests/cobol/check.sh
cargo build --locked --offline --manifest-path source_tools/Cargo.toml --bin native-xref
# Compile the exact emitted module already used by the existing native fixture.
python3 - "$CARGO_TARGET_DIR" "$fixture_dir" <<'PY'
import hashlib,json,os,pathlib,subprocess,sys
root=pathlib.Path.cwd();target=pathlib.Path(sys.argv[1]);fixture=pathlib.Path(sys.argv[2])
modules=list((target/'debug/build').glob('l400-rpg-native-example-*/out/records.rs'))
assert modules and all(p.read_bytes()==modules[0].read_bytes() for p in modules)
module=modules[0]
# Cargo selects the target library; host build dependencies may have another rlib.
metadata_command=['cargo','build','--locked','--offline','--manifest-path','rpg_frontend/Cargo.toml','--lib','--message-format=json']
metadata=subprocess.run(metadata_command,check=True,text=True,capture_output=True)
messages=[json.loads(line) for line in metadata.stdout.splitlines()]
libs=[pathlib.Path(f) for m in messages if m.get('reason')=='compiler-artifact' and m['target']['name']=='l400_rpg_frontend' for f in m['filenames'] if f.endswith('.rlib')]
assert len(libs)==1,'Cargo must identify one target frontend library'
rust_command=['rustc','--edition=2024','--crate-type=lib','--crate-name=observed_rpg','--emit=obj',str(module),'--extern','l400_rpg_frontend='+str(libs[0]),'-L','dependency='+str(target/'debug/deps'),'-o',str(fixture/'rpg.o')]
subprocess.run(rust_command,check=True)
c_command=['cc','-std=c11','-Wall','-Wextra','-Werror','-pedantic','-c','-I',str(fixture),'-I','rpg_frontend/include','-I','format_bindings/include','rpg_frontend/native_example/tests/record_bridge.c','-o',str(fixture/'bridge.o')]
subprocess.run(c_command,check=True)
commands=[metadata_command,rust_command,c_command]
for label,file in [('COBOL','caller.o'),('BRIDGE','bridge.o'),('RPG','rpg.o')]:
 command=['readelf','-h','-s','-W','--sym-base=16','--no-demangle',str(fixture/file)]
 with (fixture/(label+'.readelf')).open('w') as out:
  subprocess.run(command,stdout=out,check=True,env={**os.environ,'LC_ALL':'C'})
 commands.append(command)
exe=target/'debug/native-xref'
common=[str(exe),'--unit','COBOL','cobol',str(fixture/'COBOL.readelf'),'--unit','BRIDGE','c',str(fixture/'BRIDGE.readelf'),'--unit','RPG','rpg',str(fixture/'RPG.readelf')]
result=subprocess.run(common+['--root','COBOL'],check=True,text=True,capture_output=True)
(fixture/'references.tsv').write_text(result.stdout)
assert 'REF\tCOBOL\trpg_record_transform\t' in result.stdout
assert 'UniqueCandidate("BRIDGE")' in result.stdout
assert 'REF\tBRIDGE\tordline_invoke\t' in result.stdout
assert 'UniqueCandidate("RPG")' in result.stdout
assert 'REACHABLE\tCOBOL\tBRIDGE,COBOL,RPG' in result.stdout
# Unprovided libc/libcob/Rust runtime symbols stay visible. Never fabricate closure.
assert 'COVERAGE PARTIAL' in result.stdout and 'FRONTIER\t' in result.stdout
filtered=subprocess.run(common+['--symbol','ordline_invoke'],check=True,text=True,capture_output=True)
assert 'UniqueCandidate("RPG")' in filtered.stdout
missing=subprocess.run(common[:-4]+['--symbol','ordline_invoke'],check=True,text=True,capture_output=True)
# Omitting the actual RPG provider leaves the C bridge import unresolved.
assert 'REF\tBRIDGE\tordline_invoke\tNOTYPE\tMissing' in missing.stdout
assert 'UniqueCandidate("RPG")' not in missing.stdout
(fixture/'missing-provider.tsv').write_text(missing.stdout)
# Same actual RPG provider declared twice must report ambiguity, not link order.
duplicate=subprocess.run(common+['--unit','OTHER','rpg',str(fixture/'RPG.readelf'),'--symbol','ordline_invoke'],check=True,text=True,capture_output=True)
assert 'Ambiguous(["OTHER", "RPG"])' in duplicate.stdout
(fixture/'ambiguous.tsv').write_text(duplicate.stdout)
summary={'scope':'real compiler observations + candidate references, not ABI/authority or installed acceptance','actual_compilers':['C11','GnuCOBOL','native emitted RPG via Rust'],'observed_project_edges':['COBOL/rpg_record_transform -> BRIDGE','BRIDGE/ordline_invoke -> RPG'],'reachable':['BRIDGE','COBOL','RPG'],'coverage':'PARTIAL; runtime/system imports not supplied','ambiguous_provider':'OTHER/RPG preserved as ambiguous','missing_provider':'RPG omitted: BRIDGE/ordline_invoke stays Missing','input_objects':{file:hashlib.sha256((fixture/file).read_bytes()).hexdigest() for file in ['caller.o','bridge.o','rpg.o']},'generated_rpg_source_sha256':hashlib.sha256(module.read_bytes()).hexdigest(),'commands':commands}
(fixture/'symbol-reference-summary.json').write_text(json.dumps(summary,indent=2)+'\n')
print('PASS native symbol observations: real COBOL -> C bridge -> RPG exact-name candidates; transitive3units; unresolved runtime frontier and ambiguity retained; not installed/ABI qualification')
PY
