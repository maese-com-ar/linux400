#!/usr/bin/env bash
set -euo pipefail
project_root=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/../../../.." && pwd)
cd -- "$project_root"
: "${CARGO_TARGET_DIR:?Set a private absolute CARGO_TARGET_DIR}"
[[ "$CARGO_TARGET_DIR" == /* ]] || exit 2
fixture_dir=${L400_COBOL_FIXTURE_DIR:-"$CARGO_TARGET_DIR/cobol-rpg-record-fixture"}
cobol_compiler=${L400_COBOL_COMPILER:-cobc}
cobol_include=${L400_COBOL_INCLUDE:-/usr/include}
cobol_libdir=${L400_COBOL_LIBDIR:-/usr/lib/x86_64-linux-gnu}
cargo run --locked --manifest-path rpg_frontend/native_example/Cargo.toml --offline --example cobol_records -- prepare "$fixture_dir"
cargo run --locked --manifest-path rpg_frontend/Cargo.toml --offline --bin rpg-record-build -- capture \
    --program ORDAPP/ORDLINE --source rpg_frontend/examples/line_amount.rpgle \
    --input Item=ORDAPP/ORDDSP/ITEM --output Detail=ORDAPP/ORDPRT/DETAIL \
    --file "$fixture_dir/orddsp.format-file" --file "$fixture_dir/ordprt.format-file" > "$fixture_dir/cli.rpg-record-build"
cmp "$fixture_dir/cli.rpg-record-build" "$fixture_dir/ordline.rpg-record-build"
cargo run --locked --manifest-path rpg_frontend/Cargo.toml --offline --bin rpg-record-build -- check \
    --manifest "$fixture_dir/cli.rpg-record-build" \
    --file "$fixture_dir/orddsp.format-file" --file "$fixture_dir/ordprt.format-file"
cargo run --locked --manifest-path rpg_frontend/Cargo.toml --offline --bin rpg-record-build -- emit \
    --manifest "$fixture_dir/cli.rpg-record-build" --prefix ordline --part header \
    --file "$fixture_dir/orddsp.format-file" --file "$fixture_dir/ordprt.format-file" > "$fixture_dir/cli-records.h"
cmp "$fixture_dir/cli-records.h" "$fixture_dir/ordline_records.h"
cargo rustc --locked --manifest-path rpg_frontend/native_example/Cargo.toml --offline --lib -- --print=native-static-libs > "$fixture_dir/native-libs.log" 2>&1
native_libraries=$(sed -n 's/^note: native-static-libs: //p' "$fixture_dir/native-libs.log")
[[ -n "$native_libraries" ]] || { cat "$fixture_dir/native-libs.log"; exit 2; }
read -r -a native_flags <<< "$native_libraries"
"$cobol_compiler" -free -Wall -Wextra -Werror -c -I "$fixture_dir" rpg_frontend/native_example/tests/cobol/caller.cob -o "$fixture_dir/caller.o"
cc -std=c11 -Wall -Wextra -Werror -pedantic -I "$fixture_dir" -I rpg_frontend/include -I format_bindings/include -I "$cobol_include" \
    rpg_frontend/native_example/tests/cobol/driver.c "$fixture_dir/caller.o" \
    "$CARGO_TARGET_DIR/debug/libl400_rpg_native_example.a" -L"$cobol_libdir" -lcob "${native_flags[@]}" -o "$fixture_dir/native-check"
"$fixture_dir/native-check" "$fixture_dir"
cargo run --locked --manifest-path rpg_frontend/native_example/Cargo.toml --offline --example cobol_records -- check "$fixture_dir"
