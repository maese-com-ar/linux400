# Regresión integrada final de la preliminar — 26/10/2026

Código productivo calificado: **fe579fa8b4da6e7b1b7d2aa23a400b592539e8bc**,
incluyendo D07FH Context2 y D05DC consultas calificadas. **974 pruebas Rust PASS**,
cero fallos finales o ignoradas en los perfiles seleccionados. CLI COBOL: dos
módulos Context2 construidos/inspeccionados y diez rechazos esperados. CLI PTF:
doce controles readonly PASS. No es la suite global ni aceptación instalada.
[Recibo final con comandos, fuente, hashes y 182 casos core exactos](integrated-final-regression-20261026.json).
El [recibo previo de 944 casos](integrated-regression-20261026.json) conserva su
fuente y fecha; no se suma a estos resultados ni reemplaza evidencia nueva.

El único cambio de esta tanda está en el **test** `rpg_frontend/tests/sql_records.rs`.
El frontend podía rechazar flags inválidos antes de consumir stdin: el test
fallaba por BrokenPipe en vez de observar la respuesta. Se espera ahora la salida
normal del hijo y sólo se admite BrokenPipe si terminó con error; cierre prematuro
con éxito y demás errores de escritura fallan. Los casos positivos siguen
exigiendo éxito y el módulo completo exacto; los negativos, fallo y stdout vacío.
El primer intento quedó preservado (267 casos PASS y uno FAIL antes de abortar
el resto); la suite frontend completa 294 y su Clippy estricto pasaron tras el fix.
No se cambió parser, CLI, ABI, runtime, permisos, locks o semántica transaccional.
No se añadieron capacidades o contratos. El lock DDS corregido en el cierre
previo pasó aquí `--locked` sin otro cambio de dependencias.

## Suites ejecutadas

Todos los comandos Cargo de pruebas usaron `--offline --locked`, un trabajo y
`-- --test-threads=1`. «Completa» significa todos los targets de pruebas y doctests
del paquete con las features indicadas, no todas las combinaciones ni el producto.

| Paquete / selección | Perfil | PASS |
| --- | --- | ---: |
| `rpg_frontend/Cargo.toml` completo | `native-cobol-producer-tests` | 294 |
| `sql_session/Cargo.toml` completo | default, sin driver libpq | 60 |
| `rpg_frontend/native_example/Cargo.toml` completo | `cobol-sql-native` | 76 |
| `source_tools/Cargo.toml` completo | default | 126 |
| `prtf_compiler/Cargo.toml` completo | default | 38 |
| `dspf_compiler/Cargo.toml` completo | default | 52 |
| `format_bindings/Cargo.toml` completo | default | 64 |
| `format_file/Cargo.toml` completo | `program-config` | 23 |
| `dspf_tui/Cargo.toml` completo | default | 18 |
| `examples/order_entry_memory/Cargo.toml` completo | default | 16 |
| `format_bindings/native_validation/Cargo.toml` completo | default, C/COBOL/RPG propios reales | 3 |
| `l400-ptf-create --lib` completo | sólo biblioteca verificadora | 5 |
| `l400 --lib`, módulos completos enumerados abajo | un proceso, features nativas combinadas | 182 |
| `cob400c --test sql_module` | `native-sql-tests`, sólo este target, no `job_sql_native` | 5 |
| `l400 --bin l400cmd journal_cli_tests` | default, sólo formateadores JRN | 2 |
| `os400-tui --lib`, `journal_view_tests`, `screens::ptf_maintenance::` y `qualified_preview_tests` | default, TestBackend | 10 |
| CLI real `test_ptf_content_review.py` | inspector readonly de archive propio | 12 controles aparte |
| CLI real COBRECSQL1 | dos fuentes, símbolos/ABI/artefactos inspeccionados | 2 módulos y 10 rechazos aparte |

Los 182 casos core se ejecutaron en un único proceso, sin casos duplicados:
`rpg_records::tests::`, `cobol_records::tests::`, `service::compile::modules::`,
`service::compile::cobol_records::tests::`, `service::own_services::preliminary::tests::`,
`journal::tests::`, `postgres::journal::tests::`, `ptf::`,
`service::activation::binder::imports::resources::`,
`service::job_queue_view::tests::` y `service::job_queue_budget_view::tests::`.
El binario tiene 1363 pruebas disponibles; las demás no se ejecutaron.
La suite ABI1 adicional de CLI compila módulos propios con GnuCOBOL y ejecuta
un caller C finito; no selecciona el target que ejecuta un main de producto.

