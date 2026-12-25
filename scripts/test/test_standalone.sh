#!/usr/bin/env bash
# Independent Cargo workspaces do not run their own tests as path dependencies.
set -euo pipefail
cd "${L400_SRC_DIR:-$(dirname "$0")/../..}"
# Share artifacts across the independent manifests, not their dependency locks.
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$PWD/target}"
for component in format_file dspf_compiler prtf_compiler format_bindings \
    rpg_frontend sql_session source_tools examples/order_entry_memory dspf_tui; do
    echo "=== $component (standalone) ==="
    cargo test --locked --manifest-path "$component/Cargo.toml" --no-fail-fast -- --test-threads=1
    if [[ "$component" == format_file ]]; then
        echo "=== format_file (program-config) ==="
        cargo test --locked --manifest-path "$component/Cargo.toml" --features program-config \
            --no-fail-fast -- --test-threads=1
    fi
done
