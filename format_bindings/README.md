# Bindings de registros DSPF/PRTF

[D07DD](../docs/architecture/D07DD-dspf-program-exchange.md) añade
`response::exchange::{Exchange, ProgramData, Transport}`: un intercambio síncrono
del programa con Session, copia completa sólo en Enter/CF válidos y conservación
en CA/cancel/EOF/error. Driver prestado explícito, sin transporte de job ni
terminal instalada. Wire CF/CA y ABI existentes sin cambios. El documento incluye
matriz de fuentes/decisiones/pruebas y consumidor C reproducible.

[D07BS](../docs/architecture/D07BS-rpg-dds-response-build.md) incorpora al CLI
--kind dspf-response: el mismo header/COPY D07BR, con pareja opcional
--row-format NAME --max-rows 1..4096 y --language/--part existentes. Las opciones
se validan antes de leer stdin; no cambia los modos dspf/prtf. El enlace RPG
y build usan ese mismo codec, sin runtime o terminal instalados.

`ResponseBinding` ([D07BR](../docs/architecture/D07BR-dds-response-language-bindings.md))
conecta respuestas reales CF/CA con principal/subfile/selección L400TXT1. Genera
header C y COPY COBOL; ambos usan el mismo validador SDK en memoria. CF conserva
datos exactos; CA no transporta registros. No abre runtime o terminal instalada.
La generación de respuestas usa la API Rust; el CLI de registros descrito abajo
mantiene su contrato. Prueba nativa reproducible:

```sh
export CARGO_TARGET_DIR=/tmp/l400-response-own-build
bash format_bindings/tests/response_native/check.sh
```

El directorio de fixture debe ser nuevo. Ver D07BR para herramientas privadas,
ABI, errores/capacidad, alcance de C/GnuCOBOL real y pendientes de integración.

`--language cobol --part record|storage|procedures` genera copybooks free-format
con layout L400TXT1, metadata y helpers INIT/CHECK/GET/SET, usando el mismo binding
compilado. [Contrato y caso nativo COBOL](../docs/architecture/D07AR-cobol-format-bindings.md).
Caso reproducible: `bash format_file/tests/cobol/check.sh`, con target privado y
GnuCOBOL 3.2 disponible; transforma registros y conduce DSPF/PRTF reales en memoria.

Biblioteca Rust y header C independientes del runtime Linux/400. Compilan el
formato desde DDS, describen sus campos y validan buffers L400TXT1 con decimales
exactos y espacios finales preservados. [Contrato y límites](../docs/architecture/D07AN-format-record-bindings.md).

`l400-format-bindgen` genera un header C11 por formato con tipo, metadatos,
inicialización y accesores por nombre; evita escribir offsets a mano.
[Contrato, ejemplo y prueba C reproducible](../docs/architecture/D07AO-generated-c-records.md).
Los setters manejan borradores ASCII; llamar al validador antes de consumir un
registro completo. No agrega semántica decimal distinta de la del modelo Rust.

```sh
cargo run --manifest-path format_bindings/Cargo.toml --offline --bin l400-format-bindgen -- \
  --kind dspf --format ITEM --prefix ordapp_item \
  < examples/order_entry_memory/display.dds > /tmp/ordapp_item.h
```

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
