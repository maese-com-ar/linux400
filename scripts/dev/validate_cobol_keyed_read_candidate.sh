#!/usr/bin/env bash
# Only an already configured authorized Rust environment. No downloads/install.
set -euo pipefail

if [[ $# -ne 1 ]]; then
    printf '%s\n' 'Usage: bash scripts/dev/validate_cobol_keyed_read_candidate.sh NEW_EVIDENCE_DIRECTORY' >&2
    exit 2
fi
root=$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)
validation_root=$(realpath -m "$1")
if [[ -e "$validation_root" ]]; then
    printf '%s\n' 'Preserve existing validation output; choose a new directory.' >&2
    exit 2
fi
mkdir -m 700 "$validation_root"
cd "$root"
git rev-parse HEAD > "$validation_root/candidate.txt"
git status --porcelain > "$validation_root/worktree.txt"
if [[ -s "$validation_root/worktree.txt" ]]; then
    printf '%s\n' 'BLOCKED: candidate must have a clean tracked/untracked worktree.' > "$validation_root/result.txt"
    exit 2
fi
git merge-base --is-ancestor 737bbdc8020b17c60a9e330224425558c6c4988b HEAD
for tool in python3 cc rustc cargo rustfmt; do
    if ! command -v "$tool" > /dev/null; then
        printf 'BLOCKED: missing configured tool %s; no install attempted.\n' "$tool" > "$validation_root/result.txt"
        exit 127
    fi
done
# Native fixture features are deliberately absent from every Cargo invocation.
for feature in $(compgen -e | LC_ALL=C sort); do
    if [[ "$feature" == CARGO_FEATURE_NATIVE_* ]]; then
        printf 'BLOCKED: ambient native feature variable %s requires environment review.\n' "$feature" > "$validation_root/result.txt"
        exit 2
    fi
done
export CARGO_TARGET_DIR="$validation_root/target"
run_check() {
    local label=$1
    shift
    printf '%q ' "$@" > "$validation_root/$label.command"
    printf '\n' >> "$validation_root/$label.command"
    if "$@" > "$validation_root/$label.log" 2>&1; then
        printf '%s\n' 0 > "$validation_root/$label.exit"
    else
        local result=$?
        printf '%s\n' "$result" > "$validation_root/$label.exit"
        printf 'FAILED: %s (exit %s); remaining checks not run.\n' "$label" "$result" > "$validation_root/result.txt"
        exit "$result"
    fi
}
run_check rust-version rustc --version
run_check cargo-version cargo --version
run_check format-version rustfmt --version
run_check diff git diff 737bbdc8020b17c60a9e330224425558c6c4988b HEAD --check
run_check static python3 scripts/dev/audit_cobol_record_candidate.py --evidence "$validation_root/static.json"
run_check format rustfmt --edition 2024 --check \
    rpg_frontend/src/cobol_records/codec.rs \
    rpg_frontend/src/cobol_records/runtime.rs \
    rpg_frontend/src/cobol_records/tests.rs
run_check frontend cargo test --manifest-path rpg_frontend/Cargo.toml --lib \
    --no-default-features --locked --offline cobol_records -- --test-threads=1
run_check caller cargo test --manifest-path Cargo.toml -p l400 --lib \
    --no-default-features --locked --offline cobol_records::tests -- --test-threads=1
run_check lint-frontend cargo clippy --manifest-path rpg_frontend/Cargo.toml --lib --tests \
    --no-default-features --locked --offline -- -D warnings
run_check lint-caller cargo clippy --manifest-path Cargo.toml -p l400 --lib --tests \
    --no-default-features --locked --offline -- -D warnings
printf '%s\n' 'FOCUSED_CHECKS_OK: no full gate, IBM i execution, native modules or DELETE qualification.' > "$validation_root/result.txt"
cat "$validation_root/result.txt"
