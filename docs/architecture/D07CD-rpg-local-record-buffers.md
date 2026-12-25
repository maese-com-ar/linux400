# D07CD — I/O RPG con buffers privados de procedimientos

23/10/2026. Base `041becc2975571da86accb5bfa89e02fdb7ae476` (D07CC), mismo
linux400 Codex Cloud. Continúa los requisitos **R09/F07 originales** de acceso
a registros y procedimientos, y R08 de referencias/navegación. No incorpora los
[features futuros Code for IBM i/TN5250](../plan/future-client-features.md).

## Brecha cerrada

D07CC permitía estructuras calificadas locales, pero el parser de I/O exigía
DS global incluso dentro de un procedimiento. La reproducción previa conserva
el rechazo en línea2, columna260 de la fixture mínima: `Input target requires
an explicit global QUALIFIED data structure`. Obligar a usar un único buffer
global impedía que una rutina conservara su fila mientras otra llamada avanzaba
el mismo archivo, incluido un recorrido recursivo.

Ahora las siete operaciones existentes — CHAIN, SETLL, READ, READE, WRITE,
UPDATE y DELETE — pueden usarse en procedimientos con buffers DS locales.
SETLL/DELETE conservan su sintaxis sin operando DS. No se agrega una variante
de las operaciones ni un segundo algoritmo de acceso por registro: se completa
el enlace con las activaciones privadas que ya existían.

## Contrato explícito de schema y ámbito

```rust,ignore
let binding = program.bind_file_scoped(
    "Orders", Some("Edit"), "Row", &record_layout, &["DEPT", "ID"]
)?;
let file = InputFile::from_records(&binding, &synthetic_rows)?;
let mut records = program.bind_inputs(vec![file])?;
let mut globals = program.host_frame(&inputs)?;
records.execute(&mut globals)?;
```

`bind_file_scoped` elige un **prototipo léxico** de schema: procedimiento y nombre
de estructura, ambos explícitos. `None` es ámbito global; el API `bind_file`
preexistente conserva ese comportamiento. `FileBinding::procedure()` expone
el nombre canónico del prototipo. No hay búsqueda en otro procedimiento ni
fallback global cuando se eligió uno local. Un procedimiento desconocido o una
DS ausente/incompatible se rechaza antes de ejecutar código.

El prototipo describe campos/tipos, no una instancia viva ni autoridad sobre un
archivo instalado. Puede describir otros operandos globales/locales sólo si sus
campos y tipos coinciden **exactamente**. Así, Edit/Group/Scan pueden tener cada
uno su propia Row y utilizar el mismo archivo, sin compartir el buffer. No se
identifica un ámbito por un nombre global homónimo ni se infiere identidad de job.

El parser guarda el dueño léxico de cada operando DS. El preflight valida todos
los archivos y operandos de todas las ramas/procedimientos, aun no alcanzados,
usando la tabla correspondiente. Se mantiene el codec L400TXT1 y su subconjunto
de campos nombrados CHAR/PACKED; no se inventa packing ILE ni compatibilidad de
INT/IND con otro formato físico. Límites de archivos/registros/bytes/claves,
tipos exactos y validaciones de D07BE–BG permanecen vigentes.

## Ejecución interpretada y nativa

Ambas usan el mismo `dispatch_record`, `Inputs::operate`, validación de fila/clave
y mantenimiento de índices. La lectura transfiere a las celdas locales de la
activación actual; WRITE/UPDATE recogen sólo los campos de ese buffer. El backend
generado calcula control/expresiones/argumentos en código Rust compilado, sin
ejecutar el cuerpo del AST. Antes de tocar datos o posición, un operando local
exige su procedimiento activo; un scope nativo ajeno devuelve diagnóstico.

Cada llamada inicializa un buffer privado, también en recursión. La posición,
índices y estados **del archivo** permanecen en la InputSession compartida, como
antes; no se crea un cursor por cada buffer ni rewind implícito. Los locales no
se exportan como globales. Un error de operación mantiene las garantías existentes
de ausencia de cambios parciales de fila/índice; los efectos de sentencias
anteriores y el avance ya realizado no se revierten automáticamente.

