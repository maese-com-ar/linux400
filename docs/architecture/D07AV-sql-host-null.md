# D07AV — Precompilación SQL, variables host y NULL

Incremento original F07/R09. Implementa análisis de marcadores host y binding
tipado/nullable para declaraciones RPG. Son APIs separadas de la ejecución:
no hay motor simulado, conexión o resultados de consulta inventados. El ejemplo
sólo aplica una fila sintética explícita.

| Etapa | Estado de esta tanda |
| --- | --- |
| Parsing/precompilación | PASS de estructura EXEC SQL, host/INTO, tipos de host y lexicalidad acotada. No valida toda la gramática/objetos/tipos SQL. |
| Binding de entrada | PASS: parámetros posicionales, valores exactos y NULL tipado, sin interpolar datos. |
| Binding de una fila provista | PASS: coerción estricta y actualización conjunta de hosts/indicadores. No adquiere filas. |
| INT(5) RPG/nativo/C | PASS de tipo lógico firmado, límites y metadata; no layout binario IBM/ILE. |
| Ejecución SQL real | NO EJECUTADA; adaptador al backend aún pendiente. |
| Cursores/transacciones/SQLSTATE | No implementados en el perfil; se rechazan. |

## Contrato de fuente

`sql::SqlProgram::precompile` recibe fuente RPG-FREE1 ASCII, con declaraciones
antes del cuerpo. Soporta EXEC SQL SELECT ... INTO hosts, INSERT, UPDATE y
DELETE. Host: `:Nombre` o `:DS.Campo`; indicador opcional `:Dato :NullFlag`,
`:Dato:NullFlag` o `:Dato INDICATOR :NullFlag`. Los nombres de host siguen el
límite RPG de dos niveles, 32 caracteres por parte, sin espacios dentro de la
referencia; no distinguen mayúsculas. Objetos/columnas SQL se conservan para
validación futura del backend.

SELECT requiere INTO de hosts; esa cláusula se extrae del SQL preparado. DML
RETURNING, WITH, DECLARE/OPEN/FETCH/CLOSE, transacciones y otros verbos se
rechazan con posición. Se conserva el resto del SQL; la extracción no certifica
su gramática, número de columnas o semántica PostgreSQL.

