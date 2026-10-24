[D07CU](../docs/architecture/D07CU-cobol-sql-native-producer.md) añade el productor
`cobol-sql-compile`: fuente COBSQL2 arbitrario → archivo nativo, contrato y headers
para caller compatible, sin catálogo/runtime. `cobol-sql --part header` declara
el entry existente por dirección de puntero. Requiere herramientas existentes;
no descarga/instala. El test GnuCOBOL real usa `--features native-cobol-producer-tests`;
SQL sintético y aceptación instalada/Db2 pendientes. No sustituye cob400c integrado.

# Frontend RPG libre y bindings de registros

[D07CH](../docs/architecture/D07CH-rpg-compiler-producer.md) añade el productor
`source_tools/rpg400c`: contrato input/output, descriptor de bindings ligado al
SHA256 del fuente y enlace final con frontend/runtime reales y compatibles.
Dos ELF fueron enlazados e inspeccionados, sin ejecutarlos ni instalarlos.
Toolchain/worker/metadata y despacho PDM siguen pendientes de integración.

[D07CG](../docs/architecture/D07CG-rpg-entry-object.md) añade `--artifact entry-object`:
objeto ELF con entrada y bindings de texto explícitos (`--parameters`, `--results`).
Reutiliza tipos/INZ y declara las FFI existentes; no reconstruye contexto ni
registra compiladores. Los objetos se compilan e inspeccionan, sin enlace final,
ejecución o instalación. El modo archive y su ABI C siguen disponibles.

[D07CF](../docs/architecture/D07CF-rpg-compile-diagnostics.md) conecta los errores
de `rpg-compile` con el formato de diagnósticos PDM/SEU y la localización del F21
existente. El circuito reproducible falla, localiza, corrige, construye y llama
el artefacto desde C real; una recompilación inválida conserva el resultado
anterior. Es un circuito local, sin compilador/objeto/CALL instalados ni F09.

