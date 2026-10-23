# D07AZ — Cuerpo RPG con EXEC SQL sobre Session

Base 9b8d04ef4a92fc3d0991b378c0ab86f9b4d0f2c8, mismo linux400 Codex Cloud,
23/10/2026. Continúa F07/R09: ejecutar todo el cuerpo del subconjunto RPG existente
con SQL embebido, sin confundirlo con RPG completo o con calificación del motor.
Requisito original [plan maestro, §2.2/F07](../plan/implementation_plan.md).

## Desarrollo implementado

SqlProgram::execute_with recorre su AST completo usando el mismo intérprete
que Program::execute: asignaciones, operaciones decimales exactas, indicadores,
comparaciones, cortocircuito booleano e IF/ELSE anidados. Despacha sólo las
instrucciones SQL alcanzadas por ese control de flujo, a través de un callback
explícito; los valores recibidos por SQL afectan las condiciones y asignaciones
posteriores. No se recorre la lista léxica como si fuera un cuerpo ejecutable.
El frontend no abre un driver o conexión por su cuenta.

La evaluación ordinaria reutiliza el recorrido tipado, conservando su guarda:
Program::compile no admite EXEC SQL, y las entradas de interpretación ordinaria
/emit nativo siguen rechazando programas SQL antes de ejecutar el cuerpo. El
nuevo API requiere un dispatcher explícito. No se emite código SQL nativo.

Se comprueba el esquema completo de HostFrame antes de cualquier efecto y tras
cada callback SQL exitoso; un callback que reemplaza el frame por otro incompatible
no puede causar un acceso sin comprobar en la siguiente sentencia. Asignación
fallida no modifica su variable. El primer error detiene el recorrido y conserva
los valores anteriores: no se revierte todo el cuerpo, repite SQL o cierra una
transacción automáticamente. BodyError distingue error RPG y error SQL original,
con ubicación y causa estructurada.

Embedded::execute_body enlaza ese recorrido con el mismo Session y su mapa de
cursores D07AY. BodyReport/BodyFailure entregan las instrucciones completadas
con índices/ubicaciones léxicos y StepCompletion, además de la causa al fallar.
Las instrucciones de ramas no elegidas no aparecen ni se despachan. DECLARE
sigue siendo metadata estática sin SQL enviado. El caller conserva el frame y
binding/handles al recibir un error; puede usar step/into_cursors para decidir
un cierre o ROLLBACK explícito. No se agrega una política de reparación, retry,
commit o rollback. El estado incierto sigue impidiendo nuevos despachos SQL.

## SQLSTATE para el control del programa

execute_body mantiene SQLSTATE en los resultados estructurados. El método
execute_body_with_status(&mut frame, "State") habilita explícitamente una variable
CHAR(5) declarada por el programa, sin crearla de manera implícita. Valida el tipo
y rechaza que también sea un destino INTO antes de cualquier efecto del cuerpo.
Las entradas SQL pueden leer el valor anterior; cada operación alcanzada escribe
su código conocido después de terminar, incluido 02000. DECLARE no lo modifica.
Si un fallo carece de SQLSTATE estructurado no se inventa un código: se conserva
None en Failure y el host anterior, y se detiene el cuerpo. Un error local RPG
no se presenta como error de servidor SQL. No se implementa SQLCA o WHENEVER.

El ejemplo [sql_body.rpgle](../../rpg_frontend/examples/sql_body.rpgle) usa un cursor
sobre VALUES sintéticos: primera fila Price12.50, segunda NULL, tercera FETCH sin
fila. El intérprete calcula Total25.00, conserva Price12.50 con NullFlag=-1 y marca
Done=*ON al observar 02000; CLOSE y COMMIT existen explícitamente en el fuente.
No hay un loop nuevo: ejecuta las tres FETCH escritas en el programa. El API
step sigue disponible para control externo y no ejecuta asignaciones por sí solo.

## Pruebas y límites

PASS:97 tests Rust,52 frontend y45 sesión.13 nuevos:6 de recorrido/errores/esquema
y7 de cuerpo enlazado a Session. Se verifican asignaciones/ramas con los valores
realmente ligados, capturas de parámetros, cursor/NULL/EOF/cálculo, SQLSTATE
opcional tipado y ausente, orden e índices, corte por errores RPG/SQL y decisión
de ROLLBACK sólo por el caller. El frontend compara su recorrido SQL con el
intérprete ordinario en el mismo cuerpo aritmético. Las respuestas SQL provienen
de fixtures de protocolo declarados; no se interpreta SQL ni se prueba un motor.
Clippy all-targets -D warnings en ambos crates (sesión all-features), formato y
check sin features PASS; ninguna dependencia Rust nueva de registry.

NO EJECUTADO: las dos pruebas PostgreSQL live existentes permanecen ignoradas.
No se buscó endpoint, abrió conexión, leyó credenciales o creó servidor/roles.
El driver PG opcional sólo se compila y carga libpq cliente17.11. Db2 sigue sin
driver/validación. No se califica SQL de motor real, persistencia, aislamiento,
locks, integración PF/LF/SQL o la conexión autenticada del job instalado.

Se ejecuta integralmente el perfil interpretado actual, no todo RPG/IBM i:
no se añaden bucles, procedimientos, I/O RPG o emisión nativa con SQL. El resto
de F07 y la aplicación instalada siguen pendientes; no se acepta G06/G07/ISO/full
por estos tests. F09 y sus cinco archivos quedan intactos; no se ejecuta su código,
ensayo detenido ni una operación equivalente. Sin runtime/jobs/historial/spool,
terminal, ARM64, host/seguridad nuevos o cambio de bibliotecas. XML no calificado;
el aviso libxml212/209 heredado permanece.

Evidencia mínima en evidence/d07az-rpg-sql-body-20261023 del scratch persistente
Cloud: logs, hashes, presupuesto y verificación de publicación. Fuentes recuperables
desde el commit de la misma WIP; PR17 draft/develop sin editar, sin merge/tags,
despliegue, CI externo o backups nuevos. Se elimina sólo el target regenerable
propio, una vez finalizadas las compilaciones y verificado su uso exclusivo.
