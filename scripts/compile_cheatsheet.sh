#!/usr/bin/env bash
# Build the CL examples with the compiler and runtime from the same checkout.
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$root"
target="${CARGO_TARGET_DIR:-$root/target}"
if [[ "$target" != /* ]]; then
    target="$root/$target"
fi
cargo build --locked --release -p l400 -p clc --lib --bin clc
export L400_LIB_PATH="$target/release"

# clc refuses to overwrite catalogued programs. Isolate each invocation.
out="$(mktemp -d "${TMPDIR:-/tmp}/l400-cheatsheet.XXXXXXXX")"
trap 'rm -rf -- "$out"' EXIT
for source in examples/cl/*.clp; do
    name="$(basename "$source" .clp)"
    "$L400_LIB_PATH/clc" --input "$source" --output "$out/$name"
    if command -v getfattr >/dev/null; then
        test "$(getfattr --absolute-names --only-values -n user.l400.objtype "$out/$name")" = '*PGM'
    fi
done
