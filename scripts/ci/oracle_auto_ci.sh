#!/usr/bin/env bash
# Unactivated ARM64 native profile only; product gates remain pending.
set -euo pipefail
[[ $# == 3 ]] || exit 64
source_root=$1
approved_sha=$2
scratch=$3
[[ "$approved_sha" =~ ^[0-9a-f]{40}$ ]]
[[ "${ORACLE_CI_SANDBOX_CONTRACT:?}" == linux400-auto-native-v1 ]]
[[ "${ORACLE_CI_ROOT_MANIFEST_REVISION:?}" == linux400-auto-native-v1 ]]
[[ "$(git -C "$source_root" rev-parse HEAD)" == "$approved_sha" ]]
[[ "${CARGO_BIN:?}" == /* && "${RUSTC_BIN:?}" == /* ]]
version_file=$(dirname -- "${BASH_SOURCE[0]}")/rust.version
[[ -f "$version_file" && ! -L "$version_file" ]]
required_rust=$(<"$version_file")
[[ "$required_rust" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]
compiler_version=$("$RUSTC_BIN" -vV)
[[ "$compiler_version" != *nightly* && "$compiler_version" != *beta* ]]
[[ "$(printf '%s\n' "$compiler_version" | sed -n 's/^release: //p')" == "$required_rust" ]]
case "$(printf '%s\n' "$compiler_version" | sed -n 's/^host: //p')" in
  aarch64-unknown-linux-gnu|aarch64-unknown-linux-musl) ;;
  *) printf 'GATE BLOCKED: native ARM64 compiler required\n' >&2; exit 78 ;;
esac
[[ "$("$CARGO_BIN" --version)" == "cargo $required_rust "* ]]
export RUSTC="$RUSTC_BIN"
export PATH="$(dirname "$CARGO_BIN"):$PATH"
cd "$source_root"
# Only the native qualification gates this profile; product gates cannot pass here.
export ORACLE_CI_PLATFORM_MANIFEST PYTHONDONTWRITEBYTECODE=1
python3 - <<'PYCHECK'
import json,os,sys
from pathlib import Path
from scripts.ci.oracle_ci_selector import native_platform_qualified
p=Path(os.environ.get('ORACLE_CI_PLATFORM_MANIFEST',''))
if not p.is_absolute() or not p.is_file() or p.is_symlink():
 print('GATE BLOCKED: immutable coordinator platform manifest missing',file=sys.stderr);sys.exit(78)
s=p.stat()
if s.st_uid!=0 or s.st_mode & 0o022:
 print('GATE BLOCKED: platform manifest must be root-owned/non-writable by CI user',file=sys.stderr);sys.exit(78)
if not native_platform_qualified(json.loads(p.read_text())):
 print('GATE BLOCKED: ARM64 native platform qualification required',file=sys.stderr);sys.exit(78)
PYCHECK
export CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=1 CARGO_PROFILE_DEV_DEBUG=0 CARGO_NET_OFFLINE=true
export CARGO_TARGET_DIR="$scratch/native-target"
"$CARGO_BIN" fmt --all -- --check
"$CARGO_BIN" clippy --offline --locked -j1 -p l400 -p clc -p c400c -p cob400c -p os400-tui -p l400-ebpf-common --all-targets -- -D warnings
"$CARGO_BIN" test --offline --locked -j1 -p l400 -p clc -p c400c -p cob400c -p os400-tui -p l400-ebpf-common -- --test-threads=1
python3 -m unittest discover -s scripts/test -p test_oracle_auto_ci_contract.py -v
python3 -m unittest discover -s scripts/test -p test_ci_image_cache.py -v
python3 -m unittest discover -s scripts/test -p test_ci_iso_boot_protocol.py -v
python3 -m unittest discover -s scripts/test -p test_terminal_size.py -v
python3 scripts/test/test_live_demo.py
"$CARGO_BIN" build --offline --locked -j1 --workspace --exclude l400-ebpf --lib --bins --examples
export L400_TEST_PREBUILT=1 L400_TEST_BIN_DIR="$CARGO_TARGET_DIR/debug"
for smoke in test_objects_v1_demo.sh test_toolchain_v1_demo.sh test_workload_demo.sh test_loader_modes.sh test_support_profile.sh; do
  bash "scripts/test/$smoke"
done
python3 scripts/test/test_native_terminal.py --binary "$L400_TEST_BIN_DIR/os400-tui" --evidence "$scratch/native-terminal.json"
python3 - "$approved_sha" "$scratch/native-profile.json" <<'PYRESULT'
import json,sys
from pathlib import Path
from scripts.ci.oracle_ci_selector import PROFILE,REVISION,PRODUCT_GATES
Path(sys.argv[2]).write_text(json.dumps(dict(source_sha=sys.argv[1],revision=REVISION,
 profile=PROFILE,status='passed',promotion_allowed=False,
 product_gates={gate:'pending' for gate in PRODUCT_GATES}),indent=2)+'\n')
PYRESULT
printf 'ARM64 native profile completed; PostgreSQL/product/ISO/boot/full gates remain pending.\n'
