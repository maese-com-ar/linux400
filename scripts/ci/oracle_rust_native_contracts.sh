#!/usr/bin/env bash
# Execute only inside the Oracle child's approved disposable sandbox.
set -euo pipefail
[[ $# == 3 ]] || { printf 'usage: source approved-sha scratch\n' >&2; exit 64; }
source_root=$1
approved_sha=$2
scratch=$3
[[ "$approved_sha" =~ ^[0-9a-f]{40}$ ]]
[[ "${ORACLE_CI_SANDBOX_CONTRACT:?}" == linux400-rust-common-v1 ]]
[[ "${RUSTC_BIN:?}" == /* && -x "$RUSTC_BIN" ]]
resolved_compiler=$(readlink -f "$RUSTC_BIN")
[[ "${resolved_compiler##*/}" != rustup ]]
[[ -d "$source_root/.git" && -d "$scratch" && -w "$scratch" ]]
[[ "$(id -u)" != 0 ]]
export GIT_CONFIG_NOSYSTEM=1 GIT_CONFIG_GLOBAL=/dev/null
actual_sha=$(git -c core.hooksPath=/dev/null -c core.fsmonitor=false -C "$source_root" rev-parse HEAD)
[[ "$actual_sha" == "$approved_sha" ]]
[[ -z "$(git -c core.hooksPath=/dev/null -c core.fsmonitor=false -C "$source_root" status --porcelain --untracked-files=normal)" ]]
version_file=$(dirname -- "${BASH_SOURCE[0]}")/rust.version
[[ -f "$version_file" && ! -L "$version_file" ]]
required_rust=$(<"$version_file")
[[ "$required_rust" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]
version=$("$RUSTC_BIN" -vV)
printf '%s\n' "$version"
[[ "$version" != *nightly* && "$version" != *beta* ]]
release=$(printf '%s\n' "$version" | sed -n 's/^release: //p')
[[ "$release" == "$required_rust" ]]
host=$(printf '%s\n' "$version" | sed -n 's/^host: //p')
case "$host" in
  aarch64-unknown-linux-gnu|aarch64-unknown-linux-musl) ;;
  *) printf 'Native ARM64 Linux Rust toolchain required; got %s\n' "$host" >&2; exit 65 ;;
esac
machine=$(uname -m)
[[ "$machine" == aarch64 || "$machine" == arm64 ]]
# Supplementary per-process caps; wrapper must impose aggregate sandbox limits.
ulimit -c 0
ulimit -t 60
ulimit -v 1572864
ulimit -f 131072
ulimit -n 64
output="$scratch/l400-shared-policy-tests"
[[ ! -e "$output" ]]
"$RUSTC_BIN" --edition=2024 --test -D warnings -C codegen-units=1 -C debuginfo=0 \
  --target "$host" "$source_root/l400-ebpf-common/src/lib.rs" -o "$output"
list=$("$output" --list)
printf '%s\n' "$list"
for test in exact_types_and_formats identity_numbers_never_saturate owner_user_group_public_precedence malformed_or_failed_group_lookup_denies; do
  [[ "$list" == *"policy::tests::$test: test"* ]]
done
"$output" --test-threads=1
printf 'source_sha=%s\nnative_test_target=%s\nproduct_target=x86_64-unknown-linux-musl\n' "$actual_sha" "$host"
printf 'qualification=shared-policy-unit-tests-only\n'
