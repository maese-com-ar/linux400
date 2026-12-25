# D07BY — declaraciones, prototipos y llamadas de fuente nativa

## Elección contra el alcance original

R08/F07 pide referencias cruzadas y compilación/binding navegables; G07 exige el
recorrido instalado completo. D07BU/BV ya cubren referencias de buffers RPG,
D07BW el debugger puro y D07BX candidatos entre símbolos ELF. Faltaba relacionar
esos símbolos con prototipos y sitios físicos de llamada de los compiladores.
No se agregan variantes de lenguaje o otra demostración de símbolos.

Se cierra ese enlace independiente mediante source_tools::source_refs y una
opción de la misma CLI native-xref. GCC14.2, ya disponible, analiza C y los headers;
GnuCOBOL3.2 produce C y el backend existente produce el proveedor RPG nativo.
No se crea un parser C, una ABI nueva o un circuito alternativo de ejecución.
No hay dependencia de libl400 ni de F09.

## Contrato y uso

```sh
gcc -std=c11 -O0 -c -fcallgraph-info -aux-info unit.aux unit.c -o unit.o
LC_ALL=C readelf -h -s -W --sym-base=16 --no-demangle unit.o > unit.readelf
cargo run --locked --offline --manifest-path source_tools/Cargo.toml --bin native-xref -- \
  --unit C c unit.readelf --source C unit.aux unit.ci
```

Se proporcionan explícitamente los tres textos de observación. --source puede
preceder a --unit, pero cada etiqueta de fuente debe corresponder exactamente a
una unidad nativa existente, sin duplicados. La CLI no ejecuta compiladores,
artefactos o herramientas ni abre los paths contenidos en esos textos.
Sin --source conserva el informe nativo D07BX. --symbol conserva el filtro exacto
de símbolos externos y filtra las nuevas declaraciones/llamadas por destino;
los nodos locales no se convierten en símbolos externos filtrables.

