# D07BH — SQL e I/O RPG en un mismo cuerpo

Base `a4d03265046548065baa5a118adaf7ec8c0be616`, mismo linux400 Codex Cloud,
23/10/2026. Conecta el dispatcher SQL existente con el I/O en memoria D07BE/BF/BG.
No añade persistencia, recuperación, endpoints ni integración instalada.

## Desarrollo implementado

`SqlProgram::precompile_with_records` acepta el perfil combinado explícito:
requiere DCL-F y EXEC SQL; ambos conservan sus contratos y límites existentes.
Los compiladores ordinario/SQL solo/I/O solo continúan rechazando una fuente
combinada. `rpg-rust --sql --input` (en cualquier orden) emite su cuerpo Rust;
flags desconocidos/duplicados se rechazan, sin salida parcial de módulo.

`SqlProgram::bind_file` y `bind_records` reutilizan el binding y el modelo de
registros. Cada archivo, clave y operación de todas las ramas se valida antes de
poder ejecutar efectos. La sesión de registros queda asociada al programa tipado
exacto, incluidas sus sentencias; no se permite conectarla a otro con sólo el
mismo schema. Sin registros explícitos, las APIs SQL previas rechazan el cuerpo
combinado antes de SQL/RPG. La API I/O sin dispatcher también lo rechaza antes
de efectos. Un módulo nativo de otro programa exige reconstrucción.

```rust,ignore
let program = SqlProgram::precompile_with_records(source)?;
let files = program.bind_records(validated_files)?;
// generated::program usa el módulo previamente generado y compilado por Cargo.
let native = generated::program(&program)?;
let mut frame = program.host_frame(&inputs)?;
let mut files = files;
let mut binding = session.bind_program(&program);
binding.execute_native_body_with_records(
    &native, &mut frame, &mut files, Some("State"), ExecutionLimits::default(),
)?;
```

`Embedded::execute_body_with_records` es la variante interpretada, sin argumento
native. Las dos reciben límites y SQLSTATE opt-in explícitos; reutilizan el mismo
dispatcher, mapa de cursores y reporte de instrucciones SQL. Las APIs de bajo
nivel `SqlProgram::execute_with_records` y `NativeSqlProgram::execute_with_records`
reciben frame, registros, límites y un callback SQL del caller. No sintetizan un
estado o variable diagnóstica. El callback conserva su tipo de error original.

El intérprete conecta los registros al Engine existente. El módulo compilado
usa el mismo SqlContext y las mismas celdas/ámbitos, junto con la transferencia
de registros compartida de D07BG. Expresiones, ramas, bucles y procedimientos
son funciones Rust compiladas; los sitios I/O y planes SQL son metadata. No se
analiza fuente ni se interpreta el cuerpo AST al ejecutar ese entry nativo.

## Datos y transacciones independientes

Los registros son working data en memoria del caller. SQL BEGIN/COMMIT/ROLLBACK
sólo despachan al driver SQL. No confirman ni deshacen esos registros. Un error
RPG/I/O/SQL detiene el cuerpo y conserva los efectos previos en ambos contratos;
no añade COMMIT, ROLLBACK, CLOSE, rewind, reintento ni reconexión. La posición de
registros y los handles SQL permanecen en sus respectivas sesiones. Esto no
implementa la transacción compartida PF/LF/base de datos del runtime instalado.

## Ejemplo y pruebas

[sql_records.rpgle](../../rpg_frontend/examples/sql_records.rpgle) parte de cuatro
registros sintéticos. CHAIN obtiene A/2; un procedimiento recibe AMOUNT por
referencia y ID por CONST, cambia el host y solicita un valor SQL. UPDATE guarda
2.25. Un cursor SQL devuelve C/3/4.00, luego D/4/NULL y EOF. Sólo la fila no NULL
pasa a WRITE; una lectura de registros calcula cinco filas, subtotal4.00 y
grand22.50. DML SQL recibe ese total y el fuente contiene COMMIT o ROLLBACK
explícitos elegidos por Undo. El SDK y PRTF reales producen una página igual en
intérprete y nativo. Las respuestas SQL son de protocolo sintético, no de motor.

```sh
cargo test --manifest-path rpg_frontend/native_example/Cargo.toml --offline --test sql_records
cargo test --manifest-path rpg_frontend/Cargo.toml --offline --test sql_records
cargo run --manifest-path rpg_frontend/Cargo.toml --offline --bin rpg-rust -- \
  --sql --input < rpg_frontend/examples/sql_records.rpgle > /tmp/sql_records.rs
```

PASS:214 tests (118 frontend,54 sesión,42 nativo), diez nuevos: siete de ejecución
combinada compilada/interpretada y tres de parsing/binding/CLI. Dos PostgreSQL
live ignorados. Clippy all-targets -D warnings/formato de tres crates, sesión
core sin features y ejemplos anteriores de registros PASS. Todos los grafos
son locales y no incluyen libl400; Cargo offline, sin cambiar dependencias ni
bibliotecas host. Rust estable1.99.1 verificado en tandas previas del mismo día.

La paridad compara todos los campos declarados del ejemplo, buffers SDK ordenados,
estados de archivos, consultas/parámetros, estados de transacción, reportes SQL,
diagnósticos y efectos anteriores al error. Cubre NULL/EOF, referencia/CONST,
ROLLBACK explícito con registros conservados, errores SQL en tres puntos,
cap4096 después de UPDATE/OPEN/FETCH conservando cursor/transacción, y36
combinaciones de límites/profundidad. Programa/session incompatible o registros
no suministrados fallan antes de enviar SQL. Se conserva el error tipado del
callback y no se agregan operaciones implícitas al detenerse el cuerpo.

## Límites pendientes

Desarrollo combinado en proceso sí implementado y probado; persistencia PF/LF,
transacción compartida SQL/archivos, locks, catálogo/CALL, ABI C de I/O y el resto
del lenguaje/integración instalada siguen pendientes. No califica un motor SQL,
PostgreSQL live, Db2, XML/libxml, ISO/full ni compatibilidad IBM completa.
Los cinco archivos y la operación F09 detenida permanecen intactos: no se ejecutó
ni sustituyó esa operación. Sin manipulación de procesos, señales o cambios de permisos/seguridad.

Evidencia mínima local: `evidence/d07bh-rpg-sql-record-integration-20261023/` en el
directorio operativo Cloud. Publicación sólo en la misma WIP asociada a PR17
draft/develop, sin editar PR ni promover ramas. Recuperabilidad por blobs Git
verificados contra remoto; sin nuevos bundles/backups. Target propio regenerable
retirado sólo tras finalizar Cargo y comprobar bloqueo exclusivo y preservación.
