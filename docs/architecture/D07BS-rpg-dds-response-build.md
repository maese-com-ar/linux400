# D07BS — respuestas DDS en RPG y soporte de build

R09/R10/F07 requieren que los programas usen registros, teclas e indicadores de
sus pantallas. D07BR dejó pendientes RPG y las herramientas de build. Este
incremento enlaza el mismo L4DRSP1/L400TXT1 con RPG interpretado y compilado,
reutilizando RecordAdapter y L400RPGCALL1. No añade sintaxis EXFMT, *IN o semántica
IBM inferida. No abre terminal, servicio instalado, job, historial o persistencia.

## Enlace tipado y selección

Program/NativeProgram ofrecen bind_response y execute_response. ResponseAdapter
valida la respuesta completa antes de preparar entradas o ejecutar el cuerpo;
principal/fila usan sus layouts existentes y la DS de control este contrato:

| Campo | Tipo RPG | Valor |
| --- | --- | --- |
| KEY | packed(2:0) | Tecla1..24 |
| KIND | packed(1:0) | 1CF /2CA |
| INDICATOR | packed(2:0) | Indicador1..99 o0si no se declaró |
| HASDATA | char(1) | '1'CF con datos /'0'CA |
| ROWCOUNT | packed(4:0) | Cantidad de filas |
| SELECTED | packed(5:0) | Selección original cero-basada o65535 |
| ROWINDEX | packed(5:0) | Fila elegida para esta invocación o65535 |
| ROWID | char(10) | ID de esa fila, o vacío/padding CHAR |

Las tres DS deben ser distintas y coincidir exactamente en campos/tipos. No es
una matriz *IN ni memoria IBM. Se conserva el indicador opcional de D07BQ/BR;
los demás están apagados. SQL/I/O de archivos no forma parte de este enlace.

RowSelection::Selected elige la selección recibida, None no carga fila e
Index(n) solicita una explícita. SELECTED se conserva aunque se procese otra.
Índice inválido o fila explícita sobre CA/sin subfile falla antes del programa.
No se ejecuta implícitamente una vez por fila. CF carga principal y fila elegida;
CA sólo control, conservando los valores iniciales declarados en las DS de datos.
Cada ejecución es nueva: el ejemplo demuestra777.77 para CA después de CF, sin
entregar su borrador inválido ni fabricar un registro de entrada.

El header C generado usa el mismo validador/lectores D07BR y ABI RPG existente.
UINT32_MAX elige Selected,65535None y otro valor una fila. Se prepara todo antes
de invocar y se publica el registro completo al final. Error conserva output y
written; diagnostic mantiene la excepción del ABI existente. Admite entrada/
salida en el mismo buffer. Prefijo hasta28caracteres por namespaces anidados,
hasta256entradas/salidas y enlace estático con igual toolchain/target. No identidad
o autoridad de programa instalado. Rendimiento a capacidad máxima no calificado.

## Build y herramientas

ResponseBuild compone RecordBuild, DS de control, referencia de fila opcional,
capacidad y contrato lógico de respuesta. L400RPGRESPONSE1 incluye el manifiesto
RecordBuild anterior y descriptor canónico L4DRSP1 de layouts/capacidad/metadata
completa de teclas. CF→CA o cambio de indicador se rechaza al recargar aunque
los campos mantengan layout. Sólo acepta principal/fila del mismo DSPF candidato;
resuelve/recompila antes de emitir. Límite compuesto262144bytes, sin offsets o
rutas suministradas implícitamente. Es compatibilidad lógica, no firma/generación
instalada. El header usa el DDS actual validado: comentarios/posiciones no son
identidad del artefacto ni garantizan headers byte-idénticos tras cambiarlos.

rpg-record-build conserva capture/check/emit y añade:

