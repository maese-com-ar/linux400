# D07BL — cursores y transacciones explícitas de COBOL SQL

23/10/2026, mismo linux400 Codex Cloud. Base
`c74218f148f5d40b4e031cdadf2210fdf396f9e8` (D07BK). Continúa R09/F07: completa
recursos del subconjunto COBOL SQL usando el contrato Session/Embedded existente,
no otro gestor de cursores ni semántica transaccional nueva. F09 excluido.

## Perfil COBSQL2

Mantiene hosts, fuente libre, límites y generación de D07BK y añade:

| Instrucción | Contrato existente reutilizado |
| --- | --- |
| `DECLARE name [NO SCROLL] CURSOR [WITHOUT HOLD] FOR SELECT ...` | Metadata estática; nombre único y declarado antes de uso. Se reemplaza por CONTINUE, sin packing, llamada, reset de STATUS ni cambio de SQLSTATE. |
| `OPEN name` | Parámetros capturados al OPEN, misma sesión física, transacción explícita activa. |
| `FETCH [NEXT] [FROM] name INTO :host [:indicator], ...` | Una fila, forward-only; validación conjunta antes de copiar hosts. NULL conserva valor y pone indicador-1; no NULL pone0; EOF conserva hosts y devuelve02000. |
| `CLOSE name` | Sólo el cursor identificado; se retira el handle después de confirmación del driver. |
| `BEGIN [WORK/TRANSACTION]`, `START TRANSACTION` | Solicitud explícita; BEGIN anidado rechazado con25001 sin enviar otro BEGIN. |
| `COMMIT [WORK/TRANSACTION]`, `ROLLBACK [WORK/TRANSACTION]` | Sin transacción25P01; COMMIT en transacción fallida25P02 sin enviarlo. ROLLBACK debe solicitarse explícitamente. |

Las variantes anteriores son el contrato Linux/400 implementado, no una promesa
de compatibilidad completa IBM/Db2. Nombres de cursor1–63 ASCII, primera letra,
resto letras/dígitos/underscore; hasta64 declaraciones y64 handles por sesión.
DECLARE permanece en PROCEDURE DIVISION dentro de este perfil. Todos los bloques
SQL, incluidas declaraciones, cuentan en el límite256. Se rechazan SCROLL/HOLD,
FETCH posicional/rowsets, SAVEPOINT, SQL dinámico/INCLUDE/SQLCA/WHENEVER,
cláusulas de aislamiento/CHAIN/RELEASE y los tipos/constructos no admitidos de D07BK.
No habilita DECLARE CURSOR en DATA DIVISION ni hosts cualificados/arrays.

La validación estática comparte exactamente `sql::resource::validate` con RPG.
Protege también SQLSTATE de ser destino/indicador de FETCH. Un DECLARE dentro de
control de flujo sigue siendo metadata; no abre recursos ni ejecuta SQL.
Los índices de Step conservan el orden léxico, por lo que puede haber huecos
correspondientes a DECLARE que no se despachó.

## Sesión, resultados y vida de los recursos

`with_cobol` usa `Session::bind_program` y `Embedded::step`. No añade ejecución
RPG, conexiones, transacciones, cleanup, retries o replays. C11/GnuCOBOL compilan
el cuerpo y los puentes; el driver conserva la sesión. Los hosts y el control
de flujo son COBOL reales, el SQL efectivamente probado aquí es sintético.

`cobol::Step.result` pasa de Completion directo a
`Result<StepCompletion, Failure>`, con variantes Statement/Opened/Fetched/Closed/
Transaction; `.sqlstate()` devuelve el estado de esa operación. Failure conserva
estado, origen, Effect, mensaje y backend. Report.local_errors sigue separado.
La API es0.1 y este cambio exige adaptar consumidores que accedían directamente
a Completion: seleccionar su variante explícita. No fabricar éxito de datos para
representar una operación de recurso.

`Report.open_cursors` entrega los handles aún válidos al retornar COBOL, incluso
tras error. El caller puede cerrarlos o terminar su transacción explícitamente.
No CLOSE/COMMIT/ROLLBACK en retorno o Drop. COMMIT/ROLLBACK confirmado invalida
los handles WITHOUT HOLD; posteriores FETCH fallan24000 sin pedir otra fila.
Si un FETCH avanza y luego falla la conversión de hosts, el avance ya ocurrió:
los hosts no se alteran y no se repite el FETCH automáticamente.

El identificador de contrato sube a `L400COBSQL2|prefijo\nfuente`; el layout C del
contexto sigue ABI1. Regenerar y recompilar fuente COBOL y puente C juntos. Un
puente COBSQL1 o un fuente/prefijo distinto es incompatible y se rechaza antes
del despacho, sin intentar adaptar un programa viejo. Se mantienen los límites
de punteros prestados, buffers exclusivos válidos, mismo hilo, sin retención ni
reentrada. No hay watchdog del cuerpo COBOL: su ejecución y decisiones de error
son responsabilidad del caller/programa; límites de fuente/hosts no limitan sus
bucles en tiempo de ejecución.

## Pruebas y reproducción

```sh
cargo test --manifest-path rpg_frontend/Cargo.toml --offline
cargo test --manifest-path sql_session/Cargo.toml --offline --all-features
cargo test --manifest-path rpg_frontend/native_example/Cargo.toml --offline \
  --features cobol-sql-native
```

El último comando requiere GnuCOBOL/libcob, cc/ar existentes; admite
L400_COBOL_COMPILER/L400_COBOL_LIBDIR y no instala bibliotecas. Nuevos fuentes:
[FETCH loop](../../rpg_frontend/examples/sql_cursor.cob),
[controles explícitos](../../rpg_frontend/examples/sql_transactions.cob) y
[handoff](../../rpg_frontend/native_example/fixtures/sql_cursor_handoff.cob).

PASS262Rust:142frontend,55sesión,65nativo;14 nuevos (4frontend,10nativos).
Clippy all-targets -D warnings/formato de tres crates y sesión sin features PASS.
Dos PG live ignorados. GnuCOBOL3.2 y C11 compilados con warnings como errores;
la advertencia preexistente libxml212/209 continúa, XML no calificado.

Los diez tests nuevos ejecutan GnuCOBOL compilado. Recorrido BEGIN→OPEN→FETCH
repetido con NULL→EOF→CLOSE→COMMIT: total exacto9007199254740992.13, hosts de
EOF conservados y parámetros capturados antes de que COBOL cambie CUST-ID.
También cursor vacío, conversión de segunda columna sin asignación parcial,
error de transacción fallida, BEGIN/OPEN duplicados, invalidación por COMMIT y
ROLLBACK, handles entregados sin cleanup, errores OPEN/CLOSE/COMMIT originales y
driver sin metadata transaccional0A000 sin despacho. La regresión incluye las
nueve pruebas COBOL SQL directas anteriores y los recursos RPG por reutilización.

El Driver de pruebas sólo confirma un protocolo y estados explícitos; no contiene
un motor ni prueba atomicidad de base de datos. No hay PF/LF en este circuito.
ROLLBACK SQL no revierte variables COBOL (el ejemplo comprueba PRICE1.25 tras
ROLLBACK); no se simula ni afirma atomicidad compartida PF/LF/SQL. PostgreSQL
real, Db2, más tipos/COBOL SQL general, catálogo/CALL instalado e ISO/full siguen
pendientes. F09/cinco archivos y operación detenida permanecen intactos, sin
ensayos ni rutas equivalentes de persistencia o recuperación. Sin merge, tags,
Actions, nuevos endpoints/credenciales/permisos/bibliotecas o backups.
