# D07BG — I/O RPG nativo sobre registros en memoria

Base `1ad72182e53088fb6aacccc9f21c039007154c95`, mismo linux400 Codex Cloud,
23/10/2026. Continúa el I/O F07/R09 del [plan original](../plan/implementation_plan.md)
y el contrato de [D07BE](D07BE-rpg-record-input.md)/[D07BF](D07BF-rpg-record-mutations.md).
No añade sintaxis de operaciones: conecta las ya implementadas al backend nativo.

## Desarrollo implementado

`IoProgram::emit_rust_module()` y `rpg-rust --input` generan control de flujo,
expresiones y procedimientos Rust, compilados por Cargo. CHAIN/SETLL/READ/READE,
WRITE/UPDATE/DELETE actual y %FOUND/%EQUAL/%EOF tienen ahora emisión explícita.
Los perfiles ordinario, SQL e I/O siguen separados; sin `--input` una fuente
DCL-F se rechaza. La emisión por sí sola no abre archivos ni ejecuta el programa.

El módulo expone `program(&IoProgram) -> NativeIoProgram`; se enlaza al programa
precompilado exacto mediante descriptor interno de declaraciones y cuerpo tipados.
Un cambio de código/schema requiere reconstruir. El descriptor no es un formato
persistido estable ni una ABI C/ILE. El caller elige RecordBinding y claves,
valida los buffers y operaciones de todas las ramas con `bind_inputs`, y ejecuta:

```rust,ignore
let native = generated::program(&program)?;
let mut frame = native.host_frame(&inputs)?;
let mut session = program.bind_inputs(files)?;
session.execute_native(&native, &mut frame)?;
```

`execute_native_with_limits` acepta los límites de pasos/profundidad existentes.
Antes de efectos se validan descriptor, frame y límites. El entry compilado no
invoca parser ni evaluación del cuerpo AST. Sólo consulta metadatos de los sitios
I/O; calcula argumentos y decide ramas/bucles en funciones Rust nativas.

El contexto enlaza las mismas celdas tipadas `SqlBinding` ya existentes (nombre
conservado por compatibilidad del API), sin despachar SQL. Reutiliza ámbitos y
alias del backend para parámetros por referencia, VALUE, CONST y locales. Las
claves se evalúan de izquierda a derecha antes de transferir el registro, incluso
si una llamada en expresión modifica datos. Los presupuestos se cuentan en los
mismos sitios que el intérprete.

La transferencia DS/archivo usa un helper compartido por intérprete y backend
compilado. Reutiliza `Inputs::operate`, validación completa del registro/clave,
identidades, índice y marcas de posición; no duplica algoritmos de CRUD. Las
mutaciones mantienen el contrato D07BF de ausencia de cambios parciales ante
un error devuelto por la operación. Los efectos de sentencias anteriores y los
cambios del buffer RPG permanecen, también ante error en procedimiento. No hay
rollback ni rewind implícitos. La posición y elegibilidad permanecen en la misma
InputSession entre llamadas; el caller puede rebobinar explícitamente.

## Evidencia reproducible

```sh
cargo test --manifest-path rpg_frontend/Cargo.toml --offline
cargo test --manifest-path sql_session/Cargo.toml --offline --all-features
cargo test --manifest-path rpg_frontend/native_example/Cargo.toml --offline
cargo run --manifest-path rpg_frontend/Cargo.toml --offline --bin rpg-rust -- \
  --input < rpg_frontend/examples/record_mutations.rpgle > /tmp/record_mutations.rs
```

`native_example/build.rs` genera y compila cuatro módulos I/O desde fuentes RPG.
Los tests usan sesiones independientes con buffers SDK reales y comparan todos
los campos, registros ordenados, estados, diagnósticos y prefijos de efectos:

- Lecturas con claves compuestas/duplicadas y READE: subtotal5.00/total17.50.
- UPDATE/DELETE/WRITE y cambio de clave: cuatro registros,6.00/13.00; ambos
  programas pasan por encode/decode y PRTF real, una página idéntica al intérprete.
- Claves con procedimiento, locales/CONST y referencia con orden de evaluación.
- Error tras borrar/actualizar, CHAIN miss, clave fuera de rango, overflow después
  de WRITE y error dentro de procedimiento; cada prefijo coincide.
- EOF/grupo, duplicados, reindexación, ejecución repetida y rewind explícito.
- Rechazo cap4096 sin cambios parciales; lectura posterior conserva posición.
- 99 combinaciones de presupuesto/profundidad sobre tres fuentes; mismos sitios
  de diagnóstico y todos los efectos, tanto antes como después de I/O.
- Descriptor/programa incompatible, frame ajeno y límite inválido antes de efectos.
- Copia desde archivo sin clave a otro con clave; cursores/estados independientes.
- CLI exige perfil I/O explícito y emite el mismo módulo que el API.

PASS:204 tests (115 frontend,54 sesión,35 nativo), diez nuevos: nueve de paridad
nativa y uno del CLI. Dos PostgreSQL live ignorados. Clippy all-targets -D warnings
y formato de los tres crates, sesión sin default-features y ejemplos anteriores
lectura/mutación PASS. Regresión nativa ordinaria, SQL y caller C incluida; todos
los grafos son locales y no incluyen libl400. Rust estable1.99.1 ya verificado en
la tanda previa, Cargo offline, sin cambios de dependencias/bibliotecas host.

Una compilación exploratoria falló por ELSEIF en el fixture, fuera del subconjunto
admitido. Se corrigió a IF; no se amplió el parser. La batería final pasó completa.

## Límites y pendientes

El código nativo se ejecuta de verdad, sobre registros de trabajo sintéticos en
memoria y con el codec/modelo reales. No equivale a PF/LF persistente ni a un
*PGM instalado. No hay endpoint SQL en estos tests; las regresiones SQL usan el
protocolo sintético previo. Db2, PostgreSQL live y XML/libxml no se califican.

Quedan integración PF/LF y catálogo, locks/transacciones, mezcla de I/O y SQL,
ABI C de archivos, formatos externos/múltiples, operaciones/tipos restantes del
lenguaje e integración instalada/ISO/full. Requieren su propia revisión de
contratos y dependencias; esta tanda no los declara resueltos. Los cinco archivos
y la operación F09 detenida permanecen intactos, sin ejecutar ni sustituirla.

Evidencia local mínima: `evidence/d07bg-native-rpg-io-20261023/` en el directorio
operativo Cloud. Publicación sólo en la WIP autorizada asociada a PR17 draft/develop;
PR sin editar, sin promoción, tags ni Actions manuales. Recuperabilidad por blobs
Git del checkpoint verificados contra el remoto; sin bundles ni backups nuevos.
