# D07AY — EXEC SQL: cursores y control explícito

Base 52438d85ac890f057f4e64fe46ca76c9e481a3bb, mismo linux400 Codex Cloud,
23/10/2026. Incremento F07/R09 sobre D07AX: sintaxis embebida y enlace a la API
de sesión ya existente. El requisito SQL original incluye cursores, transacciones
y uso embebido [plan maestro, §2.2/F06/F07](../plan/implementation_plan.md).
No se acepta compatibilidad general de RPG/IBM i, G06/G07 o integración instalada.

## Sintaxis implementada

SqlProgram::precompile produce SqlInstruction/InstructionKind y RowBinding:

```sql
EXEC SQL DECLARE Orders [NO SCROLL] CURSOR [WITHOUT HOLD] FOR SELECT ...;
EXEC SQL OPEN Orders;
EXEC SQL FETCH [NEXT] [FROM] Orders INTO :Host [:NullFlag], ...;
EXEC SQL CLOSE Orders;
EXEC SQL BEGIN [WORK | TRANSACTION];
EXEC SQL START TRANSACTION;
EXEC SQL COMMIT [WORK | TRANSACTION];
EXEC SQL ROLLBACK [WORK | TRANSACTION];
```

Los corchetes muestran opciones de la gramática documentada. Las declaraciones
son estáticas, globales al programa y anteriores a su uso en orden léxico; máximo64.
El nombre es un identificador ASCII simple no entrecomillado de1..63 caracteres,
empieza por letra y usa letras/dígitos/underscore, normalizado a mayúsculas.
Se diagnostican nombres duplicados/desconocidos, opciones o sufijos fuera del
perfil, listas INTO vacías/alias, hosts desconocidos e indicadores incompatibles
con línea/columna. Se conservan límites previos de fuente, sentencias, tokens,
parámetros, paréntesis y comentarios.

DECLARE contiene SELECT sin INTO; sus variables host son entradas para OPEN.
Cada FETCH tiene su esquema INTO e indicadores NULL firmados INT(5), usando los
mismos validadores/coerción exacta existentes. Puede usar listas INTO diferentes;
el driver debe devolver la cantidad exacta de columnas solicitada. No se extraen
hosts de literales o comentarios. No se agrega SQL interpolado ni una consulta
sintética para representar FETCH: for_fetch retargetea el plan SELECT real.
SqlProgram::statements conserva sólo los planes directos SELECT INTO/DML;
instructions incluye también declaraciones y control, en orden léxico.
El visor rpg-sql-plan muestra todas las instrucciones sin ejecutar ninguna.

Se rechazan SCROLL, WITH HOLD, FETCH PRIOR/por lotes, OPEN USING, SAVEPOINT,
ROLLBACK TO, BEGIN ATOMIC, CHAIN y selección de aislamiento. Tampoco DDL, SQL
completo, objetos o tipos del motor se validan aquí. PostgreSQL actual/Db2 opcional
según D04D no cambia; Db2 sigue sin driver/calificación.

## Enlace explícito en proceso

Session::bind_program(&program) toma prestada la misma sesión y conserva las
declaraciones/handles por nombre. Embedded::step(index, &mut frame) despacha
exactamente la instrucción elegida por el caller: DECLARE sólo devuelve Declared,
OPEN liga parámetros una vez, FETCH usa su INTO, CLOSE y control transaccional
usan las operaciones D07AX. No se agregan commits, rollbacks, retries o replays.
Los resultados distinguen declaración, apertura, fila, cierre, DML y transacción.
Se rechazan OPEN duplicado/FETCH cerrado/índice inválido sin enviar; fin de
transacción invalida los nombres abiertos y permite un nuevo OPEN explícito.
into_cursors entrega los handles para que el caller mantenga su ciclo de vida;
Drop no envía operaciones adicionales.

El índice es léxico: el caller debe seleccionar las instrucciones según su
control de flujo. No se ejecutan asignaciones, IF/ELSE u otras sentencias RPG,
no se avanza un contador de programa y no se afirma ejecución integral del cuerpo
RPG SQL. Las guardas del intérprete y backend nativo ahora inspeccionan todas las
instrucciones, incluso programas sólo de control y SQL anidado, antes de ejecutar
cualquier parte del cuerpo o emitir código. Program::compile ordinario continúa
rechazando EXEC SQL. No se instala catálogo, job/CALL/historial o spool.

## Pruebas y límites

PASS:84 tests Rust,46 frontend y38 sesión.19 nuevos:9 sintaxis/CLI,1 guardas y9
integración de fuente con el contrato de sesión. El circuito recibe filas de un
fixture de protocolo explícito, no un motor SQL. Comprueba DECLARE sin despacho,
BEGIN/OPEN/FETCH/NULL/EOF/CLOSE/COMMIT, parámetros capturados al abrir, INTO por
FETCH, límites antes de avanzar, reapertura, errores y ROLLBACK sólo pedido por
caller. También confirma que las asignaciones/ramas RPG no se ejecutan.

Clippy all-targets -D warnings en ambos crates (sesión all-features), formato y
check sin features PASS. No se agregan dependencias Rust de registry. Carga de
libpq cliente17.11 PASS sin conexión; dos pruebas live PostgreSQL siguen ignoradas.
NO EJECUTADO: consultas, cursores o transacciones en motor real, Db2, conexión del
job instalado, PF/LF/SQL integrado, aislamiento/locks y aplicación instalada.
No se repiten búsquedas de endpoint, no se leen credenciales ni conectan destinos.
Falta un endpoint sintético existente explícitamente autorizado para calificación
real; el recurso está pendiente, no hay intento con resultado incierto o denegado.

Se corrigió Clippy collapsible_match sin desactivar el lint. La regresión detectó
BrokenPipe en el helper de CLI cuando el comando rechazaba opciones antes de
leer stdin: ahora sólo se tolera ese error junto con salida no exitosa; otros
I/O y truncamiento de invocación exitosa siguen fallando. El fallo inicial queda
en evidencia, separado de la calificación final PASS.

Los cinco archivos F09 quedan intactos y su ensayo/código detenido no se ejecuta.
Sin runtime/terminal/jobs/historial/spool/ISO/full/ARM64 ni nuevas pruebas nativas
instaladas. Aviso libxml212/209 heredado permanece; XML no calificado y bibliotecas
host sin cambios. No hay PR editado, merge, tags, despliegue, CI externo o backups
nuevos. Evidencia mínima en evidence/d07ay-rpg-exec-resources-20261023 del scratch
persistente Cloud; fuentes recuperables desde el commit publicado, sin copias
completas nuevas. Se retira únicamente el target Cargo propio tras su uso.