GCC documenta que -aux-info entrega declaraciones y su archivo/línea, separando
prototipadas (N), antiguas sin prototipo (O), implícitas (I), declaraciones (C) y
definiciones (F): [manual GCC14.2](https://gcc.gnu.org/onlinedocs/gcc-14.2.0/gcc/C-Dialect-Options.html).
El lector de .ci se califica contra la salida real de -fcallgraph-info de GCC14.2;
no se promete estabilidad de ese formato para otras versiones o flags. No se
necesitan dependencias nuevas, modificaciones del host o Clang/ctags instalados.

L400-SOURCE-XREF1 añade SOURCEUNIT, PROTOTYPE, CALLSITE y TARGET. PROTOTYPE conserva
texto del compilador, tipo N/O/I, declaración/definición, linkage local/externo
y archivo/línea; no normaliza ni compara tipos. Retornos pointer y parámetros
callback conservan su texto. Declaradores complejos de retorno que el lector no
mapea quedan visibles como *OPAQUE, sin omitirlos ni inventar su nombre.

CALLSITE conserva función llamadora, archivo/línea/columna, destino y estado del
índice nativo D07BX. TARGET conserva la posición del nodo destino del compilador.
Los ids completos de nodos distinguen funciones locales de las externas:
LOCAL_COMPILER_NODE no se resuelve contra un símbolo externo homónimo.
Un nodo indirecto conserva INDIRECT_UNRESOLVED. Si GCC observó una llamada externa
pero no está en los imports ELF proporcionados, queda NOT_OBSERVED_AS_NATIVE_IMPORT;
no se inventa una dependencia ni un proveedor. Los imports ELF sin llamada de
compilador siguen en el informe original, por ejemplo referencias a datos.

En GCC 16.2.0 la protección de pila puede añadir una llamada sin
posición a `__stack_chk_fail`. El listado emite `BUILTIN_CALL` con la
unidad, la función llamadora, el destino y `NO_SOURCE_POSITION`.
El nodo de destino debe ser externo, con nombre idéntico al ID y
posición literal `<built-in>`. Se valida también la existencia de
la función llamadora y de su cuerpo. Una llamada indirecta o a una
función ordinaria sigue necesitando posición. Estas operaciones cuentan
para el límite total de referencias y carecen de enlace de navegación.
Se mantiene habilitada la protección del compilador.

Las pruebas del objeto RPG seleccionan el módulo generado por el
`build-script-executed` del ejemplo y el `rlib` del frontend emitidos
en los mensajes JSON de Cargo. Los archivos deben existir en el destino
privado. El recorrido de D07BZ vuelve a verificar las huellas del
módulo y de los tres objetos antes de usar la evidencia de origen.
Una salida de otra versión, otra combinación de opciones o un módulo
adicional en el directorio de compilación no determina la elección.

Las observaciones son editables; ninguna etiqueta, posición, nombre o tipo prueba
procedencia, revisión, igualdad de builds, autoridad, ABI o éxito de enlace.
Los prototipos se muestran íntegros, incluso si son distintos o no prototipados:
no se afirma compatibilidad por tener un candidato con el mismo nombre.
La herramienta no comprueba relocalizaciones, calls dinámicos, optimización,
macros o todas las llamadas que podrían ejecutarse. Se califica -O0, sin LTO;
archivo/posición observados se conservan aunque estén en fuente generada o headers.
No se interpreta un #line como identidad confiable de un archivo del sistema.

Perfil estricto: ASCII, 2MiB por observación y 8MiB agregados entre todos los
archivos de la CLI, hasta32 unidades fuente; 65536 registros fuente agregados,
rutas4096 bytes y declaraciones16384 bytes. El informe combinado, con frontera
nativa y referencias fuente, comparte el límite8MiB. Se rechazan tablas/grafos
truncados o desconocidos, ids duplicados, edges colgantes, caller externo,
coordenadas inválidas, escapes no soportados y etiquetas inexistentes/duplicadas.
Todos los datos se validan antes de stdout; errores de escritura de stdout pueden
entregar bytes ya escritos. La API append_listing escribe sobre un buffer del
caller: ante error éste debe descartarlo, como hace la CLI.

## Verificación y hallazgos

```sh
cargo test --locked --offline --manifest-path source_tools/Cargo.toml
cargo clippy --locked --offline --manifest-path source_tools/Cargo.toml --all-targets -- -D warnings
cargo fmt --manifest-path source_tools/Cargo.toml -- --check
bash source_tools/tests/source_objects/check.sh
```

La fixture requiere target propio absoluto/fresco, GCC/readelf, Rust1.99.1,
GnuCOBOL privado existente y dependencias bloqueadas/en caché. Usa los modelos,
RecordBuild y adaptadores C/COBOL/RPG reales de D07BI, sin duplicar layouts.
Prepare genera los contratos, GnuCOBOL -C -g genera C, GCC compila/produce referencias
y el módulo RPG emitido se compila a objeto. No se ejecutan el caller ni RPG,
jobs, servicio, SQL, recuperación o historial. No se repite aceptación nativa
histórica ni se la suma como aceptación nueva.

PASS: 72 pruebas Rust de source_tools, 12 nuevas; Clippy all-targets -D warnings,
formato y sintaxis shell/Python. Se cubren posiciones/prototipos, N/O/I, tipos
opacos distintos sin afirmar ABI, retornos pointer/callbacks, locales homónimos,
indirectos, edges sólo de compilador, paths citados como datos, entradas inválidas,
grafos truncados/colgantes, scope, límites y CLI sin stdout parcial por entrada mala.

La integración produjo 134 sitios de llamada y665 declaraciones reales. Confirma:

- rpg_record_transform desde el C de GnuCOBOL tiene candidato BRIDGE, pero su
  declaración es OC: extern int rpg_record_transform (/* ??? */). No certifica
  firma C ni compatibilidad general del CALL COBOL.
- ordline_invoke en el header de registros generado tiene prototipo NC con
  const l400_rpg_call_v1 * y candidato RPG. La llamada aparece dentro de la
  función inline ordline_records del header, no se inventa una línea RPG.
- El puente C llama esa función local, sin confundirla con un import ELF.
- GCC rechaza un caller incompatible (ordline_invoke(123)) contra el header real,
  con -Werror=int-conversion. Es comprobación del compilador, no comparación textual.

GCC sitúa el CALL externo de esta fixture en caller.c generado; algunas operaciones
auxiliares sí conservan #line del COBOL/COPY. Se muestran exactamente esas posiciones,
sin sustituirlas por una línea original supuesta. La prueba comprueba límites de
línea/columna con un conjunto explícito de snapshots conocidos, nunca abre un
archivo deducido del texto. Las etiquetas COPY relativas tienen aliases explícitos
sólo para los dos archivos generados conocidos.

La revisión corrigió la clasificación de funciones con retorno pointer y contuvo
caller.i regenerable que GnuCOBOL -g deja en cwd: el compilador ahora trabaja dentro
de la fixture, no del checkout. El temporal propio anterior se verificó y trasladó
intacto al target. Tras ese cambio se corrigió una expectativa de paths COPY
absolutos: el compilador puede emitir sólo el nombre relativo. La validación
mantuvo el allowlist de archivos exactos, sin abrir rutas desconocidas.
Pruebas finales PASS, sin fallos pendientes. El warning histórico libxml212/209
sigue sin corregir ni calificar XML; no se cambiaron bibliotecas host.

## Inventario breve después de este cierre

| Pendiente original | Independencia y límite |
| --- | --- |
| Navegación fuente de varios archivos y revisión compilada | Desarrollable como componente sobre snapshots/contratos explícitos y estas referencias; no debe abrir paths de observaciones ni fingir asociación con un objeto instalado. Integración real SEU sigue aparte. |
| Dependencias de programa/módulo y revisión de build | Puede desarrollarse metadata verificable sobre inputs/outputs explícitos junto a RecordBuild y contratos existentes, sin autoridad ni ejecución instalada. Falta asociar artefacto y revisión, no otro listado de símbolos. |
| Prototipos y llamadas COBOL/C/ILE generales | Requiere definir la equivalencia y binding compartidos más allá de los contratos C actuales; OC y tipo textual no bastan. Mapeo del CALL original y llamadas dinámicas no implementados. No se inventa esa ABI. |
| Resolver programa/servicio/versiones/autoridad e integración PDM/SEU/G07 | Contrato e integración instalados pendientes. La ejecución que use el circuito F09 excluido continúa bloqueada, sin extraer una vía equivalente. No toda navegación de fuente depende de F09. |
| Otros bloqueos | DDS condicionado/RPG tradicional: fuentes antes denegadas sin reintento o semántica supuesta. Db2 necesita motor/entorno autorizado y aceptación real. ISO/full, ARM64, multiusuario y reinicio no calificados aquí. |

R08/G07 siguen parciales. F09/cinco archivos intactos y excluidos; SLS/TIMI no
implementados. Db2 es objetivo pendiente. Misma WIP/PR17 draft/develop, sin editar
PR, merge/tags/Actions, nuevos accesos/credenciales/seguridad, Andrex o backups.
