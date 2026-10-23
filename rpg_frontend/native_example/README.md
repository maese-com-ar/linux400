# RPG-FREE1 compilado a código nativo

```sh
cargo test --manifest-path rpg_frontend/native_example/Cargo.toml --offline
cargo run --manifest-path rpg_frontend/native_example/Cargo.toml --offline
```

`build.rs` analiza los fuentes RPG y genera módulos Rust en OUT_DIR. Rust los
compila y enlaza antes de ejecutar las pruebas y el ejemplo. El programa de
registros usa el mismo `line_amount.rpgle`, SDK y modelos DSPF/PRTF del recorrido
interpretado; el frontend no se vuelve a ejecutar dentro de su función nativa.

También requiere `cc` y `ar` locales: compila `tests/native_call.c` con C11,
-Wall -Wextra -Werror -pedantic y lo enlaza en proceso con los exports RPG
generados. `tests/c_abi.rs` valida los buffers C resultantes mediante SDK y modelos
DSPF/PRTF reales. Las 95 comprobaciones C incluyen tipos, capacidades, contrato,
errores sin cambios parciales y alias de datos in/out permitido.
Incluyen el nuevo INT(5) lógico firmado, metadata C kind4, mínimo -32768 y overflow
nativo sin cambios parciales. La fixture no contiene ni ejecuta SQL embebido.

Las pruebas comparan resultados y diagnósticos de ambos motores, además de
asserts de valores conocidos. La aritmética y validación de registros son helpers
compartidos: la paridad por sí sola no demuestra semántica RPG general.

El binario de ejemplo es nativo para el host Cloud. El adaptador de argumentos C
local es versión 1, mismo target/arquitectura. No representa un *PGM catalogado,
ABI IBM/ILE, CALL instalado, SQL embebido ni aceptación ISO/full.
No necesita servicio, jobs, historial, terminal instalada o spool.

Para un consumidor C separado, generar `ordline.h` con rpg-c-bindgen y construir
la biblioteca con `cargo rustc --manifest-path rpg_frontend/native_example/Cargo.toml
--offline --lib -- --print=native-static-libs`. Compilar `tests/c_driver.c` con
el header generado, `rpg_frontend/include/l400_rpg_v1.h`, el archivo
`libl400_rpg_native_example.a` del target y las bibliotecas nativas que informa
Rust. No copiar flags de otra arquitectura. El driver ejecuta el mismo fixture
C y una llamada directa; las evidencias D07AU/D07AV registran los comandos exactos Cloud.


D07BD también genera seis módulos de cuerpo RPG con SQL usando la ruta explícita
SqlProgram::emit_rust_module. `tests/native_sql.rs` enlaza la metadata exacta y
conduce Session mediante execute_native_body: cursores, locales/ref/CONST,
NULL/EOF/SQLSTATE, expresiones con SQL, prefijo ante error y límites.27 combinaciones
de pasos/profundidad se comparan con el intérprete. Los resultados SQL son
respuestas de protocolo sintéticas; no hay conexión o motor real/Db2 calificado.
El entry compilado no analiza fuente ni interpreta AST. No agrega ABI C para SQL,
registro de *PGM o contexto de job instalado.

```sh
cargo test --manifest-path rpg_frontend/native_example/Cargo.toml --offline --test native_sql
```


D07BI añade el adaptador generado `Program::c_record_header`, probado con38
controles C en tests/record_bridge.rs y un caller GnuCOBOL real con13 controles
adicionales. El [script y límites](tests/cobol/README.md) compilan/enlazan
COBOL→C→RPG con los registros DSPF/PRTF existentes, sin offsets/IDs manuales.
Salida completa comparada con el intérprete y dos páginas reales,
NET9999999899000000.21. No requiere servicio instalado ni ejecuta F09.


D07BJ compila column_records.rpgle y column_control.rpgle con
Program::compile_fixed; no pasa por un intérprete en el entry nativo. Los tests
columns comparan registros/páginas/cálculos con el intérprete y diez límites;
los errores conservan coordenadas del fuente físico. Es RPG-COLUMN1 (C fijo y
sentencias libres limitadas a columnas), sin D tradicional ni RPG fijo general.
[Perfil y rechazos](../../docs/architecture/D07BJ-rpg-column-frontend.md).

## COBOL SQL opt-in

`cargo test --manifest-path rpg_frontend/native_example/Cargo.toml --offline
--features cobol-sql-native` compila los ejemplos COBSQL2 mediante GnuCOBOL
y los puentes C generados; enlaza libcob existente y Session en proceso. Requiere
`cobc`/libcob, cc/ar; admite L400_COBOL_COMPILER/L400_COBOL_LIBDIR. El build normal
sin ese feature no requiere GnuCOBOL. Control de flujo y decimales COBOL reales,
SQL de protocolo sintético. [Contrato y pendientes](../../docs/architecture/D07BK-cobol-embedded-sql.md).
No valida PostgreSQL/Db2 real, integración instalada o F09.

D07BL añade `tests/cobol_resources.rs`: diez pruebas GnuCOBOL reales para
DECLARE/OPEN/FETCH/CLOSE, bucle NULL/EOF, controles explícitos y handoff de handles.
El mismo feature compila ejemplos de cursor/transacciones y la fixture handoff;
Session/Embedded usa SQL de protocolo sintético. No transacción PF/LF, motor
real/Db2 ni F09. [Alcance y resultados](../../docs/architecture/D07BL-cobol-sql-resources.md).

D07BM cambia el origen de records.rs/ordline.h/ordline_records.h: el build captura
y recarga RecordBuild contra los DDS reales, después emite el módulo/header.
El script C/COBOL ahora comprueba además la CLI capture/check/emit y headers
idénticos. Productos regenerables en OUT_DIR/fixture, sin catálogo del servicio.
[Contrato y alcance](../../docs/architecture/D07BM-rpg-format-build-references.md).

D07BN compila también debug_values.rpgle y compara sus valores/diagnósticos con
la ejecución observada por el debugger del intérprete (tests/debugger.rs). No
instrumenta ni depura el binario nativo; no añade SQL real o servicio instalado.
