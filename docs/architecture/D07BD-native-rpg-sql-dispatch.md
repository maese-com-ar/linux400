# D07BD — Cuerpo RPG nativo con dispatcher SQL explícito

Base `ed9c34c684e6ab46aaeda48b1843c3bb0abc7c85`, mismo linux400 Codex Cloud,
23/10/2026. Continúa F07/R09 y la integración SQL embebida del
[plan original](../plan/implementation_plan.md), sobre D07BC.

## Inventario y elección

| Área original | Antes de esta tanda | Resultado / pendiente |
| --- | --- | --- |
| SQL embebido | Parser, binding/NULL, Session/SQLSTATE, cursores/transacciones y cuerpo interpretado; el emisor ordinario rechazaba SQL. | Nueva ruta explícita de cuerpo compilado al mismo dispatcher y Session, sin ampliar la gramática SQL. |
| SQL de motor | Driver PostgreSQL opcional, sin motor calificado; Db2 sin driver calificado. | Continúa pendiente; respuestas sintéticas de protocolo no demuestran SQL real. |
| I/O RPG | Bindings de registros DSPF/PRTF en memoria; faltan DCL-F y CHAIN/SETLL/READ/READE/WRITE/UPDATE/DELETE. | Continúa pendiente junto al adaptador de registros y su integración PF/LF; no se inventan operaciones de archivo en esta tanda. |
| Instalación | Lenguaje/bindings separados del job, catálogo y ejecución instalada. | Continúa pendiente. F09 excluido no se ejecuta ni se reformula. |

Se eligió SQL nativo porque sus dependencias de sintaxis, binding y sesión ya
estaban implementadas. I/O necesita primero su declaración/contrato de archivo.

## Emisión y enlace

`SqlProgram::emit_rust_module()` y `rpg-rust --sql` generan un módulo Rust con
control de flujo, cálculo y procedimientos compilados. Cada sitio SQL llama al
dispatcher con su índice léxico. Las rutas ordinarias mantienen sus guardas:
`Program::compile` no acepta EXEC SQL ni ejecuta un cuerpo parcial.

```sh
cargo run --manifest-path rpg_frontend/Cargo.toml --offline --bin rpg-rust -- \
  --sql < rpg_frontend/examples/sql_local_hosts.rpgle > /tmp/order_sql.rs
cargo test --manifest-path rpg_frontend/native_example/Cargo.toml --offline \
  --test native_sql
```

El consumidor proporciona el mismo `SqlProgram` precompilado al enlazar el módulo:

```rust,ignore
let metadata = SqlProgram::precompile(source)?;
let native = generated::program(&metadata)?;
let mut frame = native.host_frame(&inputs)?;
let mut binding = session.bind_program(&metadata);
let report = binding.execute_native_body_with_status(&native, &mut frame, "State")?;
```

El descriptor `RPG-FREE1-NATIVE-SQL-1` compara el programa tipado completo,
incluidos cuerpos, ubicaciones, declaraciones y planes. Cambiar sólo un cálculo
también exige reconstruir el módulo: no basta que coincidan los hosts SQL. Es un
contrato interno de módulo/versión Rust, representado por el Debug determinista
del modelo con mapas ordenados; no es una ABI persistida/ILE ni un manifiesto
estable entre versiones del compilador.

La metadata precompilada conserva declaraciones y planes SQL. El entry generado
no analiza fuentes ni interpreta el AST del cuerpo: asignaciones, condiciones,
bucles y llamadas son código Rust. No se abre una conexión al construir/enlazar
el módulo. `NativeSqlProgram::execute_with[_limits]` también permite que el caller
proporcione directamente un dispatcher.

## Ámbitos, errores y recursos

Las celdas nativas de globales/locales y referencias se enlazan al mismo validador
de vista léxica de D07BC, sin pasar por su intérprete. El ámbito vive hasta salir
de la función; conserva CONST, alias, NULL e identidad de locales y rechaza vistas
expiradas, globales homónimos y destinos físicamente solapados. Las celdas deben
ser canónicas para su declaración: un decimal escalado no se puede leer como un
INT(5) usando directamente su coeficiente. El emisor aplica sus coerciones tipadas.

El estado global se entrega al HostFrame también cuando falla el cuerpo. Se
conservan las salidas SQL y mutaciones anteriores al error, sin ejecutar las
sentencias posteriores. El callback conserva el tipo/payload original del error
del caller; un callback inválido no puede reemplazar el esquema real. Los límites
y sitios de diagnóstico son los mismos del intérprete.

`Embedded::execute_native_body`, sus variantes con límites/SQLSTATE y la ruta
interpretada comparten validación previa, dispatcher, mapa de cursores y sesión
física suministrada por el caller. OPEN captura parámetros; FETCH conserva su
binding de salida. No se añaden COMMIT/ROLLBACK/CLOSE, reconexiones o reintentos
implícitos. SQLSTATE opt-in sigue siendo un global CHAR(5) sin shadow/alias de
salidas SQL. Un módulo y un binding de programas distintos se rechazan antes de
efectos. El Driver conserva la elección del backend y sus placeholders.

## Evidencia

PASS:161 tests Rust (81 frontend,54 sesión,26 nativo),12 nuevos; Clippy
all-targets -D warnings, formato de tres crates y core sin features PASS.
Sólo se añade una dev-dependency local del ejemplo hacia el adaptador Session
existente; ningún paquete de registry ni cambio de bibliotecas del host.

Se generaron/compilaron seis módulos SQL. Las pruebas conducen los ejemplos
sql_local_hosts/sql_body/sql_procedures sobre la Session real con respuestas de
protocolo sintéticas: Total25.00, NULL/EOF, locales y referencia/CONST. Se comprueban
llamada SQL dentro de una expresión con alias en vivo (R20/N10), error SQL con
payload/origen/efecto/SQLSTATE preservados, overflow RPG posterior con N32767/R0,
rollback sólo al solicitarlo explícitamente, destinos aliasados antes del envío,
metadata incompatible y vista local expirada. Un UPDATE liga el valor11 tras
cálculo y conserva affected_rows=3 antes del COMMIT explícito. Veintisiete combinaciones de
pasos/profundidad coinciden en frame, prefijo de operaciones y diagnóstico con
el intérprete. El caller C global existente sigue pasando su prueba compilada;
no se añade ABI C de SQL.

NO EJECUTADO: dos pruebas PostgreSQL live ignoradas. SQL real y Db2 pendientes;
no hubo búsqueda de endpoints, conexiones, credenciales o servidores nuevos.
RPG completo, I/O de archivos y la integración instalada con job/PF/LF/locks/
aislamiento, ISO/full/ARM64 siguen sin calificar. Los cinco archivos F09 y sus
ensayos permanecen excluidos e intactos. Advertencia libxml heredada sin cambios;
XML no calificado. No PR editado, merge, tags, Actions manuales o backups nuevos.
