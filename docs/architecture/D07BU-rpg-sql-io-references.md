# D07BU — referencias SQL e I/O del AST RPG

R08/F07 exige referencias y navegación de fuentes. El índice D07BO sólo admitía
RPG puro y rechazaba SQL/I/O; scope-cut y D07BT dejaban esa brecha explícita.
Este bloque la cubre en el compilador/listado independiente, después de detener
DDS condicionado/SFLCTL por falta de contrato respaldado. No modifica F09 ni
extrae su ejecución, persistencia o recuperación por otra interfaz.

## Decisión DDS y bloqueo preciso

El plan original §2 R10 y §6 F07 exige indicadores/subfiles, pero no define el
agrupamiento de condiciones, su relación con campos/opciones, ni el protocolo
SFLCTL/SFLDSP/SFLDSPCTL con filas vacías, paging, capacidad y actualización de
indicadores. El parser actual rechaza columnas condicionadas y esas palabras;
DisplayPlan es una política explícita de layout, no su implementación IBM.
Los extractos indexados obtenidos no bastan para fijar ese contrato. Las nuevas
lecturas directas con web.open devolvieron HTTP403 en:

- [IBM SFLSIZ](https://www.ibm.com/docs/en/i/7.4.0?topic=s-sflsiz)
- [IBM SFLPAG](https://www.ibm.com/docs/en/i/7.4.0?topic=s-sflpag)
- [IBM SFLDSPCTL](https://www.ibm.com/docs/en/i/7.4.0?topic=s-sfldspctl)
- [IBM SFLDSP](https://www.ibm.com/docs/en/i/7.4.0?topic=s-sfldsp)

No se reintentaron ni se accedió a otras versiones/PDF para sustituir esas
lecturas; las URLs CF/CA denegadas anteriormente tampoco se solicitaron. DDS
condicionado/SFLCTL queda sin implementar por ese bloqueo de definición/fuente,
no por F09. Se continúa otro requisito original conforme a la autorización.

## Desarrollo y contrato del índice

SqlProgram::cross_reference e IoProgram::cross_reference reutilizan el walker
tipado de Program. Los parsers conservan las posiciones exactas de nombre host,
NULL indicator, cursor, archivo y DS operando; mantienen los spans anteriores
de diagnósticos. No se vuelve a buscar texto ni se deducen referencias desde
SQL reescrito, comentarios o literales. Los ámbitos de host e indicador se
resuelven por separado: uno puede ser local y el otro global. Se conserva la
identidad de parámetros VALUE/CONST/referencia y de los campos cualificados.

| Ocurrencia | Tipo en el listado | Alcance exacto |
| --- | --- | --- |
| Host de entrada SQL | SqlInput / SqlNullInput | Parámetro e indicador en su posición original; cada repetición cuenta. |
| INTO/FETCH | SqlOutput / SqlNullOutput | Destinos potenciales; NULL/EOF/error pueden conservar un valor. No se afirma una escritura ejecutada. |
| Parámetro de DECLARE CURSOR | CursorInput / CursorNullInput | Punto de enlace en DECLARE; la lectura se difiere a OPEN. No se fabrica otra ocurrencia en OPEN ni se simula ejecución. |
| DCL-F | RESDEF/File | Declaración y referencias CHAIN/SETLL/READ/READE/WRITE/UPDATE/DELETE; claves se recorren como expresiones RPG. |
| %FOUND/%EQUAL/%EOF | RESREF/FoundStatus/EqualStatus/EofStatus | Posición del nombre de archivo en la expresión, conservando el llamador. |
| DS de CHAIN/READ/READE | RecordOutput | Operando DS completo que puede recibir un registro. |
| DS de WRITE/UPDATE | RecordInput | Operando DS completo que aporta valores. No se inventan posiciones para sus campos implícitos. |
| DECLARE/OPEN/FETCH/CLOSE | RESDEF/Cursor y RESREF/Open/Fetch/Close | Identidad de cursor del modelo actual, global al programa, con posición y llamador de cada uso. |

Archivos y cursores tienen ResourceId/ResourceKind separados de SymbolId.
Cursor y archivo, o cursor y variable, pueden compartir nombre sin perder
ninguna definición. Se mantiene el rechazo existente a DCL-F homónimo de una
variable: no se cambia el lenguaje para acomodar un fixture inválido.
Index::references_to_resource permite consultar cada recurso exacto.

El índice incluye ramas/procedimientos no ejecutados. No propaga aliases o
llamadas transitivamente, no analiza tablas/columnas SQL ni resuelve PF/LF,
catálogo instalado, SQLSTATE implícito, generación de objeto o datos de runtime.
BEGIN/COMMIT/ROLLBACK no fabrican referencias a variables o cursores. El análisis
no recibe una sesión SQL/record session y no ejecuta despachos. Tests comparan
el contrato y módulo emitido antes/después para comprobar que no los modifica.

## CLI y compatibilidad

rpg-xref conserva pure por defecto, --fixed y filtro --symbol exacto. Añade
--profile pure|sql|io|sql-io, explícito y mutuamente excluyente con --fixed.
No infiere el perfil de la extensión ni acepta un análisis parcial cuando el
perfil es incorrecto. Cualquier error completa el diagnóstico antes de escribir
stdout; no devuelve un listado truncado como si fuera válido.

```sh
cargo run --locked --offline --manifest-path rpg_frontend/Cargo.toml \
  --bin rpg-xref -- --source rpg_frontend/examples/sql_records.rpgle --profile sql-io
cargo run --locked --offline --manifest-path rpg_frontend/Cargo.toml \
  --bin rpg-xref -- --source rpg_frontend/examples/sql_local_hosts.rpgle \
  --profile sql --symbol 'PROCESS/N'
```

El TSV RPG-XREF1 mantiene ocho columnas y las filas DEF/REF previas. El perfil
puro mantiene su listado; los perfiles nuevos añaden RESDEF/RESREF con destinos
File/NAME o Cursor/NAME. Un filtro de símbolo excluye recursos y otros símbolos;
no confunde --symbol *GLOBAL/C con el cursor C. API para recursos disponible,
sin añadir otra CLI para cada operación. Source_tools/SEU sigue eligiendo sólo
los perfiles anteriores; no se presenta esta entrega como integración de GUI.

Los spans nuevos forman parte del descriptor Debug interno de SQL/I/O nativo:
se deben regenerar esos módulos con el compilador actual. La comprobación de
contrato existente rechaza metadatos antiguos incompatibles. No cambia el ABI
externo C, el protocolo SQL, las reglas de registros o sus efectos. Sin cambios
de manifiestos/locks/dependencias; toolchain Rust estable ya verificado en Cloud.

## Pruebas y estado

PASS: 255 pruebas Rust (205 frontend y 50 nativas default), 15 nuevas. Clippy
all-targets -D warnings y formato en ambos workspaces PASS. Cargo metadata
locked/offline sólo incluye dependencias path, sin l400/libl400/F09. La regresión
nativa compila nuevamente módulos RPG SQL/I/O y sus puentes C; SQL es protocolo
sintético, los registros son en memoria. No es una ejecución de motor real.

Se prueban coordenadas exactas, parámetros repetidos, NULL/ámbitos diferentes,
cursores/deferred binding, colisiones de nombres permitidas y rechazadas,
expresiones/CONST en claves, DS de entrada/salida, ramas inalcanzables,
comentarios/literales/casts SQL, transacciones, filtros y perfiles CLI completos.
Los primeros fallos fueron expectativas de columnas contadas incorrectamente y
un fixture DCL-F con nombre que el parser ya rechazaba. Se corrigieron las
expectativas/fixture, manteniendo la validación y gramática existentes.

El ejemplo sql_records usa el AST y produce ORDERS en3:7, cursor C en24:18,
FETCH de NEXTROW en58:28 y NULLFLAG en58:66. No mock de posiciones/listado ni
lectura de un endpoint o archivo de datos. SDK/DSPF/COBOL/TUI sin cambios no se
recontaron. Sin aceptación instalada, SQL/Db2 real, rootfs, ARM64, ISO/full o
recorrido PDM/SEU completo. Advertencia libxml previa no revalidada; sin cambios
al host. F09/cinco archivos intactos; SLS/TIMI excluidos, Db2 objetivo pendiente.

Siguiente capacidad original independiente: conectar estos perfiles y sus
recursos al navegador de buffer source_tools, con selección explícita y salto
validado, sin abrir la ejecución instalada. Referencias multilenguaje/externas,
ILE/ABI y los demás requisitos siguen parciales; no todos dependen de F09. DDS
requiere resolver el bloqueo de definición/fuentes, no añadir semántica supuesta.