```text
response-capture --program LIB/PGM --source PATH
  --input Main=LIB/DISPLAY/FORM --output Result=LIB/REPORT/RESULT
  --control Reply [--row Line=LIB/DISPLAY/ROW --max-rows 1..4096]
  --file DDS_MANIFEST [--file ...]
response-check --manifest RESPONSE_BUILD --file DDS_MANIFEST [--file ...]
response-emit --manifest RESPONSE_BUILD --prefix name --part header|rust
  --file DDS_MANIFEST [--file ...]
```

l400-format-bindgen añade --kind dspf-response para el header/COPY D07BR, con
--format/--prefix, pareja opcional --row-format/--max-rows y las mismas opciones
--language/--part. Los modos dspf/prtf siguen iguales. Opciones inválidas fallan
antes de stdin; se emite sólo después de validar modelos. Fuente64KiB, archivos
256KiB, agregado8MiB y hasta256candidatos, como antes. No *LIBL o catálogo instalado.

## Evidencia y límites

```sh
cargo test --locked --offline --manifest-path rpg_frontend/Cargo.toml
cargo test --locked --offline --manifest-path rpg_frontend/native_example/Cargo.toml
cargo test --locked --offline --manifest-path format_bindings/Cargo.toml
cargo run --locked --offline --manifest-path rpg_frontend/Cargo.toml --example dds_response
```

PASS279Rust:186frontend,50nativo con features por defecto,43bindings;14tests
nuevos, cero fallos/ignorados en este conjunto. Clippy all-targets -D warnings y
formato de los tres crates PASS. No dependencias/locks nuevos; grafos sin libl400.

La Session DSPF real D07BR produce CF17/18/CA12. RPG usa A2/QTY5 y calcula
9007199254740997.09; fila explícita A1 produce9007199254741002.54, sin fila
9007199254740992.04, CA conserva777.77, CF18 indicador0. Cada variable y registro
se comparan byte por byte con el programa generado y compilado. Se prueban
subfile vacío/ausente, selección separada, tipos, rechazo antes del cuerpo,
manifest/CLI→API, cambios de teclas con layout idéntico y entradas no canónicas.

Dos puentes C compilados con warnings como errores llaman al mismo RPG nativo,
con/sin subfile. Ocho casos exitosos ejecutan15comprobaciones cada uno: mínimo
120controles C, alias entrada/salida y rechazos de argumentos/capacidad/wire/fila
sin salida parcial. El log inicial del puente con filas imprime90; la batería
final incluye el puente sin filas. No mock del resultado ni aceptación instalada.
Los41controles GnuCOBOL de D07BR no se repitieron: el CLI emite los mismos COPY
que la API probada. Sin nueva calificación XML, motor SQL/Db2, ARM64/rootfs/ISO/full.

## Siguiente objetivo original

R09/R10: validación de aplicación multilenguaje antes de cerrar CF. Hoy
dspf_compiler/src/session.rs exige FnOnce(&Submission)→Vec<FieldError> en
submit_with/function_with; los bindings transportan respuestas exitosas. Falta
que lógica RPG/C/COBOL devuelva errores por campo/ID al validador, conserve
borradores/página/foco y cierre sólo después de corregirlos. Es una brecha del
ciclo de formularios, independiente en el modelo; necesita un contrato de
resultado validado y no se implementa aquí. No otra variante cosmética de CLI.

Quedan DDS general/condicionamiento/SFLCTL, lenguaje/ABI y faltantes originales
de recursos/datos/mensajes/administración. EXFMT/WRITE/CRTDSPF/CRTPRTF, PDM/SEU
completo, CALL/jobs/historial/spool instalados y persistencia/recuperación
dependientes de F09 siguen pendientes: no se extrae/desactiva su circuito.
F09/cinco archivos y ensayos intactos; SLS/TIMI excluidos; Db2 objetivo pendiente,
PostgreSQL soporte actual. No aceptación R09/R10/F07 o sistema completo. Todo en
Cloud, sin Andrex, nuevas lecturas denegadas, backups, host/credenciales/permisos,
PR, merge, tags, Actions o despliegue.
