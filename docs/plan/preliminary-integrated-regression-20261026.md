# Regresión integrada de la preliminar — 26/10/2026

Código de partida comprobado: **8ce10de5779a7d7bf5bb2b8798d94c3da4989f37**,
después de D07ET–D07FG, D13F y D04C. Este corte valida el conjunto acumulado;
no agrega otra capacidad. **944 pruebas Rust y 12 controles CLI PASS**, cero
fallos o ignoradas en las ejecuciones finales seleccionadas. No es la suite
global ni la aceptación de Linux/400. Los resultados, comandos literales, hashes
de stdout y los 159 nombres exactos de casos del core están en el
[recibo consolidado](integrated-regression-20261026.json).

La única corrección es el lockfile autónomo de
`format_bindings/native_validation`: la primera ejecución `--locked` falló antes
de compilar porque faltaban las dependencias transitivas actuales del frontend.
Se regeneró **offline**, sin cambiar manifiestos ni versiones de paquetes locales.
Las once entradas de registro añadidas tienen exactamente las versiones y checksums
ya presentes en el lock raíz. La repetición `--locked` y Clippy estricto de todos
los targets de ese paquete pasaron. No se cambió código Rust ni el lock raíz.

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
| `l400 --lib`, siete módulos completos enumerados abajo | features nativas combinadas | 86 |
| `l400 --lib`, `service::activation::binder::imports::resources::` completo | mismo binario nativo combinado | 73 |
| `l400 --bin l400cmd journal_cli_tests` | default, sólo formateadores JRN | 2 |
| `os400-tui --lib`, `journal_view_tests` y `screens::ptf_maintenance::` | default, TestBackend | 8 |
| CLI real `test_ptf_content_review.py` | inspector readonly de archive propio | 12 controles aparte |

