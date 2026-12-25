#!/usr/bin/env bash
set -euo pipefail
project_root=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/../../.." && pwd)
cd -- "$project_root"
: "${CARGO_TARGET_DIR:?Set an own absolute target directory}"
[[ "$CARGO_TARGET_DIR" = /* ]] || exit 2
fixture_dir=${L400_RESPONSE_FIXTURE_DIR:-"$CARGO_TARGET_DIR/response-native-fixture"}
cobol_compiler=${L400_COBOL_COMPILER:-cobc}
cobol_include=${L400_COBOL_INCLUDE:-/usr/include}
cobol_libdir=${L400_COBOL_LIBDIR:-/usr/lib/x86_64-linux-gnu}
cargo run --locked --offline --manifest-path format_bindings/Cargo.toml --example response_codegen -- "$fixture_dir"
cargo build --locked --offline --manifest-path format_bindings/Cargo.toml --example response_fixture
"$cobol_compiler" -free -Wall -Wextra -Werror -c -I "$fixture_dir" \
    format_bindings/tests/response_native/consumer.cob -o "$fixture_dir/consumer.o"
cc -std=c11 -Wall -Wextra -Werror -pedantic -I format_bindings/include \
    -I "$fixture_dir" -I "$cobol_include" format_bindings/tests/response_native/driver.c \
    "$fixture_dir/consumer.o" "$CARGO_TARGET_DIR/debug/examples/libresponse_fixture.a" \
    -L"$cobol_libdir" -lcob -lgcc_s -lutil -lrt -lpthread -lm -ldl -lc \
    -o "$fixture_dir/native-check"
"$fixture_dir/native-check"