[D07CE](../docs/architecture/D07CE-rpg-native-compiler.md) añade `rpg-compile`:
fuente libre o RPG-COLUMN1 arbitrario → biblioteca estática nativa y header C
del mismo programa, sin modificar las fixtures de Cargo. Toolchain/rlib/deps
explícitos, salida nueva sin overwrite, fallo con logs y sin BUILD_OK.
Incluye caller C real reproducible; no instala *PGM/*MODULE ni integra SQL/I/O
o el runtime. PF/LF persistentes siguen pendientes de formato/atomicidad e
integración con autoridades/catálogo existentes.

[D07BS](../docs/architecture/D07BS-rpg-dds-response-build.md) enlaza CF/CA de DDS
con DS de control/principal/fila en RPG interpretado y compilado. Selección
explícita de fila, metadata tipada, CA sin datos, contratos de build capturados
y CLI response-capture/check/emit. PASS279Rust/14nuevos y puentes C nativos con
paridad byte a byte; sólo en proceso, sin EXFMT/*IN ni integración instalada.

`l400-rpg-frontend` compila el perfil explícito RPG-FREE1 a un AST tipado y lo
evalúa en memoria. Incluye declaraciones CHAR/PACKED/IND, estructuras QUALIFIED,
INZ literal, asignaciones, cálculo decimal exacto y condiciones. Su backend Rust
emite funciones que Cargo compila a código nativo. El adaptador C local v1 usa
argumentos de texto tipado; no registra programas en Linux/400 ni implementa
una ABI IBM/ILE o un *PGM instalado.

```sh
cargo test --manifest-path rpg_frontend/Cargo.toml --offline
cargo test --manifest-path prtf_compiler/Cargo.toml --offline --test logical
cargo run --manifest-path rpg_frontend/Cargo.toml --offline --bin rpg-check \
  < rpg_frontend/examples/line_amount.rpgle
cargo run --manifest-path rpg_frontend/Cargo.toml --offline --example rpg_records
cargo run --manifest-path rpg_frontend/Cargo.toml --offline --bin rpg-rust \
  < rpg_frontend/examples/line_amount.rpgle > /tmp/line_amount.rs
cargo test --manifest-path rpg_frontend/native_example/Cargo.toml --offline
cargo run --manifest-path rpg_frontend/native_example/Cargo.toml --offline
cargo run --manifest-path rpg_frontend/Cargo.toml --offline --bin rpg-c-bindgen -- \
  --prefix ordline --part header < rpg_frontend/examples/line_amount.rpgle
```

El programa [.rpgle](examples/line_amount.rpgle) transforma registros DSPF/PRTF
reales mediante RecordAdapter, rechaza cantidades negativas y calcula los
importes. Los renderizadores existentes generan dos páginas de pantalla e informe
con total 9999999899000000.21. CHAR se rellena con espacios hasta su longitud.

Bindings y ejecución son estructurales, sin servicio, CALL instalado, jobs,
historial, terminal o spool. SQL embebido usa el dispatcher explícito D07AZ sobre
Session para el perfil interpretado y, por D07BD, para el cuerpo compilado; su
integración instalada sigue pendiente.
D07BC admite DOW/DOU y procedimientos internos con VALUE/referencia/CONST,
locales y retornos, también llamadas en expresiones, en intérprete y nativo.
D07BD añade la ruta explícita compilada para SQL. D07BE añade un perfil de
lectura de archivos en memoria y D07BF agrega WRITE/UPDATE/DELETE actual.
D07BJ añade cálculos C fijos con declaraciones libres de columnas; D tradicional,
RPG fijo general, FOR, arrays e I/O instalado siguen pendientes.
[Contrato, límites y evidencia](../docs/architecture/D07AS-rpg-record-frontend.md).

SQL embebido tiene una entrada separada de precompilación; estos comandos sólo
preparan/inspeccionan bindings, sin ejecutar SQL:

```sh
cargo run --manifest-path rpg_frontend/Cargo.toml --offline --bin rpg-sql-plan \
  < rpg_frontend/examples/sql_hosts.rpgle
cargo run --manifest-path rpg_frontend/Cargo.toml --offline --example sql_host_binding
```

`sql::SqlProgram` prepara parámetros TEXT tipados y aplica filas provistas por el
caller a un HostFrame; el ejemplo etiqueta su fila como sintética. NULL usa un
indicador firmado `INT(5)`, distinto del booleano IND. INT(5) lógico conserva
-32768..32767 en intérprete, backend nativo y adaptador C. No implica ABI packed.
`Program::compile` sigue rechazando EXEC SQL para evitar ejecutar una fuente
parcialmente. [Parsing, binding y ejecución pendiente](../docs/architecture/D07AV-sql-host-null.md).

El ejemplo nativo usa `build.rs` para generar y compilar el módulo antes de
ejecutarlo. El cuerpo generado contiene locales tipadas y control de flujo Rust;
no vuelve a analizar ni interpretar el AST. El informe y pantalla se producen con
los mismos bindings/modelos reales. [Backend y límites](../docs/architecture/D07AT-rpg-native-backend.md).

`Program::c_header` y `emit_c_module` generan el contrato de argumentos y export
C del mismo fuente. [ABI local y ejemplo C](../docs/architecture/D07AU-rpg-c-abi.md):
parámetros opcionales por ID de variable, resultados por referencia, esquema
completo comprobado y buffers sin cambios parciales al fallar. No son parámetros
formales DCL-PI, SQL NULL ni ejecución SQL embebida.

El crate separado [sql_session](../sql_session/README.md) despacha un plan por
llamada mediante un Driver y devuelve SQLSTATE/origen/estado explícitos. Los
fragmentos y slots host son neutrales; query sigue siendo preview PostgreSQL
compatible, no la elección de backend del adaptador. El driver libpq es opcional.
Sus contratos y carga de biblioteca fueron probados; no hubo conexión/consulta
real ni validación Db2. D07AZ ejecuta el cuerpo del perfil interpretado mediante
Session; D07BD permite despachar desde funciones compiladas. Motor SQL real, Db2
y contexto de job instalado siguen pendientes.

[D07AY](../docs/architecture/D07AY-rpg-exec-resources.md) añade la sintaxis EXEC SQL
DECLARE CURSOR/OPEN/FETCH INTO/CLOSE y BEGIN/START TRANSACTION/COMMIT/ROLLBACK.
El ejemplo [sql_cursor.rpgle](examples/sql_cursor.rpgle) puede inspeccionarse con
rpg-sql-plan. instructions() incluye todas las órdenes en orden léxico;
statements() sigue exponiendo sólo SQL directo SELECT INTO/DML. Se rechazan
opciones fuera del perfil, nombres no declarados y listas de hosts inválidas.

[Session::bind_program](../sql_session/README.md) enlaza cada instrucción con el
contrato de sesión. El caller elige un step; no se ejecuta automáticamente el
cuerpo RPG ni sus IF/asignaciones. Las guardas impiden intérprete/nativo parcial.
Las pruebas son de parsing, binding y protocolo en proceso, no ejecución en motor
real ni job instalado. Db2 pendiente y F09 excluido, sin cambios de bibliotecas.

[D07AZ](../docs/architecture/D07AZ-rpg-sql-body.md) permite interpretar el cuerpo
completo del perfil actual con SQL, asignaciones e IF/ELSE reales. execute_with
requiere un dispatcher explícito y ejecuta sólo SQL alcanzado por las ramas;
no abre conexiones ni añade control transaccional. Conserva el frame al fallar y
distingue BodyError RPG/SQL con ubicación. Program::execute ordinario y la emisión
nativa mantienen la guarda contra SQL; el nuevo recorrido no agrega RPG completo,
bucles, I/O de archivos ni código nativo SQL.

El ejemplo [sql_body.rpgle](examples/sql_body.rpgle) se ejecuta en proceso mediante
Session::bind_program/execute_body_with_status. Con respuestas de protocolo
sintéticas comprueba Total25.00, NULL y EOF; no prueba ejecución de un motor real.


[D07BA](../docs/architecture/D07BA-rpg-loop-procedure.md) incorpora DOW/DOU,
LEAVE/ITER y DCL-PROC/END-PROC internos sin argumentos/resultado, interfaz vacía
opcional y RETURN. Se ejecutan sobre los globales tipados, con llamadas anticipadas
y un presupuesto compartido de100000 pasos/profundidad32, reducible con
ExecutionLimits. El límite produce diagnóstico; no modifica la seguridad del host.

El ejemplo [sql_procedures.rpgle](examples/sql_procedures.rpgle) consume el cursor
hasta EOF mediante DOW y dos procedimientos. Sus tests usan respuestas sintéticas
y componentes reales; no validan un motor. El soporte nativo de estas construcciones se
añadió en D07BB para programas sin SQL y D07BD agrega despacho SQL desde el cuerpo
compilado. Motor real/ILE/instalación siguen pendientes.


[D07BB](../docs/architecture/D07BB-rpg-typed-procedures.md) añade parámetros VALUE
(máximo16), DCL-S locales por activación y resultados tipados en DCL-PI/RETURN.
Llamada void como Nombre(args); o Destino=Nombre(args);, argumentos separados
por dos puntos. Las conversiones son exactas; no hay copy-out ni locales
STATIC/estructuras locales. D07BC amplía modos, expresiones y hosts SQL locales.

El backend genera funciones Rust nativas para el control de flujo/procedimientos,
con límites compartidos, sin ejecutar AST. La paridad compilada incluye recursión,
locales/lexical scope, caracteres/indicadores, límites y el caller C global existente.
[typed_procedures.rpgle](examples/typed_procedures.rpgle) muestra el perfil sin SQL;
[sql_typed_procedures.rpgle](examples/sql_typed_procedures.rpgle) usa el intérprete
con Session y hosts globales. D07BD añade el cuerpo compilado con despacho SQL; motor real, Db2 e ILE no
están calificados.

[D07BC](../docs/architecture/D07BC-rpg-reference-expression-local-sql.md) añade
referencia mutable por defecto (variable del tipo exacto) y CONST (alias exacto
de lectura o temporal convertido), con alias en vivo y forwarding. Permite
llamadas en argumentos, cálculo, condiciones y RETURN. El perfil evalúa de
izquierda a derecha, conserva cortocircuito y evalúa RHS antes del destino en
compound; ese orden explícito no es una garantía de compatibilidad IBM.
[reference_expressions.rpgle](examples/reference_expressions.rpgle) verifica la
misma semántica en intérprete y funciones Rust compiladas, sin AST en ejecución.

Los hosts/indicadores SQL locales se ligan a la activación correcta; no se pueden
usar después de finalizarla ni contra un global homónimo. Referencias reciben
las salidas SQL; CONST y destinos físicamente aliasados se rechazan antes del
envío. OPEN captura inputs y FETCH no los vuelve a ligar. El ejemplo
[sql_local_hosts.rpgle](examples/sql_local_hosts.rpgle) calcula Total25.00 con
locals, NULL/EOF y estado global observado por CONST; conserva global N100.
Las pruebas usan respuestas de protocolo en proceso, sin motor real. SQLSTATE
opt-in requiere global CHAR(5) sin shadow/alias de INTO; D07BD añade la ruta
nativa explícita. Motor real e instalación siguen pendientes.


[D07BD](../docs/architecture/D07BD-native-rpg-sql-dispatch.md) permite emitir el
cuerpo compilado con `SqlProgram::emit_rust_module()` o `rpg-rust --sql`. El módulo
requiere el mismo SqlProgram precompilado y un dispatcher explícito: el entry
no analiza fuentes ni interpreta AST. Su descriptor interno compara el programa
completo y exige reconstruir el módulo si cambia; no es ABI persistida/ILE.
`NativeSqlProgram::execute_with` conserva tipos de error y prefijo de globales;
`Session::bind_program(...).execute_native_body_with_status(...)` comparte
cursores, transacciones y SQLSTATE del adaptador. Los ejemplos SQL existentes
se compilan/ejecutan en native_example con respuestas sintéticas: motor real/Db2
y job instalado pendientes. D07BE incorpora DCL-F y lectura interpretada de
registros en un perfil separado; D07BG conecta su backend nativo en memoria.
D07BH conecta además el perfil SQL/I/O explícito en memoria.


[D07BE](../docs/architecture/D07BE-rpg-record-input.md) agrega `io::IoProgram`
para DCL-F con USAGE(*INPUT), KEYED opcional y CHAIN/SETLL/READ/READE. Una lectura
requiere DS QUALIFIED global; %FOUND/%EQUAL/%EOF requieren archivo explícito.
El caller enlaza el RecordBinding/codec L400TXT1 existente y claves completas,
y proporciona registros a InputFile/InputSession. Los snapshots se validan antes
del cuerpo; el adaptador realiza búsqueda/posicionamiento reales en memoria,
con claves decimales exactas y duplicados estables. No representa un PF/LF
instalado. D07BF agrega mutaciones en memoria y D07BG su ejecución nativa.
D07BH añade el perfil SQL combinado explícito.

```sh
cargo run --manifest-path rpg_frontend/Cargo.toml --offline --bin rpg-check -- \
  --input < rpg_frontend/examples/record_input.rpgle
cargo run --manifest-path rpg_frontend/Cargo.toml --offline --example input_records
```

El ejemplo lee cuatro registros sintéticos, suma dos duplicados a5.00 y el total
a17.50, y genera una página con el modelo PRTF real. Sin salida de spool o runtime.
READ/READE conservan el buffer al no encontrar datos. Tras EOF o CHAIN miss el
perfil exige reposicionar con éxito; ejecutar otro cuerpo no rebobina archivos.
`InputSession::rewind` permite reset explícito al caller. Máximo16 archivos,
4096 registros por archivo y16MiB de bytes de entrada acumulados.


[D07BF](../docs/architecture/D07BF-rpg-record-mutations.md) amplía USAGE a listas
*INPUT/*OUTPUT/*UPDATE/*DELETE y agrega `write archivo DS`, `update archivo DS`
y `delete archivo` (actual). Update/delete incluyen lectura; output permite WRITE.
La lectura establece una identidad actual estable; mutaciones exitosas consumen
su elegibilidad. UPDATE permite cambiar claves y mantiene duplicados; DELETE
actual no busca por la clave que el programa haya editado en el buffer.

Antes de cambiar datos se valida el registro completo, claves/capacidad e índice
candidato. Errores devueltos conservan el estado de esa operación; el prefijo de
sentencias ya ejecutadas permanece. Las marcas de posición sobreviven inserciones,
borrados y cambios de clave según el contrato D07BF. Los nombres InputFile/
InputSession se conservan; contienen registros de trabajo en memoria. `records`
exporta copias SDK propias; `rewind` reinicia el cursor sobre los datos actuales.

```sh
cargo run --manifest-path rpg_frontend/Cargo.toml --offline --example input_records -- --mutate
cargo test --manifest-path rpg_frontend/Cargo.toml --offline --test record_mutations
```

El nuevo ejemplo usa cuatro registros sintéticos, produce subtotal6.00/total13.00
y una página PRTF real en proceso. DELETE por clave, formatos/opciones/tipos y
parciales restantes, PF/LF persistente/locks/transacciones e integración
instalada siguen pendientes. D07BG añade I/O nativo en memoria y D07BH SQL combinado. No califica durabilidad ante caídas ni F09.


[D07BG](../docs/architecture/D07BG-native-rpg-record-io.md) conecta las siete
operaciones de registros y %FOUND/%EQUAL/%EOF al cuerpo RPG generado/compilado.
`IoProgram::emit_rust_module()` y `rpg-rust --input` emiten funciones Rust; su
`program(&metadata)` exige el mismo IoProgram precompilado. El caller valida
bindings y archivos con `bind_inputs`, luego llama a
`InputSession::execute_native(&native, &mut frame)`; la variante
`execute_native_with_limits` recibe el mismo ExecutionLimits del intérprete.
No se analiza fuente ni se interpreta el cuerpo AST en ese entry compilado.

Se reutilizan los registros/índices/cursor y validaciones de D07BE/BF, junto con
las celdas tipadas del backend y los ámbitos de procedimientos. La evaluación
nativa conserva orden de claves/argumentos, referencia/CONST/locales, límites,
diagnósticos y efectos anteriores a un error. La sesión conserva posición entre
llamadas: sólo `rewind` del caller la reinicia. Archivo sin clave y copia a otro
con clave están probados. El contrato interno incluye cuerpo/declaraciones,
requiere reconstrucción si cambia y no representa ABI estable C/ILE.

```sh
cargo run --manifest-path rpg_frontend/Cargo.toml --offline --bin rpg-rust -- \
  --input < rpg_frontend/examples/record_mutations.rpgle > /tmp/record_mutations.rs
cargo test --manifest-path rpg_frontend/native_example/Cargo.toml --offline --test native_io
```

El primer comando sólo emite; el segundo genera, compila y ejecuta los cuerpos
reales con datos sintéticos en memoria, compara todos los campos/registros/estados
con el intérprete y renderiza PRTF real. Lectura:5.00/17.50; mutaciones:6.00/13.00.
Persistencia PF/LF, locks/transacciones compartidas con SQL, catálogo/CALL,
ABI C para I/O e integración instalada siguen pendientes. No califica un motor
SQL/Db2, ISO/full, ni la operación F09 excluida.


[D07BH](../docs/architecture/D07BH-rpg-sql-record-integration.md) conecta SQL y
registros en un mismo cuerpo interpretado o compilado. Requiere
`SqlProgram::precompile_with_records`, `bind_file`/`bind_records` y registros
tipados del programa exacto. `rpg-rust --sql --input` emite el módulo nativo;
`Embedded::execute_body_with_records` o `execute_native_body_with_records` reciben
frame, InputSession, SQLSTATE opt-in y límites explícitos. Las APIs de bajo nivel
`execute_with_records` aceptan callback SQL; conservan su tipo de error original.

[sql_records.rpgle](examples/sql_records.rpgle) actualiza un registro leído por
clave usando un host SQL por referencia, incorpora sólo filas no NULL de un cursor
y calcula cinco filas/22.50, con SDK/PRTF real. Las pruebas compilan el cuerpo y
comparan campos/registros/estados, consultas/parámetros y errores con el intérprete.
SQL usa respuestas sintéticas: no se ejecuta un motor/Db2. SQL COMMIT/ROLLBACK no
confirma ni deshace esos registros en memoria; persistencia/transacción compartida
PF/LF/SQL e integración instalada siguen pendientes. F09 permanece excluido.

```sh
cargo test --manifest-path rpg_frontend/native_example/Cargo.toml --offline --test sql_records
cargo run --manifest-path rpg_frontend/Cargo.toml --offline --bin rpg-rust -- \
  --sql --input < rpg_frontend/examples/sql_records.rpgle > /tmp/sql_records.rs
```


[D07BI](../docs/architecture/D07BI-cross-language-record-bridge.md) conecta
registros SDK a la ABI RPG nativa existente.
`Program::c_record_header(prefix, &input_adapter, &output_adapter)` genera un
header C11 autocontenido con `prefix_records`: una DS entrada y otra salida,
descriptores/IDs/getters/setters generados, bytes y longitud de salida intactos
al fallar. Input/output pueden compartir storage válido. Otras variables usan
sus defaults; los flags ajenos a la DS se consultan por la ABI C existente.

El [caller COBOL real](native_example/tests/cobol/README.md) usa ese adaptador
sin convertir campos manualmente; compilación nativa, SDK y DSPF/PRTF verifican
los mismos registros del intérprete y total9999999899000000.21. No ABI ILE, SQL,
CALL/catalogación/jobs o datos persistentes instalados. El
[corte de alcance](../docs/plan/scope-cut-20261023.md) separa componentes completos,
familias parciales, desarrollo ausente y pruebas reales aún pendientes.


[D07BJ](../docs/architecture/D07BJ-rpg-column-frontend.md) añade RPG-COLUMN1:
`Program::compile_fixed(source)`, `rpg-check --fixed` y `rpg-rust --fixed`.
Admite cálculos C en columnas (opcode26–35, expresión36–80) y sentencias libres
con6–7 blancos/código8–80, incluidas declaraciones y procedimientos existentes.
No requiere **FREE y no detecta formato automáticamente. Conserva coordenadas
físicas en errores y código nativo; ambos frontends comparten comprobador/AST.

C admite EVAL, IF/ELSE/ENDIF, DOW/DOU/ENDDO, LEAVE/ITER y RETURN sin valor, con
operandos/opciones acotados. Rechaza D/H/F/I/O/P tradicionales, indicadores/ciclo,
factor1, extenders, continuaciones C, directivas, código después de80, SQL/DCL-F
(o sus flags combinados), tabs/controles y construcciones restantes. D tradicional
requiere detalle semántico aún no acreditado por las referencias IBM bloqueadas;
no se lo acepta por aproximación. No representa RPG fijo/IBM general.

```sh
cargo run --manifest-path rpg_frontend/Cargo.toml --offline --bin rpg-check -- \
  --fixed < rpg_frontend/examples/column_records.rpgle
cargo test --manifest-path rpg_frontend/native_example/Cargo.toml --offline --test columns
```

El fuente de columnas se genera/compila de verdad y produce los mismos registros,
dos páginas DSPF/PRTF y NET9999999899000000.21 del ejemplo libre. No integra el
compilador instalado, catálogo/CALL, SQL, jobs/historial/spool ni F09.

## COBOL SQL compilado, perfil explícito COBSQL2

[D07BK](../docs/architecture/D07BK-cobol-embedded-sql.md) añade la entrada
`cobol_sql::CobolSqlProgram` / `cobol-sql --prefix CSQL --part cobol|c`.
[D07BL](../docs/architecture/D07BL-cobol-sql-resources.md) amplía SELECT/DML con
DECLARE/OPEN/FETCH/CLOSE y BEGIN/COMMIT/ROLLBACK explícitos sobre Session/Embedded.
Los ejemplos [SELECT/UPDATE](examples/sql_hosts.cob), [INSERT/DELETE](examples/sql_dml.cob),
[cursor](examples/sql_cursor.cob) y [transacciones](examples/sql_transactions.cob)
ejecutan control de flujo GnuCOBOL real, hosts X/COMP-3/COMP-5, NULL/SQLSTATE.
Report entrega handles abiertos sin cleanup implícito. Sin SCROLL/HOLD,
SQLCA/COPY/arrays/hosts cualificados; límites y nombres en el contrato. Regenerar
y recompilar los puentes COBSQL1 para COBSQL2. SQL de pruebas sintético,
sin motor real/Db2, PF/LF compartido, catálogo instalado o F09; COBOL SQL general
permanece parcial. Los comentarios SQL de bloque (también anidados) separan
`END-EXEC` sin exigir un espacio adicional: `select 1/**/end-exec`. El terminador
no se reconoce dentro de comentarios/literales ni como prefijo de otro nombre.

## Construcción con referencias a formatos

[D07BM](../docs/architecture/D07BM-rpg-format-build-references.md) añade
`record_build::RecordBuild` y `rpg-record-build capture|check|emit`. Captura fuente
RPG-FREE1 exacta y una referencia de entrada/salida DS→LIB/FILE/FORMAT; recarga
contra manifiestos DDS reales antes de generar el header y módulo nativos.
El build del recorrido C/COBOL→RPG ya usa esa descripción recargada. CLI sin
stdout parcial ante error; sin descubrimiento de rutas, runtime, registro de un
*PGM o F09. Los formatos/versiones/límites y comandos reproducibles están en el
contrato; no es un manifiesto de ejecutable ni una firma de procedencia.

## Depuración por fuente del intérprete

[D07CR](../docs/architecture/D07CR-seu-local-debug-dialog.md) conecta ese motor al
buffer actual de SEU mediante F22 y el driver puro
`l400_source_tools::debugger::dialog::{Request, run, Panel, Outcome}`.
El caller pinta Panel/entrega teclas normalizadas o EOF/error; no se añade I/O
al crate. Formato explícito y F5 separado, declaraciones sin inputs externos,
una invocación, pasos/ayuda/EOF y regreso al editor sin guardar. No SQL/I/O,
programa instalado o aceptación de PDM/SEU completo.


[D07BN](../docs/architecture/D07BN-rpg-source-debugger.md) añade debug_sites/debug
y `rpg-debug --source PATH [--fixed] [--break LINE[:COLUMN]]`. Entrada, breakpoints,
step/next/out/continue, valores tipados exactos, locales/globales/ref/CONST y stack
se inspeccionan sobre el Engine real. Comandos por stdin; EOF/quit detienen sin
completar. [Fuente reproducible](examples/debug_values.rpgle); --help enumera
comandos/límites. No debugger nativo/instalado, SQL/I/O, procesos o F09. La paridad
con el módulo compilado verifica valores, no depuración de ese módulo.

## Referencias cruzadas de símbolos

[D07BO](../docs/architecture/D07BO-rpg-symbol-references.md) añade
`Program::cross_reference` y `rpg-xref --source PATH [--fixed]
[--symbol '*GLOBAL/NAME'|PROCEDURE/NAME]`. Definiciones tipadas y posiciones de
lectura/escritura, llamadas y argumentos VALUE/referencia/CONST se resuelven por
ámbito desde el AST. TSV estable y filtro exacto; incluye fuente no alcanzada,
sin evaluar llamadas ni inferir efectos transitivos/aliases o símbolos sin uso.
Ese perfil puro no infiere SQL/I/O ni programa instalado. --help enumera límites.

[D07BU](../docs/architecture/D07BU-rpg-sql-io-references.md) añade análisis tipado
mediante `SqlProgram::cross_reference`, `IoProgram::cross_reference` y
`rpg-xref --source PATH --profile sql|io|sql-io`. Los perfiles son explícitos:
hosts/NULL locales y globales, cursores y DCL-F/operaciones/status, y DS completas
con coordenadas del AST. Declarar un parámetro de cursor indica enlace diferido,
sin fabricar una lectura en OPEN. Recursos File/Cursor usan identidad separada;
no se infieren tablas SQL ni se expanden campos implícitos de un operando DS.
El TSV conserva DEF/REF y añade RESDEF/RESREF; filtro --symbol sólo muestra ese
símbolo exacto. Sin ejecutar fuente, archivos, sesiones SQL o runtime instalado.
`--fixed` y `--profile` son mutuamente excluyentes; pure sigue siendo el default.
Regenerar módulos SQL/I/O nativos tras el cambio de metadata interna. Sin cambios
de ABI C, debugger, F09 o aceptación instalada.
