#!/usr/bin/env bash
set -euo pipefail

# In-process data binding only. No Linux/400 runtime, job, history or terminal.
project_root=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/../../.." && pwd)
cd -- "$project_root"
: "${CARGO_TARGET_DIR:?Set CARGO_TARGET_DIR to a private absolute build directory}"
if [[ "$CARGO_TARGET_DIR" != /* ]]; then
  printf '%s\n' 'CARGO_TARGET_DIR must be absolute' >&2
  exit 2
fi
cobol_compiler=${L400_COBOL_COMPILER:-cobc}
cobol_include=${L400_COBOL_INCLUDE:-/usr/include}
cobol_libdir=${L400_COBOL_LIBDIR:-/usr/lib/x86_64-linux-gnu}
fixture_dir=${L400_COBOL_FIXTURE_DIR:-"$CARGO_TARGET_DIR/cobol-record-fixture"}

# prepare creates a new directory and refuses to overwrite an earlier fixture.
cargo run --manifest-path format_file/Cargo.toml --offline --example cobol_bridge -- prepare "$fixture_dir"
cargo run --manifest-path format_bindings/Cargo.toml --offline --bin l400-format-bindgen -- \
  --kind dspf --format ITEM --prefix ORD-ITEM --language cobol --part record \
  < examples/order_entry_memory/display.dds > "$fixture_dir/cli_item_record.cpy"
cmp "$fixture_dir/cli_item_record.cpy" "$fixture_dir/item_record.cpy"
cargo rustc --manifest-path format_bindings/Cargo.toml --offline --lib -- --print=native-static-libs
"$cobol_compiler" -free -Wall -Wextra -Werror -c -I "$fixture_dir" \
  format_file/tests/cobol/transform.cob -o "$fixture_dir/transform.o"
"$cobol_compiler" -free -Wall -Wextra -Werror -c -I "$fixture_dir" \
  format_file/tests/cobol/names.cob -o "$fixture_dir/names.o"
cc -std=c11 -Wall -Wextra -Werror -pedantic -I format_bindings/include \
  -I "$fixture_dir" -I "$cobol_include" format_file/tests/cobol/driver.c \
  "$fixture_dir/transform.o" "$fixture_dir/names.o" \
  "$CARGO_TARGET_DIR/debug/libl400_format_bindings.a" -L"$cobol_libdir" \
  -lcob -lgcc_s -lutil -lrt -lpthread -lm -ldl -lc -o "$fixture_dir/native-check"
"$fixture_dir/native-check" "$fixture_dir" \
  examples/order_entry_memory/display.dds examples/order_entry_memory/report.dds
cargo run --manifest-path format_file/Cargo.toml --offline --example cobol_bridge -- check "$fixture_dir"