Se construyó ese binario mediante:

```sh
cargo test --offline --locked -p l400 --lib --features native-cobol-record-tests,native-rpg-record-program-tests,native-service-resource-cobol-image-tests --no-run --message-format=json
```

Después se invocó el ejecutable exacto emitido por Cargo, con los filtros del
recibo, `--test-threads=1 --nocapture`. El frontend utilizado como generador se
fijó por artefacto actual de Cargo y SHA; no se eligió una biblioteca por glob.
`cob400c` y `l400-ptf-create` se reconstruyeron desde este HEAD antes de usarlos.
El script CLI ejecutado fue:

```sh
python3 scripts/test/test_ptf_content_review.py --binary "$L400_TEST_TARGET/debug/l400-ptf-create" --evidence "$L400_EVIDENCE/ptf-inspection.json"
```

`L400_TEST_TARGET` designa la caché privada de build existente; `L400_EVIDENCE`, un
directorio nuevo de recibos. El lint nuevo fue `cargo-clippy clippy --offline --locked --manifest-path
rpg_frontend/Cargo.toml --all-targets --features native-cobol-producer-tests
-- -D warnings`, y formato sólo del test tocado, ambos PASS. Los cierres D07FH/
D05DC conservan los lints estrictos de core/consola para la misma fuente productiva;
no se atribuyen como ejecuciones nuevas. No se ejecutó formato global.

## Matriz funcional conciliada

«Nativo» identifica código propio realmente compilado y ejecutado. No convierte
el driver de datos sintético en PostgreSQL o Db2. Ninguna fila cierra íntegramente
una familia R01–R15 del [plan original](implementation_plan.md).

