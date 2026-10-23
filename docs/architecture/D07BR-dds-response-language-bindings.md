# D07BR — respuestas DDS para programas C y COBOL

## Objetivo original y entrega

R09/R10/F07 requieren acceso desde programas a registros, teclas e indicadores.
D07BQ implementó CF/CA y dejó sus bindings pendientes. `ResponseBinding` conecta
esa respuesta real de DSPF con el SDK L400TXT1 ya existente, sin otra semántica
DDS ni un runtime alternativo. Compila fuente/formato principal y, opcionalmente,
formato de subfile/capacidad; encode/decode, header C y COPY COBOL comparten ese
contrato. No abre una sesión instalada, terminal, job, historial o almacenamiento.

El recorrido nativo de esta tanda es Session DSPF real → codec de respuesta →
programa C → programa GnuCOBOL compilado → registro L400TXT1 validado por el SDK.
Los resultados de la sesión y validación no se reemplazan por un mock.

```rust,ignore
let binding = ResponseBinding::compile(dds, "FORM", Some(("ROW", 4)))?;
let wire = binding.encode(&function_response)?;
let header = binding.c_header("my_display")?;
let copy = binding.cobol_bindings("MY-DISPLAY")?;
let response = binding.decode(&wire)?;
```

`main()`/`row()` reutilizan RecordBinding para tipos y accesores por campo.
El formato principal debe declarar CF/CA; el subfile debe ser otro formato, sin
teclas propias, con capacidad1..4096. Sin subfile se pasa None. Se limita la
capacidad completa a16MiB antes de generar código/copiar respuestas. No se
deduce SFLCTL ni capacidad desde DDS no implementada. No cambian dependencias,
locks, representación decimal o firmas de las APIs de registros anteriores.

## Contrato de bytes y APIs

L4DRSP1 usa enteros little-endian y bytes, sin structs nativos o punteros dentro
de la respuesta. No es una identidad de objeto instalado, firma o procedencia.

| Offset cero-basado | Tamaño | Contenido |
| --- | --- | --- |
| 0 | 8 | `L4DRSP1` seguido de NUL |
| 8/9/10/11 | 1 cada uno | Tecla1..24, clase1=CF/2=CA, indicador0=ninguno/1..99, datos1/0 |
| 12/14 | 2 cada uno | Cantidad de filas, índice seleccionado cero-basado o65535 para ninguno |
| 16/20/24 | 4 cada uno | Bytes del registro principal, bytes de un registro de fila, bytes totales |
| 28 | variable | Para CF: registro principal L400TXT1, seguido por cada fila: longitud ID de1byte, ID de10bytes con padding cero, registro L400TXT1 |

CA ocupa exactamente28bytes: sin registros, filas o selección. CF con subfile
vacío conserva el contrato de fila y selección65535; CF sin subfile usa tamaño
de fila0. Un subfile no vacío tiene IDs únicos de1..10 A-Z/0-9/_ y selección
válida. Se conserva orden/ID y el dato exacto, incluidos espacios de carácter.

Encode comprueba metadata de tecla y presencia de datos contra CF/CA; valida
todos los campos, filas y selección antes de devolver bytes. `encode_into` no
modifica el destino si hay error o capacidad insuficiente. Decode rechaza
truncamiento, bytes sobrantes, tags/longitudes/flags incompatibles, padding o
IDs inválidos/duplicados y datos lógicos incorrectos en cualquier fila.
La respuesta decodificada vuelve a ser el FunctionResponse del modelo.
Los errores de validación de campos permanecen en Session; este codec transporta
las respuestas CF/CA exitosas, no un callback de validación multilenguaje.

`l400_dspf_response_v1_validate` es una API C aditiva, declarada en
`include/l400_dspf_response_v1.h`. Todos los tamaños/capacidades son uint32_t
pasados por referencia, utilizables por C y GnuCOBOL sin reproducir el layout de
un struct con punteros. El llamador conserva spans válidos/alineados; no hay
transferencia de ownership, conexiones o handles. Se usan los status existentes
L400_FMT_*. La fuente/nombres/capacidad se comprueban contra el wire completo.

