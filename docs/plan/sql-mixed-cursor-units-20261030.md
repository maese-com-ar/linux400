# Cursores SQL mixtos y transacciones: unidad local — 30/10/2026

**65 pruebas Rust locales PASS**, incluidas tres regresiones nuevas sobre la
misma fachada SQL con cursores typed/raw. [Recibo](sql-mixed-cursor-units-20261030.json).
Es validación unitaria con driver de protocolo, sin motor SQL, socket, servicio,
password o imagen nueva. G06 real conserva su resultado parcial anterior.

Los nuevos casos en [resources/mixed.rs](../../sql_session/tests/resources/mixed.rs)
comprueban COMMIT y ROLLBACK explícitos invalidando ambos tipos y sus aliases;
BEGIN posterior no revive handles ni reutiliza ordinales. Un error backend23505
conserva SQLSTATE y el estado fallido, bloquea FETCH/COMMIT sin enviar operaciones
y exige un ROLLBACK explícito. Un COMMIT incierto08006 conserva el efecto Unknown,
cuarentena ambos tipos, mantiene los hosts y no envía retry/CLOSE/controles desde
Drop. Son cursores **SQL WITHOUT HOLD**, no una nueva regla sobre cursores de
registros L400RCD. El código de producción ya cumplió los contratos; no se inventó
un bug o alteró su semántica para obtener un cambio de producto.

Desglose:49 resources (46 previos+tres nuevos),12 contract,3 raw_shared y una
unidad de biblioteca con features default. No sumar a los65 anteriores con
libpq, que tenían composición diferente, ni a los siete vectores G06 reales.

Se compiló fuente SQL-session actual en un directorio privado estable con rustc
1.99.1, opt0/debug0/strip-debuginfo y el rlib RPG9f4a exacto del grafo Cargo-dev
previamente calificado. No se reconstruyó RPG o el núcleo, copió un ELF/SDK,
falsificó fingerprints o presentó el enlace privado como Cargo normal. Clippy
directo estricto del target resources y rustfmt del módulo nuevo PASS; no es
Cargo Clippy all-targets. El primer intento estricto pidió declarar cfg(test);
se añadió check-cfg(test), conservando -D warnings y su log, sin output de
biblioteca previo que reemplazar.

Presupuesto propio24MiB y piso final5,625GiB; reserva2GiB/stop3GiB y guards
anteriores intactos. Pico muestreado17.309.696B; máximo observado incluyendo
cierres de comando/final17.313.792B. Final6.063.079.424B (~5,65GiB). La
reconciliación conserva ambos valores; no atribuye al sampler una medida del
pico absoluto. Nuevas pruebas reutilizan dependencias y mantienen nombres
estables, sin otra poda o bundle completo.

La variante RPG70833 ausente sigue pendiente. Un rlib equivalente ocupa unos
48,85MB y excede el margen restante sobre el próximo preflight; restaurarlo ahora
forzaría otra decisión de capacidad. No se copió otra variante bajo ese nombre,
rebajó perfil/guard o atribuyó PASS root-default/release. El runtime Cargo CL/dev
anterior conserva su hash, con fuentes de producción sin cambios.

## Nueva ventana G06 propuesta, no ejecutada

La receta separa preparación de fuentes y aceptación de datos. Un preflight
sin DB compila el PGM propio **antes de descargar PG**, bajo los límites de
compilación del servicio. Observa el cierre durable del job antes de detener ese
runtime, conserva inodo/hash y arranca luego con PG en el mismo namespace nuevo.
No libera ni reconecta el job de datos para publicar; los jobs de aceptación
nacen después. Un fallo de preflight termina antes de adquirir imagen/password.

Una adquisición de la imagen oficial fijada, Unix privado con network none,
readiness final PID1+pg_isready, reglas SCRAM verificadas. Datos/transacciones/
SQLSTATE se ejecutan antes de CALL, para conservar cobertura independiente ante
un gate de admisión. Los helpers fueron separados y dos regresiones Python PASS;
la nueva secuencia completa en vivo y el preflight nativo siguen **sin ejecutar**.

Nueva propuesta privada exacta: **12min** con un solo reloj, trabajo detenido a
10min y ventana final de limpieza/readback. Inicial≥5,625GiB y recheck antes del
pull, crecimiento≤2,5GiB, reserva2/stop3 y final≥5,5GiB; /tmp≥1GiB, fixture≤512MiB,
evidencia≤8MiB. Sin Cargo pesado ni otra eliminación de artefactos. Mantiene
SCRAM sintético efímero y limpieza sólo de recursos propios nuevos. Requiere
**nueva aprobación específica**; la ventana anterior está cerrada y no se reutiliza.

Sin nuevo runtime/PG real, root-default/release, CI, merge o deploy. Aceptación
de CALL/cursor/COMMIT/ROLLBACK/SQLSTATE real y preliminar completo pendientes.