Los 86 casos comparten un solo proceso y reúnen estos módulos sin repetir casos:
`rpg_records::tests::`, `cobol_records::tests::`,
`service::compile::cobol_records::tests::`,
`service::own_services::preliminary::tests::`, `journal::tests::`,
`postgres::journal::tests::` y `ptf::`.
El mismo binario compilado tiene 1355 pruebas disponibles: sólo se ejecutaron
esas 86 y las 73 del árbol de recursos, en dos ejecuciones finitas.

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
python3 scripts/test/test_ptf_content_review.py --binary "$L400_TEST_TARGET/debug/l400-ptf-create" --evidence "$L400_EVIDENCE/cli-inspection.json"
```

`L400_TEST_TARGET` designa la caché privada de build existente; `L400_EVIDENCE`, un
directorio nuevo de recibos. El comando de lint fue `cargo-clippy clippy --offline
--locked --manifest-path format_bindings/native_validation/Cargo.toml --all-targets
-- -D warnings` del toolchain GNU existente. No se ejecutó formato global ni se
atribuyen a esta tanda los lints históricos de otros paquetes.

## Matriz funcional conciliada

«Nativo» identifica código propio realmente compilado y ejecutado. No convierte
el driver de datos sintético en PostgreSQL o Db2. Ninguna fila cierra íntegramente
una familia R01–R15 del [plan original](implementation_plan.md).

| Circuito | Implementación existente y evidencia actual | Simulación o límite del ensayo | Código pendiente / aceptación separada |
| --- | --- | --- | --- |
| Preliminar C/RPG/COBOL, servicios y ABI3 | [D07EV](../architecture/D07EV-concrete-preliminary.md)/[EW](../architecture/D07EW-concrete-native-qualification.md): fuentes concretas fuera de tests, STEP Rust, productores, paquetes, imágenes, loader y composición Host/Runtime reales. Pasan `concrete_c_rpg_images_execute_production_imports_and_keep_jobs_isolated` y `concrete_cobol_composes_real_runtime_executes_and_closes_without_installed_host`; registros, firmas/pins, A3/E2 y estado privado se ejercitan. | SQL sintético, catálogo temporal y eventos finitos. COBOL tiene libcob real y cierre lógico NODELETE, sin prometer descarga. Revisión técnica, integridad y admisión siguen siendo puertas distintas; ningún hash emite Approval. | Proveer builds y revisión exactos del destino, bootstrap/admisión y aceptación instalada. El host/selector sí están conectados en código ([EQ](../architecture/D07EQ-installed-own-resource-entry.md)/[ES](../architecture/D07ES-reviewed-language-embedding.md)); no volver a listarlos genéricamente como inexistentes. No se ejecutó su entrada instalada. |
| SQL/pantalla/contexto del caller | [ER](../architecture/D07ER-authenticated-display-shared-sql.md)/[ET](../architecture/D07ET-shared-data-context.md): transporte/conexiones y sesión única en código. Los 73 casos de recursos prueban préstamos, ownership, catálogo/admisión/revocación, PF/LF, biblioteca, cursores y TX explícitas; `shared_pf_lf_records_dynamic_sql_and_native_app_keep_single_scope` y `application_sql_display_cf_ca_cancel_and_late_revocation_use_real_loans` PASS. | Session real y puertos `data::JobSession` sintéticos en proceso; no `Database::open_job`, dispatcher instalado ni conexión de motor. CF/CA/cancelación son eventos finitos. | Aceptar el transporte autenticado instalado, interacción humana y caller del motor real; la ausencia de esa aceptación no significa ausencia del código compartido. |
| RPG datos | [EX–FD](../architecture/D07FD-rpg-nullable-keys.md): productor genérico CRTRPGPGM, DCL-F, CHAIN/SETLL/READ/READE/WRITE/UPDATE/DELETE, miembros, prefijos, claves/buffers NULL explícitos y cursores SQL con locks/TX del caller. Dos programas distintos y errores se ejecutan como cuerpos nativos; `nullable_prefix_groups_match_in_interpreter_and_native_with_mixed_order_and_local_ds` y `two_native_cursor_record_programs_keep_null_distinct_and_share_caller_transaction` PASS. | SQL, registros, locks y recibos del backend sintéticos. Los cuerpos generados se invocan por el contexto permitido; no se ejecutan los main instalados. | Semántica/lenguaje/tipos fuera del perfil siguen parciales, incluido RPG tradicional. Datos persistentes y locks reales del motor/target requieren aceptación; el adaptador finito PF/LF y productor ya existen. |
| COBOL datos + SQL | [FE](../architecture/D07FE-cobol-caller-records.md)/[FF](../architecture/D07FF-cobol-shared-sql-records.md)/[FG](../architecture/D07FG-cobol-context-construction.md): COBREC1/COBRECSQL1, SELECT/FD/FILE STATUS y una sesión/locks/TX; GnuCOBOL real compila y ejecuta dos fuentes, más errores/cancelación/Unknown sin replay. CRTCBLMOD captura fuentes/configuración de sesión, construye e inspecciona Context2. | SQL/almacenamiento sintéticos. El módulo recién construido desde snapshot se inspecciona; su cuerpo no se ejecuta en ese caso de constructor. | **Falta código** de entrada/selección instalada del nuevo perfil Context2 sobre el préstamo retenido/libcob y retorno lógico. `SQLPREFIX/run_v1` son ABI1; no sirven para fingir Context2. ABI2 de COBREC es distinta de ABI2 de servicios y del carrier ABI3. No falta implementar desde cero el productor ni snapshot/descriptor. |
| DDS, PRTF, spool, SEU/PDM | Suites completas de parsers/modelos/render/bindings/source_tools y ORDAPP en memoria; validadores C/GnuCOBOL/RPG ejecutados. Reportes, creadores/catálogo y glue existentes documentados en D07CX–DC; navegación/referencias/builds locales presentes. | Render en buffers/TestBackend, aplicación en memoria y catálogo privado; no terminal humana ni impresión física. Esta tanda no ejecuta SEU/PDM instalados. | DDS condicionado/opciones/indicadores/SFLCTL y compatibilidad general siguen incompletos; faltan reglas primarias suficientes, no se inventan tras403. Spool/destinos/retención operativos completos y aceptación instalada separados. |
| PTF y observación JRN | [D13F](../architecture/D13F-ptf-content-review.md): archive real canónico propio, CRC/digests/modos/destinos completos, inspector CLI e inventario/TUI reales. [D04C](../architecture/D04C-journal-page-validation.md): página completa/lookahead y decoder/pager JRN validados con metadatos finitos. Guards y planificación PTF puros, sin aplicación de paquetes. | Las filas JRN son sintéticas; no se consulta PostgreSQL ni se ejecutan payloads PTF. `UNSIGNED/UNVERIFIED/NOT_AUTHORIZED` permanecen explícitos. | Firma/envelope/algoritmo/trust/key lifecycle no definidos; no hay verificación criptográfica ni apply/remove operativo. Tampoco cierre global de JRN/JRNRCV, rotación/retención, guardar/restaurar o recuperación. No se crean estados UNKNOWNKEY/REVOKED/EXPIRED ficticios. |
| Objetos/autoridades, jobs/colas/subsistemas y recursos/mensajes | Componentes catalogados/NSS/autoridades, prioridad/aging/colas, pools lógicos, áreas/DTAQ y mensajes existen; [corte por familias](development-cut-20261024.md). Se preservan, pero sus suites mixtas no se recalifican en este corte. | Modelos/fixtures históricos no acreditan enforcement, concurrencia multiUID o recursos físicos del host. | Lifecycle/precedencia AUTL, integración de registro17/sidecars, administración/retención/log operacional y garantías generales siguen parciales. Provisión/join/enforcement físico de pools **no implementados**, guard `require_physical_backend` conservado. No atribuir todo esto a F09. |
| Motor y plataforma | D1 aporta interfaces/orquestación y soporte PostgreSQL actual. [Db2](db2-driver-prerequisites-20261024.md) sigue siendo objetivo pendiente, no opcional por conveniencia. Esta regresión es GNU x86-64, Rust 1.99 y GnuCOBOL 3.2 existentes. | Ningún motor SQL real, ARM64 o Alpine ejecutado. Se conserva aviso libcob/libxml212/209; XML NOT_RUN. | Driver Db2 real aún ausente: SDK exacto, hash/LI/LA/notices, contrato API y compatibilidad de destino pendientes. Adquirir o aceptar términos no está autorizado. La calificación musl histórica de componentes no certifica esta combinación ni ISO/full. |

## Pendientes de preliminar y límites

El candidato concreto existente puede ejecutarse **en aislamiento GNUx86-64**,
con la evidencia nativa anterior y la regresión actual. Para una preliminar
instalada faltan el set revisado/provisión de destino y su aceptación real,
el motor requerido y la plataforma. El perfil COBOL combinado más reciente tiene,
además, la entrada Context2 todavía sin implementar: no se presenta como sólo
falta de permisos de prueba. El sistema completo conserva los desarrollos
generales enumerados en la matriz; esta tanda no amplía esos contratos.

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

Se reutilizó una caché, sin borrar ni comprimir archivos en esta tanda. Presupuesto:
8 MiB de crecimiento de workspace y 2 GiB de `/tmp`, reservas256 MiB y 1 GiB
respectivamente, un trabajo Cargo y un hilo. Al terminar las pruebas quedaban
479,35 MiB libres en workspace (223,35 MiB sobre reserva) y 2877,19 MiB en `/tmp`;
crecimiento aproximado 1,46 MiB y 1401,09 MiB, dentro de ambos límites.
Los recibos locales guardan mediciones por comando y resultados inicial/final.
Se preservan base exacta, las 32 piezas previas, `.a.gz`, cinco archivos F09 y
trabajo ajeno; el cierre añade sólo un delta fuente con prueba de restauración.
La cadena/base son necesarias: no se afirma recuperación independiente del Cloud.