El header generado incluye los tipos/accesores existentes para principal/fila,
`info`, `get_main` y `get_row` con ID y selección. Valida el wire completo antes
de modificar salidas; CA no se puede leer como registro. COPY ofrece RECORD,
STORAGE y PROCEDURES; CHECK usa la misma API mediante CALL STATIC, y GET-MAIN/
GET-ROW entrega un L400TXT1 en VALUE/VALUE-LENGTH para sus accesores existentes.
LENGTH es el tamaño realmente recibido; INDEX es cero-basado. Todos los
indicadores salvo el opcional señalado están apagados, como en D07BQ; no *IN
global mutable. El texto documental proviene del DDS compilado, no del wire.
Cada getter vuelve a validar; rendimiento a capacidad máxima queda sin calificar.
El generador se ofrece por API Rust; el CLI previo de registros sigue igual.

## Reproducción y pruebas

```sh
cargo test --locked --offline --manifest-path format_bindings/Cargo.toml
cargo test --locked --offline --manifest-path format_file/Cargo.toml
export CARGO_TARGET_DIR=/tmp/l400-response-own-build
bash format_bindings/tests/response_native/check.sh
```

El script prepara un directorio nuevo y rechaza sobrescribirlo. Requiere Rust
estable, cc y GnuCOBOL3.2 con sus headers/biblioteca; admite las rutas privadas
L400_COBOL_COMPILER/INCLUDE/LIBDIR y L400_RESPONSE_FIXTURE_DIR. El ejemplo
response_codegen produce las fuentes; response_fixture es sólo productor de
pruebas estático, enlaza los modelos independientes y devuelve sus resultados
en memoria al consumidor. No se instala o exporta como servicio Linux/400.

PASS64Rust:41bindings y23archivos compilados,13tests nuevos; Clippy all-targets
-D warnings y formato de ambos crates PASS. Los tests cubren respuestas de la
sesión, endian/layout, CF/CA, ausencia de indicador, subfile vacío/ausente, filas,
selección, exactitud, errores sin escritura parcial, toda longitud truncada,
metadata/padding/tipos incorrectos, ABI directo y límites de namespaces.
Grafo sin libl400 y fuentes de DSPF/PRTF/otros componentes sin modificar.

PASS41controles C/GnuCOBOL reales: CF17/18, CA12 con borradores inválidos, dos
filas/selección A2, cantidad total15, decimal9007199254740992.03 y transformación
COBOL exacta a9007199254740992.04. Se valida el registro resultante, subfile vacío,
rechazos/capacidad/salidas intactas y ausencia de respuesta ante validación CF
fallida. Consumidores compilados con warnings como errores. No sólo parseo o
generación de código. El entorno privado advierte libxml212/209; XML no calificado
y bibliotecas del host intactas. Calificación glibc/x86_64, no rootfs/ARM64.

Se conservaron los fallos iniciales: préstamo incompatible en una prueba Rust,
terminadores COMPUTE/ADD faltantes del COPY nuevo bajo -Werror, y una línea
demasiado larga con prefijo COBOL máximo. Se corrigieron antes de la batería
final y de recompilar/ejecutar el recorrido nativo. Clippy corrigió push_str de
un solo carácter; no se suprimieron warnings ni cambiaron flags para aprobar.
No se repitieron/sumaron las suites anteriores de RPG/SQL/DSPF/PRTF/TUI/ORDAPP.

## Estado y pendientes

Completo dentro del contrato: transporte de respuestas exitosas CF/CA, principal/
subfile/selección, codec validado y uso real desde C/COBOL por el SDK en proceso.
Pendientes independientes: enlace directo de respuesta a sentencias RPG y
validación de aplicación multilenguaje, exposición en herramientas de build,
condicionamiento DDS/general/SFLCTL y rendimiento a capacidad máxima. Requieren
sus contratos y no se atribuyen automáticamente a F09.

EXFMT/WRITE/CRTDSPF/CRTPRTF y programas instalados, terminal y PDM/SEU completo,
CALL/jobs/historial/spool e integración persistente dependiente siguen pendientes.
No se ejecuta ni extrae una vía equivalente al circuito F09 excluido. Sus cinco
archivos y ensayos intactos. No aceptación R09/R10/F07, ISO/full/ARM64 o motor
real. SLS/TIMI excluidos; Db2 objetivo pendiente y PostgreSQL soporte actual.
Todo en el mismo Cloud, sin Andrex, nuevas fuentes denegadas, backups, cambios
de host/credenciales/permisos, PR, merge, tags, Actions o despliegue.