La composición SQL conserva el mismo contrato, con `SqlProgram::bind_file_scoped`
y ejecución con registros explícitos. Un host `:Row.AMOUNT` puede leer/actualizar
el buffer local vivo antes de UPDATE. **SQL ROLLBACK no revierte estos registros
en memoria** y no se agrega commit/reconexión/rollback automáticos. El dispatcher
SQL de las pruebas devuelve respuestas sintéticas; no se califica motor/Db2.

El descriptor interno del módulo I/O incluye el ámbito del operando. Los módulos
generados deben reconstruirse con el frontend actual; un descriptor anterior o
ajeno falla antes de efectos. No es un formato persistido/ABI estable ni una
migración de datos instalados. La integración por archivos/globales anterior
continúa cubierta por su regresión.

## Referencias y navegador

El índice registra la ocurrencia de la DS completa con identidad
`(procedimiento,estructura)` y rol RecordInput/RecordOutput. No fabrica una
referencia por cada campo implícitamente transferido. Archivo y status conservan
su namespace separado. El navegador source_tools usa ese índice real: filtra
SCAN/ROW, incluye su declaración y salta al operando correcto del buffer actual;
renderizado, fuente y selección se verifican en proceso, sin terminal instalada.

## Evidencia y correcciones

- [local_record_buffers.rpgle](../../rpg_frontend/examples/local_record_buffers.rpgle)
  ejecuta READE de duplicados (2filas,5.00), actualización/borrado/escritura y
  recorrido recursivo (4filas,21.25); una activación nueva conserva AMOUNT0.00.
  Intérprete y módulo realmente generado/compilado coinciden en globales,
  registros codificados, posiciones/estados y diagnósticos.
- Prototipos locales/globales intercambiables sólo por schema exacto, ámbitos
  desconocidos/sin fallback y operandos incompatibles en rutinas no invocadas.
- 32 combinaciones de límites/profundidad comparan el prefijo de efectos y el
  error de ambos backends. Un dispatch nativo con scope ajeno no consume la fila.
- [local_record_sql.rpgle](../../rpg_frontend/examples/local_record_sql.rpgle):
  host local 2.50→3.50, UPDATE real del modelo y ROLLBACK SQL explícito que conserva
  ese 3.50 en memoria; error SQL previo a UPDATE conserva la fila original y el
  destino global. Comportamiento idéntico interpretado/nativo, motor sintético.
- **290 Rust PASS /12 nuevos /0 FAIL /0 ignored**:220 frontend,56 nativo,14
  navegador SQL/I/O. Clippy all-targets `-D warnings` y formato de los tres
  manifests; locks/dependencias sin cambios, compilación offline.

La regresión encontró un inicializador de test antiguo que requería el nuevo
campo de metadata global `None`. También se corrigieron dos expectativas de
tests nuevos: READ no establece %FOUND en este contrato y la etiqueta de
declaración del navegador es `DEF/Structure`. Se conservaron los fallos y las
correcciones; no se presentan como fallos de negocio ni se ocultan resultados.

La recuperación de fuentes probadas se comprueba desde Git publicado y se retira
sólo el target propio regenerable, con lock Cargo y reserva preservados. No se
crean bundles/copias completas repetidas ni backups en Space/Biblioteca.

## Límites actuales

Estos son **registros de trabajo en memoria**, no PF/LF persistentes, locks entre
jobs ni atomicidad de base de datos. No se ejecuta F09 o un equivalente y sus
cinco archivos permanecen intactos. No hay CALL, spool, PDM/SEU o autoridad
instalados aceptados. R09/R08/G07 generales, ABI/ILE/prototipos externos y debug
nativo/SQL/I/O siguen parciales; Db2, ISO/full, ARM64, multiusuario y reinicio
siguen pendientes. XML no se recalifica ni se modifica el host. SLS/TIMI
excluidos; Code for IBM i/TN5250 continúan diferidos. Sin PR edits, merge, tags,
Actions, despliegue, credenciales o cambios de seguridad/acceso.
