# D07BO — referencias cruzadas simbólicas de RPG

23/10/2026, mismo linux400 Codex Cloud. Base
`9774a60d2ee40a87e4aa67af837e16c62580bf4b` (D07BN). R08/F07 exige referencias
cruzadas. D07AC dejaba símbolos/referencias transitivas pendientes: su visor
muestra inputs capturados, D07U módulos y D07BM formatos. Ninguno daba la relación
entre declaración, lectura/escritura y llamada de un símbolo RPG. Este bloque
implementa la relación directa sobre el AST tipado, sin ampliar comandos del
debugger ni ejecutar runtime/servicio/F09.

## Modelo funcional

`Program::cross_reference()` devuelve `xref::Index` con definitions y references.
Cada SymbolId lleva nombre normalizado y ámbito léxico (None global o nombre
exacto de procedimiento). Un parámetro N de OUTER, otro de TRIANGULAR y el N
global son símbolos distintos. Resolución usa las declaraciones del compilador;
una referencia dentro de un procedimiento busca primero sus locales y después
el ámbito global, igual que la ejecución del lenguaje.

Definitions incluyen globales, subcampos, estructuras, procedimientos, parámetros
y locales, con ubicación física, tipo y VALUE/referencia/CONST cuando corresponde.
El tipo de un procedimiento es su resultado o VOID. Los campos son símbolos
calificados, p.ej. ITEM.PRICE; el grupo ITEM tiene su declaración separada. Un uso
del campo no inventa otro uso del grupo ni permite concluir que ITEM está sin uso.

| Usage | Significado estático |
| --- | --- |
| Read | Ocurrencia de variable en expresión/condición/RETURN o argumento por valor/temporal. |
| Write | Destino de asignación simple. |
| ReadWrite | Destino de +=, -= o *=. |
| Call | Nombre del procedimiento llamado, también en expresiones/argumentos anidados. |
| ReferenceArgument | Variable con tipo exacto pasada como alias mutable al parámetro indicado. |
| ConstArgument | Variable con tipo exacto pasada como alias CONST al parámetro indicado. |

Reference.parameter identifica el parámetro directo al que contribuye una
ocurrencia variable. Un argumento compuesto conserva sus lecturas; llamadas
anidadas tienen sus propios parámetros. Un CONST convertido o expresión produce
lecturas, no un alias inexistente. Literales y comentarios no son símbolos.
Los inicializadores actuales son literales y sólo pertenecen a la declaración.

Las ramas no alcanzadas, cortocircuitos y procedimientos no invocados también
figuran: esto es análisis de fuente, no una traza ni una afirmación de efectos.
Se recorren los cuerpos una sola vez; una llamada recursiva no expande el cuerpo.
No se propagan aliases, escrituras transitivas o resultados a través de llamadas,
ni se diagnostican símbolos sin uso. N pasado a ARG no se presenta como una
escritura global N dentro del cuerpo de COMPUTE; allí el símbolo escrito es ARG.

Las posiciones son el inicio léxico de la ocurrencia/declaración. En una referencia
ITEM.PRICE, se señala el inicio ITEM; su definición apunta al nombre PRICE dentro
de DCL-DS. RPG-COLUMN1 conserva las coordenadas físicas del frontend fijo.
Los límites de fuente64KiB,2048 sentencias, expresiones y declaraciones del
parser siguen vigentes. No hay un segundo parser, búsqueda por texto o límite
que trunque silenciosamente el resultado. SQL/file-I/O no se infiere: el perfil
actual se limita al Program puro, y rechaza esos modelos antes de producir Index.

## CLI utilizable

```sh
cargo run --manifest-path rpg_frontend/Cargo.toml --offline --bin rpg-xref -- \
  --source rpg_frontend/examples/debug_values.rpgle
cargo run --manifest-path rpg_frontend/Cargo.toml --offline --bin rpg-xref -- \
  --source rpg_frontend/examples/debug_values.rpgle --symbol '*GLOBAL/N'
```

`--fixed` selecciona explícitamente RPG-COLUMN1; `--symbol PROCEDURE/NAME` filtra
un símbolo local exacto. Los nombres se normalizan a mayúsculas; no hay wildcard,
resolución *LIBL, acceso al catálogo o filtros implícitos por ámbito. Un símbolo
inexistente y argumentos repetidos/desconocidos fallan sin stdout parcial.

La salida TSV determinista comienza con
`RPG-XREF1 STATIC_DIRECT_NOT_RUNTIME_EFFECTS`. DEF muestra ámbito/nombre,
línea/columna, clase, tipo y modo; REF muestra ámbito llamador/nombre,
línea/columna, uso, símbolo destino calificado y parámetro directo opcional.
Definitions se ordenan por identidad léxica, referencias por posición. La
biblioteca ofrece `references_to(SymbolId)` y `listing(filter)` para el mismo uso.
No se imprimen inicializadores, valores de ejecución, rutas o código fuente.
No es metadata de un *PGM instalado, autoridad, procedencia o identidad de objeto.

Ejemplo: COMPUTE se llama en5:7; N en5:15 es ReferenceArgument hacia COMPUTE/ARG;
N en6:1 y ARG en12:5 son ReadWrite; PRICE en13:12 es Read. La lectura se resuelve
a COMPUTE/PRICE, sin confundirla con un global homónimo. Repetir el análisis no
altera la fuente compilada, módulo emitido o resultado de ejecución.

## Verificación y límites

PASS177Rust del frontend:13nuevos de análisis/CLI, Clippy all-targets -D warnings,
formato y ejemplo CLI PASS. Las suites sesión/native/format_file sin cambios no
se repitieron; sus resultados previos conservan su alcance y no se suman aquí.
No nueva prueba de motor SQL, ejecución nativa o instalación en esta tanda.

Los tests cubren definiciones/posiciones exactas, campos, shadowing, parámetros
y CONST temporal, expresiones/calls anidados, recursión sin expansión, ramas
inalcanzables, comentarios/literales, salida estable, columnas físicas, filtros
y rechazo sin salida parcial. La regresión detectó una carrera previa del fixture
COBOL SQL: stdin.write_all podía recibir BrokenPipe si el CLI rechazaba primero
argumentos inválidos. El helper ahora sólo acepta ese error junto con estado de
salida fallido; otros errores y un CLI exitoso que no consuma input siguen
fallando. No se cambia el CLI COBOL ni su semántica; el fallo inicial se conserva.

Permanecen pendientes referencias SQL/I/O y entre lenguajes, módulos/símbolos
externos, análisis transitivo, integración PDM/SEU y programa instalado; R08/F07
general no queda aceptado. F09/cinco archivos y operación detenida intactos,
sin persistencia/recuperación equivalente. SLS/TIMI y exclusiones sin cambios.
Db2 conserva el objetivo pendiente de la revisión D07BN; PostgreSQL soporte
actual, sin nueva suposición de opcionalidad ni instalación/migración. Todo en
Cloud; sin dependencias nuevas, permisos/credenciales/host, backups, merge, tags
o Actions.
