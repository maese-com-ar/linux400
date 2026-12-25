# Sesión SQL parametrizada

Driver y Session despachan una sentencia precompilada y entregan Completion o
Failure con SQLSTATE, origen y estado del procesamiento. El núcleo no elige
motor ni abre una conexión. El feature PostgreSQL/libpq es opcional.

```sh
cargo check --manifest-path sql_session/Cargo.toml --offline --no-default-features
cargo test --manifest-path sql_session/Cargo.toml --offline --all-features -- --nocapture
```

La segunda orden requiere Linux/libpq17+ instalado; aquí sólo se carga la
biblioteca y se corren fixtures de protocolo explícitos. La prueba postgres_live
está ignorada: requiere un endpoint sintético existente y autorizado, indicado
explícitamente por L400_SQL_AUTHORIZED_TEST_DSN. No arranca servidores, crea
usuarios o presume acceso por encontrar una variable.

Uso: precompilar con SqlProgram, construir su HostFrame, entregar un Driver con
sesión autorizada a Session y llamar run(plan, &mut frame). El driver conserva
la conexión; no se agregan commits o rollbacks implícitos, reconexiones o replays.
Los resultados locales y los SQLSTATE del backend se distinguen por Origin.
Completed no significa commit. Un resultado incierto bloquea nuevos despachos.

Los fragmentos/slots host son neutrales; cada driver genera sus placeholders.
El query previo del frontend es sólo preview PostgreSQL. Otra implementación
debe resolver dialecto y conversión de resultados reales; no hay driver Db2 ni
prueba Db2. La ejecución del perfil RPG interpretado usa execute_body (D07AZ);
D07BD añade el cuerpo compilado con despacho SQL; job/CALL instalado sigue pendiente.

[Contrato, evidencia y límites](../docs/architecture/D07AW-sql-session-state.md).

## Cursores y transacciones explícitas

[D07AX](../docs/architecture/D07AX-sql-cursor-transaction.md) extiende la sesión:

```rust,ignore
// driver: sesión sintética autorizada provista por el caller. El backend debe
// implementar las operaciones de recursos y reportar metadata transaccional.
let mut session = Session::new(driver);
session.transaction(Transaction::Begin)?;
let cursor = session.open_cursor(select_into_plan, &frame)?;
loop {
    let result = session.fetch_next(&cursor, &mut frame)?;
    if result.state == SqlState::NO_DATA { break; }
    // Consumir la fila validada en frame. NULL conserva el host y usa indicador.
}
session.close_cursor(&cursor)?;
session.transaction(Transaction::Commit)?;
```

El ejemplo muestra el camino exitoso. Un error se entrega al caller; éste decide
si debe pedir ROLLBACK. No hay automatismo en errores, Drop o into_driver.
Una transacción fallida rechaza COMMIT antes del envío. Una respuesta incierta
impide todos los nuevos despachos; no se reconecta ni se repite la operación.

Subconjunto: 64 cursores por sesión, sólo avance NEXT de una fila, sin HOLD,
sin actualización posicionada ni SAVEPOINT/CHAIN/aislamiento configurable.
Los parámetros se capturan al abrir; el plan SELECT INTO provee el esquema de
salida para FETCH. Los handles no se pueden usar en otra sesión o después de
CLOSE/fin de transacción. Si la conversión de una fila recibida falla, los hosts
se conservan pero la fila ya fue consumida; no se la recupera o repite.

D07AX define la API Rust explícita. D07AY añade parsing y enlace por instrucción
de DECLARE/OPEN/FETCH/CLOSE/control en RPG, sin ejecutar todo el cuerpo del programa.
El driver libpq emite las órdenes explícitas y verifica su command tag. Sólo
se calificaron contrato/modelo y compilación del driver; ambas pruebas live
siguen ignoradas por falta de endpoint sintético autorizado. Db2 no validado.
Al extraer el driver, sus recursos siguen bajo responsabilidad del caller;
una sesión nueva no adopta handles ni cierra cursores anteriores. Los nombres
reservados l400_sql_cursor_* no sobreescriben un cursor preexistente: el backend
debe rechazar la colisión, que se entrega como error.


## Enlace de instrucciones EXEC SQL

[D07AY](../docs/architecture/D07AY-rpg-exec-resources.md) permite usar la sintaxis
precompilada con la misma Session y el mismo driver:

```rust,ignore
let program = SqlProgram::precompile(include_str!("../rpg_frontend/examples/sql_cursor.rpgle"))?;
let mut frame = program.host_frame(&BTreeMap::new())?;
let mut binding = session.bind_program(&program); // No SQL se envía aquí.
binding.step(0, &mut frame)?; // DECLARE: sólo metadata local.
binding.step(1, &mut frame)?; // BEGIN explícito.
binding.step(2, &mut frame)?; // OPEN: captura parámetros.
loop {
    let StepCompletion::Fetched(row) = binding.step(3, &mut frame)? else { unreachable!() };
    if row.state == SqlState::NO_DATA { break; }
    // Consumir Id/Name/NullFlag en frame.
}
binding.step(4, &mut frame)?; // CLOSE explícito.
binding.step(5, &mut frame)?; // COMMIT explícito.
```

