# Bindings de registros DSPF/PRTF

Biblioteca Rust y header C independientes del runtime Linux/400. Compilan el
formato desde DDS, describen sus campos y validan buffers L400TXT1 con decimales
exactos y espacios finales preservados. [Contrato y límites](../docs/architecture/D07AN-format-record-bindings.md).

Pruebas Rust aisladas:

```sh
cargo test --manifest-path format_bindings/Cargo.toml --offline
```

Prueba C en Linux x86_64, con directorio de compilación propio:

```sh
export CARGO_TARGET_DIR=/tmp/l400-format-check
cargo rustc --manifest-path format_bindings/Cargo.toml --offline --lib -- --print=native-static-libs
cc -std=c11 -Wall -Wextra -Werror -I format_bindings/include \
  format_bindings/tests/native.c "$CARGO_TARGET_DIR/debug/libl400_format_bindings.a" \
  -lgcc_s -lutil -lrt -lpthread -lm -ldl -lc -o "$CARGO_TARGET_DIR/native-format-check"
"$CARGO_TARGET_DIR/native-format-check" \
  examples/order_entry_memory/display.dds examples/order_entry_memory/report.dds
```

Las opciones de enlace mostradas corresponden al toolchain Linux x86_64
verificado; usar las emitidas por rustc en otro destino. El consumidor C sólo
opera sobre buffers y fuentes sintéticas. No ejecuta comandos, jobs o aplicaciones
catalogadas, ni conecta historial, spool, terminal o base de datos.