El scanner ignora marcadores en comillas simples/dobles, E'...', dollar quotes y
comentarios SQL anidados. Reconoce casts ::; rechaza $n originales para evitar
colisión con parámetros generados, Unicode U& quotes y fuente no ASCII. Los
strings ordinarios presuponen standard_conforming_strings=on; no se cambió
ningún setting. El futuro adaptador debe verificarlo antes de ejecutar.
Referencia de lexicalidad: [PostgreSQL 17](https://www.postgresql.org/docs/17/sql-syntax-lexical.html).

Límites: 64 KiB fuente, 256 sentencias SQL, 8192 tokens por sentencia,
256 parámetros/targets, profundidad64 de paréntesis y 32 de comentarios, SQL
preparado máximo128KiB; permanecen las cotas RPG de variables/almacenamiento.
Errores conservan línea y columna incluso en sentencias multilínea.

## Indicadores y datos

Se añade INT(5) lógico firmado de 16 bits, -32768..32767, como dependencia del
indicador NULL. No equivale a IND, que sigue siendo booleano. Intérprete,
inicializadores, backend Rust y C lo validan sin redondear/truncar. El esquema C
usa kind4, máximo6 bytes de texto y firma S16; los structs de ABI v1 no cambian.
INT(10)/INT(20) y ABI binaria de memoria no se implementan en esta tanda.

Se siguen las convenciones de host/INTO e indicador negativo documentadas en
[PostgreSQL 17](https://www.postgresql.org/docs/17/ecpg-variables.html).
Es un perfil Linux/400 para RPG, no un precompilador ECPG compatible. En entrada,
indicador negativo entrega NULL sin leer el valor del host; cero/positivo es no
NULL. En salida, NULL conserva el host y pone -1; no NULL asigna el dato y pone0.
NULL sin indicador y truncamiento son errores, sin sustituciones implícitas.

HostFrame contiene datos ya tipados/defaults/INZ, nunca memoria sin inicializar.
`set` valida una asignación sin ejecutar el cuerpo. `bind` entrega query y
parámetros TEXT opcionales, con metadata Character/Decimal/SmallInt/Boolean.
Cada ocurrencia recibe un índice; los datos nunca se insertan en SQL. Los
placeholders fuerzan TEXT antes del cast numeric/smallint/boolean para que un
futuro driver pueda usar String/Option<String>, sin depender de un codec binario
numeric todavía no integrado. CHAR conserva espacios; el fuente debe pedir
RTRIM si lo requiere. IND se convierte a true/false.

`apply_row` recibe explícitamente una fila Option<String>; None es NULL,
distinto de "", "NULL" o "<NULL>". Valida todos los valores y escribe el frame al
final, sin cambios parciales. Decimales de salida exactos, escala máxima31;
exponentes, NaN/Infinity, pérdidas y overflow se rechazan. Booleanos textuales
t/f o true/false siguen el [formato PostgreSQL](https://www.postgresql.org/docs/17/datatype-boolean.html).
No se implementan aquí warnings de truncamiento, SQLCA o SQLSTATE de servidor.

## Frontera de ejecución y dependencia real

SqlProgram no expone execute ni emisor nativo. Program::compile ordinario
rechaza EXEC SQL. Guardas internas rechazan ejecutar/emitir un Program con SQL
antes de correr cualquier sentencia RPG. Enumerar planes de ambas ramas no
decide qué rama se ejecuta; tampoco aplica asignaciones anteriores a SQL.

La ruta actual [Job::sql](../../libl400/src/postgres/mod.rs) termina en
[JobConnection::sql](../../libl400/src/postgres/connection.rs), simple_query sin
vector de parámetros. La misma conexión privada sí tiene query parametrizado.
Falta integrar parámetros y tipos a la sesión/job autorizado conservando su
conexión/transacción; no se puede sustituir pegando valores en el SQL. No se
ejecutó ese código ni se conectó un servidor en esta tanda.

El futuro ejecutor debe validar SQL real, columnas/cardinalidad antes de aplicar
una fila; resolver no-data/múltiples filas, SQLSTATE, ownership de cursores,
commit/rollback y errores inciertos con el contrato existente. Esta dependencia
no se atribuye a F09 ni se difiere a v2. Tampoco se afirma que la ABI C actual
pueda ejecutar un cuerpo RPG con SQL.

## Evidencia y reproducción Cloud, 23/10/2026

Comandos y [fuente completo](../../rpg_frontend/examples/sql_hosts.rpgle) en el
[README](../../rpg_frontend/README.md). rpg-sql-plan anuncia PRECOMPILE ONLY;
sql_host_binding anuncia BINDING ONLY y rotula la fila sintética. No se crea la
tabla fixture ni se evalúan consultas. El SDK real codifica/decodifica un registro
a partir de la fila aplicada para probar interoperabilidad del binding.

PASS: 45 tests Rust, 15 nuevos/30 regresiones; 95 asserts C sobre RPG nativo sin
SQL, Clippy all-targets -D warnings, formato, CLI y ejemplo. Cubren NULL/vacío,
precisión/rango, alias de targets, frames incompatibles, comillas/comentarios,
marcadores repetidos, cotas, errores posicionados y guardas de ejecución.
Se corrigieron un import sin uso y cuatro if anidados de Clippy.
No se repitieron suites core/instaladas ajenas al impacto de las declaraciones.

Seis crates locales/offline, sin libl400, driver DB o libcob/XML. Libxml212/209
heredado no resuelto, XML no validado; bibliotecas host intactas. F09 sigue
detenido con sus cinco archivos sin ejecutar/editar. Sin aceptación ISO/full/
ARM64, catálogo/CALL/ILE instalado, terminal/jobs/historial/spool o pruebas de
caída. Cursores/contrato transaccional y resto de lenguajes originales siguen
pendientes de desarrollo y calificación.
