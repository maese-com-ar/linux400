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
prueba Db2. Tampoco integración con job/CALL instalado o ejecución de todo el
programa RPG con SQL.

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

Esto es una API Rust explícita, no parsing nuevo de DECLARE/OPEN/FETCH/CLOSE o
control transaccional en fuente RPG. No ejecuta todo el cuerpo del programa.
El driver libpq emite las órdenes explícitas y verifica su command tag. Sólo
se calificaron contrato/modelo y compilación del driver; ambas pruebas live
siguen ignoradas por falta de endpoint sintético autorizado. Db2 no validado.
Al extraer el driver, sus recursos siguen bajo responsabilidad del caller;
una sesión nueva no adopta handles ni cierra cursores anteriores. Los nombres
reservados l400_sql_cursor_* no sobreescriben un cursor preexistente: el backend
debe rechazar la colisión, que se entrega como error.
