# D07AX — Cursores y control transaccional explícito

Base 706dde674e4af0742098902e95e344812167ba96, mismo linux400 Codex Cloud,
23/10/2026. Continúa F07/R09 y el API SQL exigido por R07, sin aceptar G06/G07.
El contrato mínimo original incluye parámetros, cursores y transacciones
[plan maestro, §2.2 y F06](../plan/implementation_plan.md). No se cambia D04D:
PostgreSQL actual, Db2 opcional pendiente; no se valida Db2 ni se migra motor.

## Desarrollo implementado

El crate autónomo sql_session añade Transaction::Begin/Commit/Rollback y
TransactionCompletion, observación TransactionState y handles Cursor propios
de cada sesión. Driver tiene operaciones separadas con defaults Unsupported;
un driver previo sigue compilando y no adquiere soporte por inferencia.

Session exige estado Idle para BEGIN, Active para COMMIT y Active/Failed para
ROLLBACK. Rechaza transacciones anidadas y fin sin transacción antes de enviar.
Un COMMIT en Failed devuelve 25P02 sin despacho: el caller debe solicitar
ROLLBACK explícito. Una confirmación incompatible con el estado observado es
fallo de protocolo, no éxito. Los errores del backend conservan SQLSTATE/origen;
no se agregan commits, rollbacks, reconexiones, replays ni comandos en Drop.
Completed sigue describiendo procesamiento de la sentencia; sólo una operación
Commit explícita y confirmada puede devolver TransactionCompletion::Commit.
Esto no mide durabilidad del motor o del host.

open_cursor recibe un plan SELECT INTO ya precompilado. Liga sus parámetros
una sola vez y conserva su esquema de salida, con máximo64 cursores por sesión.
fetch_next solicita una sola fila, aplica la misma validación y asignación
atómica que SELECT INTO, y devuelve 02000 sin cambiar hosts al agotarse. NULL
mantiene el host y usa indicador; errores de conversión mantienen todos los
hosts, pero la fila recibida ya avanzó y no se repite automáticamente. El caller
conserva un frame compatible con las declaraciones del plan. CLOSE es explícito;
los handles extranjeros, cerrados o de una transacción terminada se rechazan.
Todos son forward-only y WITHOUT HOLD: COMMIT/ROLLBACK invalida los handles.
No hay scroll, HOLD, UPDATE/DELETE posicionados, savepoints, chaining o selección
de aislamiento. No se afirma compatibilidad general con DB2/IBM i.

El feature opcional PostgreSQL/libpq implementa las operaciones usando la misma
conexión exclusiva ya recibida por el caller, parámetros separados y metadata
PQtransactionStatus. Emite BEGIN/COMMIT/ROLLBACK, DECLARE NO SCROLL CURSOR WITHOUT
HOLD, FETCH NEXT y CLOSE solamente ante cada petición explícita. Verifica el
command tag esperado; un COMMIT que devuelve ROLLBACK se entrega como fallo
Completed y nunca se informa como commit exitoso. Los nombres generados no
incorporan texto del caller; una colisión del prefijo reservado se entrega como
error del backend, sin reemplazar ni cerrar el cursor previo.

Referencias primarias del subconjunto PostgreSQL:
[DECLARE](https://www.postgresql.org/docs/17/sql-declare.html),
[FETCH](https://www.postgresql.org/docs/17/sql-fetch.html),
[COMMIT](https://www.postgresql.org/docs/17/sql-commit.html),
[metadata de conexión](https://www.postgresql.org/docs/17/libpq-status.html).
Son referencias de dialecto y no evidencia de ejecución en este Cloud.

## Calificación local y límites

PASS: 29 tests Rust:16 nuevos (14 contratos de recursos y2 de emisión/command tag),
12 regresiones del contrato de sesión afectado y1 carga de libpq existente17.11.
Los contratos usan respuestas predefinidas explícitas; no interpretan SQL ni
simulan un motor como prueba de persistencia. Se verifican secuencia completa,
parámetros capturados al abrir, NULL/EOF, estados, handles, límites, errores y
ausencia de comandos adicionales. Clippy all-features/all-targets -D warnings,
formato y check sin features PASS. Sólo5 crates locales; sin nuevas dependencias
Rust de registry ni cambios de bibliotecas host.

NO EJECUTADO: dos tests live PostgreSQL, incluidos recorrido de cursor y
transacción con VALUES sintéticos, sin tablas de usuario o DDL persistente.
No se identificó endpoint sintético autorizado. No se conectó a endpoints del
usuario, consultó credenciales, arrancó servidor o creó acceso/roles. El driver
queda compilado y sus funciones puras probadas; sus operaciones SQL reales no
están calificadas. No hay FAIL de la batería local actual.

La API aún no incorpora DECLARE/OPEN/FETCH/CLOSE/COMMIT en la sintaxis EXEC SQL
del frontend RPG ni ejecuta el cuerpo completo del programa SQL. Falta adaptar
la conexión autenticada del job instalado preservando su contexto, además de
validación del motor, aislamiento/locks y circuito PF/LF/SQL integrado. Extraer
el driver no cierra recursos: su caller mantiene la responsabilidad; no hay
adopción automática de handles por otra Session.

F09 y sus cinco archivos excluidos permanecen intactos; no se ejecuta su código,
ensayo detenido o ruta equivalente. No se corren root/runtime/terminal/jobs/
historial/spool/ISO/ARM64 ni suites nativas sin impacto. No se vuelve a calificar
XML: aviso heredado libxml212/209 pendiente, bibliotecas host intactas.

Evidencia mínima local: evidence/d07ax-sql-cursor-transaction-20261023 en el
scratch persistente de implementación Cloud; logs de tests/lint/formato,
hashes, presupuesto, referencias remotas y verificación de publicación.
Fuentes e instrucciones se recuperan desde el commit publicado; no se crean
backups nuevos en Space/Biblioteca, bundles o copias completas redundantes.