| Circuito | Implementación existente y evidencia actual | Simulación o límite del ensayo | Código pendiente / aceptación separada |
| --- | --- | --- | --- |
| Preliminar C/RPG/COBOL, servicios y ABI3 | [D07EV](../architecture/D07EV-concrete-preliminary.md)/[EW](../architecture/D07EW-concrete-native-qualification.md): fuentes concretas fuera de tests, STEP Rust, productores, paquetes, imágenes, loader y composición Host/Runtime reales. Pasan `concrete_c_rpg_images_execute_production_imports_and_keep_jobs_isolated` y `concrete_cobol_composes_real_runtime_executes_and_closes_without_installed_host`; registros, firmas/pins, A3/E2 y estado privado se ejercitan. | SQL sintético, catálogo temporal y eventos finitos. COBOL tiene libcob real y cierre lógico NODELETE, sin prometer descarga. Revisión técnica, integridad y admisión siguen siendo puertas distintas; ningún hash emite Approval. | Proveer builds y revisión exactos del destino, bootstrap/admisión y aceptación instalada. El host/selector sí están conectados en código ([EQ](../architecture/D07EQ-installed-own-resource-entry.md)/[ES](../architecture/D07ES-reviewed-language-embedding.md)); no volver a listarlos genéricamente como inexistentes. No se ejecutó su entrada instalada. |
| SQL/pantalla/contexto del caller | [ER](../architecture/D07ER-authenticated-display-shared-sql.md)/[ET](../architecture/D07ET-shared-data-context.md): transporte/conexiones y sesión única en código. Los 73 casos de recursos prueban préstamos, ownership, catálogo/admisión/revocación, PF/LF, biblioteca, cursores y TX explícitas; `shared_pf_lf_records_dynamic_sql_and_native_app_keep_single_scope` y `application_sql_display_cf_ca_cancel_and_late_revocation_use_real_loans` PASS. | Session real y puertos `data::JobSession` sintéticos en proceso; no `Database::open_job`, dispatcher instalado ni conexión de motor. CF/CA/cancelación son eventos finitos. | Aceptar el transporte autenticado instalado, interacción humana y caller del motor real; la ausencia de esa aceptación no significa ausencia del código compartido. |
| RPG datos | [EX–FD](../architecture/D07FD-rpg-nullable-keys.md): productor genérico CRTRPGPGM, DCL-F, CHAIN/SETLL/READ/READE/WRITE/UPDATE/DELETE, miembros, prefijos, claves/buffers NULL explícitos y cursores SQL con locks/TX del caller. Dos programas distintos y errores se ejecutan como cuerpos nativos; `nullable_prefix_groups_match_in_interpreter_and_native_with_mixed_order_and_local_ds` y `two_native_cursor_record_programs_keep_null_distinct_and_share_caller_transaction` PASS. | SQL, registros, locks y recibos del backend sintéticos. Los cuerpos generados se invocan por el contexto permitido; no se ejecutan los main instalados. | Semántica/lenguaje/tipos fuera del perfil siguen parciales, incluido RPG tradicional. Datos persistentes y locks reales del motor/target requieren aceptación; el adaptador finito PF/LF y productor ya existen. |
| COBOL datos + SQL | [FE](../architecture/D07FE-cobol-caller-records.md)/[FF](../architecture/D07FF-cobol-shared-sql-records.md)/[FG](../architecture/D07FG-cobol-context-construction.md) y [FH](../architecture/D07FH-cobol-context-entry.md): productor genérico, snapshot/descriptor y selector→Runtime→Job::with_sql→Context2→retorno lógico en proceso. Dos cuerpos GnuCOBOL reales, una fachada retenida y TX/locks del caller. Rechazos de descriptor/ownership/session/cancelación y Unknown sin replay pasan junto con el resto del core. CLI crea dos módulos e inspecciona sus bridges; static_program_binding sigue rechazando el perfil instalado no provisto. | SQL/almacenamiento sintéticos. Los cuerpos ejecutados son los objetos exactos enlazados por build.rs. Los objetos de CLI y del constructor catalogado se construyen/inspeccionan, no se invocan por una ruta instalada. No se inventa Approval desde hashes/punteros. | **Falta código** que una este perfil al set revisado/provisto del embedding de destino y su selección instalada bajo las puertas existentes. El API aislado ya existe; no volver a llamarlo ausente. SQLPREFIX/run_v1 sigue ABI1; Context2 ABI2 de COBREC, servicios ABI2 y resource3 se mantienen separados. |
| DDS, PRTF, spool, SEU/PDM | Suites completas de parsers/modelos/render/bindings/source_tools y ORDAPP en memoria; validadores C/GnuCOBOL/RPG ejecutados. Reportes, creadores/catálogo y glue existentes documentados en D07CX–DC; navegación/referencias/builds locales presentes. | Render en buffers/TestBackend, aplicación en memoria y catálogo privado; no terminal humana ni impresión física. Esta tanda no ejecuta SEU/PDM instalados. | DDS condicionado/opciones/indicadores/SFLCTL y compatibilidad general siguen incompletos; faltan reglas primarias suficientes, no se inventan tras 403. Spool/destinos/retención operativos completos y aceptación instalada separados. |
| PTF y observación JRN | [D13F](../architecture/D13F-ptf-content-review.md): archive real canónico propio, CRC/digests/modos/destinos completos, inspector CLI e inventario/TUI reales. [D04C](../architecture/D04C-journal-page-validation.md): página completa/lookahead y decoder/pager JRN validados con metadatos finitos. Guards y planificación PTF puros, sin aplicación de paquetes. | Las filas JRN son sintéticas; no se consulta PostgreSQL ni se ejecutan payloads PTF. `UNSIGNED/UNVERIFIED/NOT_AUTHORIZED` permanecen explícitos. | Firma/envelope/algoritmo/trust/key lifecycle no definidos; no hay verificación criptográfica ni apply/remove operativo. Tampoco cierre global de JRN/JRNRCV, rotación/retención, guardar/restaurar o recuperación. No se crean estados UNKNOWNKEY/REVOKED/EXPIRED ficticios. |
| Objetos/autoridades, jobs/colas/subsistemas y recursos/mensajes | Componentes catalogados/NSS/autoridades, prioridad/aging/colas, pools lógicos, áreas/DTAQ y mensajes existentes; [corte por familias](development-cut-20261024.md). [D05DC](../architecture/D05DC-qualified-job-views.md) agrega Registry→proyección→tabla→preview WRKJOBQ, biblioteca/nombre+OBJID, con dos colas homónimas, presupuesto y compatibilidad legacy. Se ejecutan codec/decoders/render reales. | Preview sin SessionContext ni transporte. No afirma autoridad actual, procesos, RSS o memoria física; F5 redibuja el mismo snapshot y ningún control envía comandos. Las otras suites mixtas de estas familias no se ejecutan ni certifican aquí. | **Falta código** operativo para registro17/servicios/comandos que escriben y migración coordinada de sidecars; la consulta readonly ya existe. AUTL, administración/retención/log operacional siguen parciales. Provisión/join/enforcement físico de pools no implementados, require_physical_backend conservado. No atribuir todo a F09 ni activar17 por un render. |
| Motor y plataforma | D1 aporta interfaces/orquestación y soporte PostgreSQL actual. [Db2](db2-driver-prerequisites-20261024.md) sigue siendo objetivo pendiente, no opcional por conveniencia. Esta regresión es GNU x86-64, Rust 1.99 y GnuCOBOL 3.2 existentes. | Ningún motor SQL real, ARM64 o Alpine ejecutado. Se conserva aviso libcob/libxml212/209; XML NOT_RUN. | Driver Db2 real aún ausente: SDK exacto, hash/LI/LA/notices, contrato API y compatibilidad de destino pendientes. Adquirir o aceptar términos no está autorizado. La calificación musl histórica de componentes no certifica esta combinación ni ISO/full. |