Es el camino exitoso; ante error el caller conserva el control y decide la
instrucción siguiente. Los índices son léxicos, también dentro de IF/ELSE, y
step no ejecuta esas ramas ni asignaciones RPG. No se debe recorrer instructions
como si fuera el cuerpo ejecutable de un programa. into_cursors transfiere los
handles si el caller necesita conservarlos después del binding, sin cerrar ni
terminar transacciones. fetch_next_into acepta un RowBinding precompilado cuando
se usan handles explícitos sin Embedded.

Calificación: contrato y modelo en proceso; no hay motor real probado en este
incremento. Las pruebas live continúan ignoradas y no se busca otro endpoint.

## Cuerpo RPG interpretado con SQL

[D07AZ](../docs/architecture/D07AZ-rpg-sql-body.md) añade el recorrido completo
del perfil soportado, incluyendo asignaciones/IF y sólo las órdenes SQL alcanzadas:

```rust,ignore
let program = SqlProgram::precompile(include_str!("../rpg_frontend/examples/sql_body.rpgle"))?;
let mut frame = program.host_frame(&BTreeMap::new())?;
let mut binding = session.bind_program(&program);
let report = binding.execute_body_with_status(&mut frame, "State")?;
assert_eq!(frame.text("Total")?, "25.00");
// El fuente contiene BEGIN, OPEN, FETCH, CLOSE y COMMIT explícitos.
```

El ejemplo presupone un driver autorizado que entrega las filas del fuente; en
esta calificación sólo se usaron respuestas sintéticas de contrato. No se ejecutó
SQL real. execute_body sin sufijo mantiene SQLSTATE sólo en los resultados;
with_status requiere CHAR(5) declarado y reservado como salida diagnóstica, sin
alias INTO. DECLARE no lo modifica y un SQLSTATE desconocido no se inventa.

BodyReport y BodyFailure conservan el prefijo de instrucciones completadas; el
segundo contiene error RPG o Failure SQL original con línea/columna. El frame
queda en manos del caller y las variables anteriores al fallo se conservan.
No hay retry, rollback o cierre automático. Un nuevo intento de ejecutar un
cuerpo es otra petición explícita; no usarlo como replay de efectos inciertos.
El caller puede elegir un step ROLLBACK presente en el fuente o tomar los handles
con into_cursors para su gestión explícita. Programas nativos SQL, motor real,
Db2 e integración instalada siguen pendientes; F09 permanece excluido.


## Bucles y procedimientos del cuerpo interpretado

[D07BA](../docs/architecture/D07BA-rpg-loop-procedure.md) integra DOW/DOU,
LEAVE/ITER y procedimientos internos sin argumentos/retorno sobre el mismo frame
y Session. execute_body utiliza el presupuesto default del intérprete, compartido
por todas las llamadas. execute_body_with_limits y
execute_body_with_status_and_limits permiten reducir pasos/profundidad con
ExecutionLimits (máximos100000/32). Un límite detiene el cuerpo con error RPG;
las decisiones de CLOSE/COMMIT/ROLLBACK siguen siendo explícitas del caller.

[sql_procedures.rpgle](../rpg_frontend/examples/sql_procedures.rpgle) usa el SQLSTATE
CHAR(5) opt-in para terminar DOW al recibir02000. ReadLine() obtiene la fila y
Accumulate() calcula el importe, sin reabrir sesión o transacción. Fixture en
proceso: Total25.00 y NULL/EOF; motor real/Db2/instalación no calificados. No se
amplió en D07BA la emisión nativa o parámetros/locales. D07BB agrega esos contratos
internos; D07BD agrega cuerpo nativo con despacho SQL. ILE sigue pendiente.


[D07BB](../docs/architecture/D07BB-rpg-typed-procedures.md) permite cálculos
interpretados con parámetros VALUE, locales automáticas y retornos tipados sobre
los datos recibidos por SQL. El ejemplo sql_typed_procedures.rpgle mantiene SQL
en ReadLine() con hosts globales, y llama Amount(Price:Qty) con Cost local.
La batería de contrato devuelve Total25.00, sin validar un motor. D07BC añade
hosts SQL locales ligados a su activación, sin reutilizar un global homónimo.
D07BD añade ejecución compilada con despacho SQL; Db2/job instalado pendientes.

