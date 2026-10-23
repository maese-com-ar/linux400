# D07CM: depuración de cuerpos RPG/SQL y preparación native-musl

Base D07CL: `e2723c6016e4ec0ec88cecacb8cdc29c89524af4`, 23/10/2026.
Requisito original R08/F07: depuración de fuente con breakpoints, pasos,
variables y contexto. El ejecutor RPG/SQL y Session ya existían, pero el
debugger sólo admitía programas puros o registros de trabajo. No se agrega
sintaxis SQL ni un backend, store o contexto alternativo.

## Desarrollo funcional

[SqlProgram](../../rpg_frontend/src/sql/mod.rs) expone debug_sites, debug_with y
debug_with_records. Las instrucciones EXEC SQL, incluidas declaraciones,
cursores y control transaccional, tienen sitios antes de su ejecución. Se usa
el mismo Engine, dispatcher, scope de hosts, CRUD y presupuesto que la ejecución
ordinaria; ésta conserva debug=None. No se vuelve a ejecutar una instrucción
para mostrar su resultado. Los pasos into/next/out y breakpoints existentes
sirven también en procedimientos y bucles SQL.

SqlReport conserva globals finales/parciales y SqlStatus::Failed(BodyError<E>),
con el error original del dispatcher y su ubicación. La proyección visual crea
un diagnóstico de presentación sin consumir ni sustituir el error tipado.
SQLSTATE y los indicadores NULL siguen siendo hosts explícitos, no variables
inventadas por el debugger. Los snapshots son datos propios de sólo lectura.

[Embedded::debug_body](../../sql_session/src/embedded.rs) conecta el controlador
a la misma Session y mapa de cursores. Comparte con execute_body la validación
del host de estado y el dispatch de SQLSTATE/aliases, sin cambiar su semántica.
Devuelve el resultado tipado y las instrucciones completadas reales del binding.
Ending, error o límite de pasos no agrega CLOSE, COMMIT, ROLLBACK, reintento ni
reconexión. Los recursos abiertos quedan en el binding y pueden entregarse por
into_cursors, como antes. No se pretende atomicidad entre SQL y filas en memoria.

[SqlDebugger](../../source_tools/src/debugger.rs) requiere SQLRPGLE explícito;
el modo combinado requiere todos los InputFile validados antes del inicio.
El caller aporta su dispatcher; el adaptador no abre conexiones. La vista real
comparte navegación, breakpoints, variables y pila; en modo combinado muestra
también flags de archivo. Verifica el buffer completo y las entradas antes de
ejecutar, y una vista terminada no repite o reanuda la invocación. Pure RPGLE e
IoDebugger conservan sus perfiles anteriores, sin habilitar SQL implícitamente.

## Pruebas y uso reproducible

```sh
cargo test --locked --offline --manifest-path rpg_frontend/Cargo.toml
cargo test --locked --offline --manifest-path source_tools/Cargo.toml
cargo test --locked --offline --manifest-path sql_session/Cargo.toml
cargo test --locked --offline --manifest-path rpg_frontend/native_example/Cargo.toml
```

El [fuente de ejemplo](../../rpg_frontend/examples/debug_sql.rpgle) declara un
cursor, inicia una transacción, recorre filas desde un procedimiento con hosts
locales/NULL, acumula decimales, cierra el cursor y confirma explícitamente.
Con las respuestas sintéticas 2, NULL, 5 y EOF produce Total=7.00: nueve
instrucciones del binding, ocho operaciones del driver. DECLARE no envía SQL.
Las pruebas comparan también el recorrido depurado y el ordinario.

PASS: **467 tests Rust** (242 frontend, 112 SourceTools, 57 Session y 56 del
ejemplo nativo), **15 nuevos**; Clippy all-targets de los tres componentes
modificados, formato y compilación de integración os400-tui. El ejemplo nativo
ejecuta sus regresiones ordinarias con la toolchain GNU ya instalada; no se
ejecuta un compilador musl nuevo ni el entrypoint de un programa instalado.

Los tests nuevos comprueban NULL y hosts locales, pausas antes del SQL, paridad
de efectos, fin antes de COMMIT/FETCH, cursor/transacción conservados al terminar,
errores tipados con estado/efecto/ubicación, presupuesto, guards de buffer/frame
y el widget combinado con CRUD de memoria real. Se corrigió un nombre de campo
incorrecto del fixture (steps, no max_steps); las regresiones finales pasan.

