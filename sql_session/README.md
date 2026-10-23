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
la conexión; no se agregan commits, rollbacks, reconexiones o replays.
Los resultados locales y los SQLSTATE del backend se distinguen por Origin.
Completed no significa commit. Un resultado incierto bloquea nuevos despachos.

Los fragmentos/slots host son neutrales; cada driver genera sus placeholders.
El query previo del frontend es sólo preview PostgreSQL. Otra implementación
debe resolver dialecto y conversión de resultados reales; no hay driver Db2 ni
prueba Db2. Tampoco integración con job/CALL instalado o ejecución de todo el
programa RPG con SQL.

[Contrato, evidencia y límites](../docs/architecture/D07AW-sql-session-state.md).
