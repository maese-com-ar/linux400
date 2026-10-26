# D05DC — consultas calificadas y vista previa readonly de JOBQ/SBS

R02/R05/R12, continuación de [D05DB](D05DB-qualified-job-registry.md).
Se cierra el recorrido registro validado → proyección → tabla/decoder → pantalla
de consulta, sin activar esquema17 ni convertir sidecars o datos instalados.

`JobQueueView::from_registry` y `JobQueueBudgetView::from_registry` exigen la
Reference exacta biblioteca/nombre+OBJID. Usan el registro/validador existentes y
sus asociaciones con SBS; un reemplazo o misma cola de otra biblioteca no se
adopta. Los decoders conservan tablas/columnas y comparación del target esperado.
Se admite nombre calificado explícito en ambas proyecciones, sin búsqueda LIBL,
case folding, QTEMP o mezcla de cola calificada y subsistema sin calificar.

Las tablas legacy conserva nombres simples en configuración y `QSYS/nombre` en
presupuesto. La tabla calificada de consulta conserva `LIB/nombre` completo, sin
anteponer otro QSYS. La lectura del codec16 puede proyectarse como QSYS por el
contrato D05DB; esto no reescribe16 ni obliga al scheduler a admitir17.

`WrkJobQueue::from_registry` consume esas tablas a través de los mismos decoders
y render existente. Es una **vista previa explícita del snapshot**, sin
SessionContext ni transporte. Muestra biblioteca/cola/OBJID, SBS/SBSID, flags,
límites lógicos y presupuesto/reservas de AS declarado. No los presenta como
autoridad actual, proceso vivo, RSS, páginas reservadas o enforcement físico.
El caller debe obtener el snapshot por su mecanismo de acceso autorizado; esta
pantalla no concede acceso a archivos ni verifica una sesión autenticada.

F5 sólo redibuja el mismo snapshot; no consulta el runtime ni promete frescura.
F1 ayuda y F12/F3 regreso/salida de pantalla. Opciones 2/3/4/6, Enter y el método
interno de confirmación no envían comandos ni habilitan editores en ese modo.
El constructor normal WRKJOBQ y sus controles conservan su sesión existente y
contrato de nombre simple; no hay fallback automático desde un error del servidor
a esta vista, ni se habilita `WRKJOBQ JOBQ(LIB/NAME)` instalado por este cambio.

## Verificación aislada

Fixtures creadas con los métodos reales de Registry registran APPA/WORK y
APPB/WORK, con distintos OBJID, SBS y límites. El codec valida los documentos
completos; las consultas, roundtrip de tablas y render consumen sus datos reales.
Se comprueban reemplazo/otra biblioteca, namespace mixto, QTEMP/selectores,
compatibilidad16 y preservación byte a byte del snapshot antes/después.

La pantalla real se renderiza en TestBackend 80×24 y 132×27 sin terminal ni cuenta
de servicio fingida. Un transporte que falla si es llamado comprueba que no hay
RPC, incluso al pedir cambios o refresh. Una regresión del modelo normal usa
respuestas finitas tipadas: HLDJOBQ se envía una sola vez con consulta posterior,
y el comando calificado sigue rechazado antes del transporte.

```sh
cargo test --offline --locked -p l400 --lib -- --test-threads=1 service::job_queue_view::tests:: service::job_queue_budget_view::tests::
cargo test --offline --locked -p os400-tui --lib qualified_preview_tests -- --test-threads=1
```

No se ejecutan las otras suites TUI mixtas ni Scheduler::open para estas pruebas;
no hay dispatch, procesos, historial, journal/recovery, F09, engine/Db2, Oracle,
permisos nuevos o instalación. No se aceptan R05/G05 ni pools físicos por un render.

Resultado: **12 pruebas Rust PASS**, cinco nuevas y siete regresiones. El primer
intento de compilación TUI usaba un constructor privado del core; se reemplazó
por el envelope público explícito, sin ampliar visibilidad o autoridad. En ese intento TUI no se
ejecutaron pruebas hasta corregir el error de compilación.
Clippy estricto de core y consola, bibliotecas/tests, y formato focalizado PASS;
esto compila los consumidores existentes sin ejecutar sus rutas instaladas.

Continúan pendientes la integración **operativa** del registro calificado con
servicios/comandos que escriben estado y la migración coordinada de sessions,
pools, JOBD, bindings y sidecars descritos en D05DB. La selección/activación
instalada y su aceptación no se sustituyen con esta consulta readonly.