## Estado terminal y próximos impedimentos

El subconjunto existente queda calificado **en aislamiento GNU x86-64** para los
recorridos ejecutados. No se observaron divergencias entre contratos de frontend,
CLI, módulos nativos, Context2, recursos retenidos y consultas calificadas.
Esto no prueba una cadena instalada completa: construcción/inspección de módulos
CLI, entrada enlazada de fixture y despacho instalado son selecciones distintas.

La tanda queda cerrada; no se inicia otro frente. Impedimentos concretos:

1. **Código restante:** conectar Context2 al embedding revisado/provisto y entrada
   instalada; completar operación/servicios escritores del registro calificado y
   migración coordinada de sidecars. No se modificaron ni ejecutaron en este corte.
2. **Motor/insumos:** driver Db2 real aún ausente; cliente/SDK exactos, hash y
   LI/LA/notices, contrato API y compatibilidad de destino no acreditados. El driver
   sintético y el soporte PostgreSQL actual no reemplazan ese objetivo.
3. **Definición/desarrollo general:** DDS condicionado/SFLCTL necesita reglas
   primarias completas accesibles; PTF firmado necesita formato/algoritmo/trust y
   lifecycle de claves estables. AUTL, pools físicos, retención/log operacional,
   journal/recuperación global y perfiles fuera de los subconjuntos siguen parciales.
   No se inventaron reglas ni se reintentaron fuentes 403.
4. **Aceptación, distinta del desarrollo:** set de builds/dependencias y admisión
   del destino, autenticación→aplicación/CALL→datos/pantalla→batch→instalación→
   persistencia/reinicio, ISO/full/ARM64 y plataforma Alpine/musl. Tener comandos,
   código de conexión o SignOn histórico no acredita ese circuito completo.

NOT_RUN: runtime/JobSession/Worker/CALL instalados, main instalados, transporte
humano/STRSQL, motor real/Db2, F09/historial/crash/recovery, host/cgroups/multiUID,
eBPF/ZFS/RestrictSUIDSGID real ARM64, instalación/persistencia/reinicio/ISO/full,
Oracle y XML. El ensayo original F09 permanece denegado y no se reconstruye ni
reformula; no se dispone del evento original exacto para justificar un retry.
El query journal requiere un motor real para aceptación; se ejecutó únicamente
su unidad pura de bounds, decoder y clientes sobre fixtures.

SLS/LIC/TIMI siguen en análisis, sin implementación inferida. TN5250 real y 100%
Code for IBM i permanecen [futuros diferidos](future-client-features.md), fuera
del cierre actual. No se implementó PTF firmado por inferir un formato de IBM:
su firma de objetos no define por sí sola un envelope de archive Linux/400.

## Recursos y conservación

Se reutilizó una caché y las herramientas existentes, offline/locked, un trabajo
Cargo y un hilo. Presupuesto: 8 MiB de crecimiento de workspace y 1 GiB de `/tmp`,
con reservas 256 MiB y 1 GiB respectivamente. Tras las pruebas: 474,32 MiB libres
aproximados en workspace y 2523,89 MiB en `/tmp`, dentro de ambos límites; el cierre
local registra los bytes finales después del delta fuente/restauración.
No se limpió una caché ni se creó otro backup completo.

Se conservan las 35 piezas previas, base exacta, `.a.gz`, cinco archivos F09 y
trabajo ajeno. El cierre verifica un único delta fuente adicional y reconstrucción
independiente de los inputs calificados. La base y cadena completa en este Cloud
son necesarias: no es una recuperación offsite ni del runtime/historial de F09.
