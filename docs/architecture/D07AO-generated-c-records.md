# D07AO — Declaraciones C de formatos compilados

Continúa F07/R09/R10 y D07/D08 del plan original. D07AN ya describía y validaba
registros por C, pero el productor debía calcular offsets y escribir slots a mano.
Ahora `RecordBinding::c_header(prefix)` y `l400-format-bindgen` producen el tipo
C11 y accesores de cada formato DSPF/PRTF compilado. Reutilizan los mismos parsers,
tipos, firma estructural y validación de D07AN; no agregan una gramática DDS.

## Contrato

Para el prefijo `ordapp_item` se generan:

- `ordapp_item_record_v1`: un array de bytes L400TXT1, sin padding de struct ni
  dependencia del endianness del host; metadatos de tamaño y de cada campo.
- `ordapp_item_init`: inicializa la cabecera exacta y slots vacíos. Un decimal
  vacío todavía no constituye un registro completo.
- `ordapp_item_set_QTY`/`get_QTY` y equivalentes de cada campo con nombre: longitudes
  explícitas, ASCII imprimible, espacios finales preservados y relleno cero.
  Un valor grande se rechaza antes de modificar el registro; nunca se trunca.
- `ordapp_item_validate`: valida el registro completo con la fuente/formato
  del llamador mediante la API C Rust existente, incluidos decimales y escala.

Los setters permiten borradores como QTY=`1.0`; el validador completo lo rechaza
para un entero. No duplican la semántica decimal en C ni las reglas de negocio de
ORDAPP. Los campos Output pueden ser escritos por el productor; Usage se publica
como metadata, sin convertir este buffer en un mecanismo de permisos.

El llamador mantiene spans válidos durante la llamada. En los getters, output,
needed y el registro deben ser disjuntos. En setters, el texto sí puede apuntar
al registro: la copia admite solapamiento y ocurre antes de limpiar el resto del
slot. Get no añade NUL, devuelve la longitud en needed y conserva output si falta
capacidad. Los helpers de slots son detalles del header; usar los accesores por
nombre para conservar los límites del campo.

El prefijo tiene 1–40 letras minúsculas ASCII/dígitos/underscores, empieza por
letra y no admite underscore final/doble ni namespace `l400`. Cada header puede
incluirse más de una vez. Reutilizar un prefijo para dos contratos diferentes
produce un error explícito de compilación; generar prefijos distintos por formato.
La clave de guard es sólo un identificador del preprocesador. La compatibilidad
del buffer compara la firma estructural completa; no es firma criptográfica ni
certifica procedencia. Un cambio de posiciones visuales conserva las declaraciones;
un cambio de tipos, nombres, orden o Usage exige regenerarlas.

## Uso reproducible

Desde la raíz del checkout, con toolchain Rust estable y compilador C11:

```sh
export CARGO_TARGET_DIR=/tmp/l400-format-codegen-check
cargo build --manifest-path format_bindings/Cargo.toml --offline --bin l400-format-bindgen
mkdir -p "$CARGO_TARGET_DIR/generated"
"$CARGO_TARGET_DIR/debug/l400-format-bindgen" --kind dspf --format ITEM --prefix ordapp_item \
  < examples/order_entry_memory/display.dds > "$CARGO_TARGET_DIR/generated/ordapp_item.h"
"$CARGO_TARGET_DIR/debug/l400-format-bindgen" --kind prtf --format DETAIL --prefix ordapp_detail \
  < examples/order_entry_memory/report.dds > "$CARGO_TARGET_DIR/generated/ordapp_detail.h"
"$CARGO_TARGET_DIR/debug/l400-format-bindgen" --kind prtf --format EMPTY --prefix ordapp_empty \
  > "$CARGO_TARGET_DIR/generated/ordapp_empty.h" <<'DDS'
     A          R EMPTY
     A                                  1  1'Hello'
DDS
cargo test --manifest-path format_bindings/Cargo.toml --offline
cargo rustc --manifest-path format_bindings/Cargo.toml --offline --lib -- --print=native-static-libs
cc -std=c11 -Wall -Wextra -Werror -pedantic -I format_bindings/include \
  -I "$CARGO_TARGET_DIR/generated" format_bindings/tests/generated_native.c \
  "$CARGO_TARGET_DIR/debug/libl400_format_bindings.a" \
  -lgcc_s -lutil -lrt -lpthread -lm -ldl -lc -o "$CARGO_TARGET_DIR/generated-format-check"
"$CARGO_TARGET_DIR/generated-format-check" \
  examples/order_entry_memory/display.dds examples/order_entry_memory/report.dds
```

Las opciones de enlace son las emitidas por rustc para Linux x86_64 verificado;
usar las emitidas para otro destino. El CLI lee sólo stdin, hasta 65536 bytes,
escribe el header a stdout después de validar y sale con código 2 por entrada
inválida, 1 por error de salida. No catalogará ni ejecutará el formato.

## Evidencia y límites

Cloud, Rust 1.99.1, cc Debian 14.2.0, Linux x86_64: 21 tests Rust PASS
(4 CLI, 4 generación, 13 regresiones del binding), Clippy y formato PASS.
Consumidor C11 enlazado con staticlib real: 78 controles PASS. Compara todos los
descriptores con las constantes generadas y la inicialización byte a byte con
Rust; prueba espacios finales, capacidad sin truncado, buffers, solapamiento,
borradores, esquema incompatible, decimal de 18 dígitos y formato sin campos.
Dos contratos con el mismo prefijo produjeron el rechazo de compilación esperado.
El primer ensayo C falló por seleccionar una etiqueta QTY del fixture; se corrigió
la búsqueda para modificar exclusivamente la declaración DDS. No fue un fallo
de generación ni se ocultó el registro del fallo.

No se repitieron suites DSPF/PRTF/ORDAPP ya cerradas: sus fuentes no cambiaron.
No se ejecutaron runtime, c400c/CALL, historial, spool, terminal, ARM64 ni ISO.
No representa compatibilidad IBM completa ni tipos packed/zoned/ILE.

Pendientes independientes: modelo/manifest de archivos compilados y referencias
de formatos para catalogación posterior; adaptación pura de eventos/imágenes de
pantalla; declaraciones de otros lenguajes con subconjuntos explícitos.
Pendientes que exigen integración adicional excluida de esta tanda: comandos
CRTDSPF/CRTPRTF en el servicio, invocación nativa con job/historial, aplicación
persistente y spool instalado. El ensayo F09 de historial sigue detenido; no es
necesario ni autorizado ejecutarlo para desarrollar los modelos independientes.