[D07BC](../docs/architecture/D07BC-rpg-reference-expression-local-sql.md) mantiene
los alias de referencia/CONST y las locales del intérprete en el dispatcher.
INTO/FETCH sobre CONST o destinos/indicadores físicamente aliasados se rechazan
antes del envío. OPEN captura inputs; FETCH sólo valida sus salidas, sin volver
a ligar inputs locales de una activación terminada. SQLSTATE explícito sigue
siendo global CHAR(5), sin shadow local ni alias con salidas SQL. CLOSE/COMMIT/
ROLLBACK continúan siendo explícitos. El ejemplo sql_local_hosts.rpgle verifica
Total25.00 y global N100 con respuestas sintéticas: no valida un motor/Db2.


## Cuerpo RPG compilado

[D07BD](../docs/architecture/D07BD-native-rpg-sql-dispatch.md) agrega
`Embedded::execute_native_body(&native, &mut frame)` y variantes con
`_with_limits`, `_with_status` y `_with_status_and_limits`. El módulo se genera
con `rpg-rust --sql`/`SqlProgram::emit_rust_module` y se enlaza pasando el mismo
SqlProgram precompilado a generated::program. Un programa distinto se rechaza
antes de efectos, aunque sus hosts y planes SQL coincidan.

Se reutiliza el dispatcher y mapa de cursores existente. Cálculos, ramas, bucles
y procedimientos del cuerpo son funciones Rust compiladas; la metadata proporciona
declaraciones y planes SQL. Se conservan locales/ref/CONST, NULL, SQLSTATE explícito,
payload/origen/efecto del error y prefijo global. COMMIT/ROLLBACK/CLOSE siguen
siendo explícitos. El ejemplo nativo prueba esas rutas y límites con respuestas
de protocolo sintéticas; no valida un motor real/Db2 o integración instalada.


## SQL e I/O RPG combinado en memoria

[D07BH](../docs/architecture/D07BH-rpg-sql-record-integration.md) añade el perfil
explícito `SqlProgram::precompile_with_records(source)`. Sus `bind_file` y
`bind_records` validan archivos/formatos/claves/operaciones antes del cuerpo. El
InputSession debe pertenecer al programa tipado exacto. Una API de ejecución sin
registros rechaza ese programa antes de enviar SQL o ejecutar RPG.

```rust,ignore
let mut binding = session.bind_program(&program);
let report = binding.execute_body_with_records(
    &mut frame, &mut records, Some("State"), ExecutionLimits::default(),
)?;
// Alternativa compilada: generated::program(&program) y
// binding.execute_native_body_with_records(&native, &mut frame, &mut records,
//     Some("State"), ExecutionLimits::default()).
```

Ambas variantes comparten dispatcher, mapa de cursores, SQLSTATE opt-in, reporte
y errores originales; no hay operaciones automáticas al fallar. El cuerpo nativo
se emite con `rpg-rust --sql --input`, sin interpretar AST durante ejecución.
Los registros son working data en memoria independientes de la transacción SQL:
COMMIT/ROLLBACK no los confirma/deshace. No representa PF/LF persistente ni una
transacción común archivos/base de datos. Se preserva cada prefijo de efectos;
los recursos quedan para el caller, sin retry, reconexión o cierre implícitos.

El ejemplo [sql_records.rpgle](../rpg_frontend/examples/sql_records.rpgle) tiene
CHAIN/UPDATE, cursor con NULL/EOF, WRITE/scan y DML con total22.50; SDK/PRTF real
produce una página. Pruebas nativas/interpretadas con protocolo SQL sintético,
no motor real/Db2. Cap4096, errores SQL y límites conservan datos/recursos según
el contrato. Integración instalada/transacción compartida/SQL real siguen
pendientes; F09 intacto y excluido.

## Caller COBOL compilado

`cobol::with_cobol(&program, &mut session, |context| ...)` presta el contexto
COBSQL2 a un entry GnuCOBOL compilado con el puente C del mismo fuente/prefijo.
No elegir otro programa, retener punteros, reentrar o cambiar de hilo. El caller
foreign garantiza spans válidos y respeta la ABI local. Report.steps conserva
StepCompletion/Failure originales; el cuerpo consulta PREFIX-STATUS y SQLSTATE.
Sin conexiones ni commits/rollback/retry implícitos. [Perfil, ABI, ejemplos y
pruebas](../docs/architecture/D07BK-cobol-embedded-sql.md). Motor real/Db2 e
integración instalada pendientes; protocolo sintético calificado en esta tanda.

D07BL reutiliza Embedded para los recursos COBOL: DECLARE es metadata sin llamada,
OPEN/FETCH/CLOSE y transacciones usan los handles/estados existentes.
`Report.open_cursors` entrega handles aún válidos sin operaciones automáticas al
retornar o descartar el reporte. COMMIT/ROLLBACK explícitos invalidan WITHOUT HOLD.
[Contrato, ejemplos y pruebas compiladas](../docs/architecture/D07BL-cobol-sql-resources.md).
Driver de protocolo sintético; no motor real ni atomicidad compartida PF/LF.