**SQL del driver es sintético**, sin motor real ni endpoint. No equivale a
aceptación de PostgreSQL/Db2. Tampoco se ejecutó terminal, PDM/SEU, CALL o
debugger instalado. R08 general, depuración nativa/multilenguaje y autoridades
del programa catalogado siguen parciales. F09 y sus cinco archivos se preservan
sin ejecutar su código pendiente, su ensayo o una operación equivalente.

## Inspección oficial musl completada, sin instalación ni ejecución

Actualización posterior: [D07CN](D07CN-seu-load-and-apk-signatures.md) completó
la verificación de firmas APK y su cadena. Las menciones «firma no verificada»
debajo describen el cierre histórico D07CM. Instalación/ejecución aún pendientes.

La aclaración posterior del encargo autoriza descargar e inspeccionar archivos
públicos oficiales; reemplaza la espera de aprobación para esa preparación de
D07CL. Instalación y ejecución de software nuevo siguen separadas.

Los tres archivos Rust 1.99.1 fijados en la
[propuesta](../plan/native-musl-provision-proposal-20261023.json) se descargaron
desde static.rust-lang.org: **162591252 bytes**, SHA256 exactos. Se revisaron
224 cabeceras tar antes de extraer: 188 archivos regulares, sin enlaces,
paths absolutos/traversal, especiales o setid. Su contenido regular expandido
suma 803668934 bytes. Se inspeccionaron 22 ELF con el readelf ya instalado y se
leyeron install.sh/components/manifest.in como texto. No se ejecutaron.

Hallazgo real: rustc y Cargo son ELF musl dinámicos y piden
`/lib/ld-musl-x86_64.so.1`. Rustc requiere su librustc_driver y libc.so; el driver
y Cargo requieren además libgcc_s.so.1. Los tres archivos Rust no incluyen ese
runtime dinámico; la libc.a/CRT self-contained de stdlib sirve al enlace, no
reemplaza el loader del compilador. El loader falta en las rutas del host
acotadas que se revisaron. No se cambió /lib, el host ni su configuración.

Para concretar la propuesta se leyó el índice oficial Alpine v3.24/x86_64,
acorde al build base del proyecto, y se inspeccionaron dos APK públicos:
musl 1.2.6-r3 y libgcc 15.2.0-r5, **495814 bytes** combinados. Se fijaron sus
SHA256, se verificó el digest de control Q1 del índice y el datahash del payload,
y se inspeccionaron sus ELF. El libgcc de ese paquete requiere
libc.musl-x86_64.so.1; el payload musl contiene el loader y su enlace interno.
**La firma APK no está verificada**: se documenta origen HTTPS/digests, sin
atribuirle aceptación firmada. No se ejecutó APK, scripts o payloads.

La propuesta actual describe exactamente la siguiente operación pendiente:
ensamblar los 152 archivos de manifest.in y el runtime en prefixes privados,
sin install.sh/ldconfig ni cambios globales; luego ejecutar únicamente rustc
-Vv y cargo -V mediante el loader privado y rutas de bibliotecas explícitas.
Incluye los argv completos y hashes. **No se hizo esa instalación o ejecución.**
Sysroot, linker, proc macros, build native-musl y release siguen sin calificar;
una ruta propuesta no es evidencia de que funcione ni autorización para eludir
una denegación. La recepción de HTTP200 no se presenta como cuota futura.

Se conservan sólo los cinco archivos comprimidos fijados. Se reconstruyeron
independientemente los 190 archivos extraídos desde ellos y se verificó cada
hash antes de retirar esa copia redundante. Dependencias ELF, manifiestos y
hashes permanecen en la evidencia local. No se generan bundles ni backups
en Space/Biblioteca.

Db2, PF/LF persistentes del enlace RPG, aceptación instalada/ISO/full/ARM64
continúan pendientes. SLS/TIMI excluidos; Code for IBM i y TN5250 son features
futuros, fuera del cierre actual. Misma WIP/PR17 draft/develop, sin PR edits,
merge, tags, Actions, cambios de credenciales o trabajo en Andrex.
