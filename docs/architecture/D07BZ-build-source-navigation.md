# D07BZ — navegación multifuente y asociación de build verificable

## Cierre de los dos pendientes independientes

R08/F07 pide fuentes/referencias, compilación/binding y depuración; G07 agrega
el circuito instalado completo. D07BY dejaba dos componentes independientes:
navegar entre snapshots con revisión y asociar inputs/outputs de build.
Esta entrega implementa ambos como componentes utilizables, con API, widget,
CLI y una integración real de compiladores. No se amplía el lenguaje ni la ABI.
Reutiliza RecordBuild, Catalog/CompiledFile, el lector GCC D07BY y la infraestructura
Ratatui/Crossterm de source_tools. No depende del servicio ni ejecuta F09.

## Asociación L400BUILD1

build::Receipt captura un conjunto explícito de archivos por id lógico, rol,
longitud y SHA-256. SOURCE y DEPENDENCY son entradas; GENERATED, ARTIFACT y
OBSERVATION son salidas. Requiere al menos SOURCE y ARTIFACT. Incluye nombre local,
etiqueta de toolchain, aliases expresos de posiciones del compilador a ids de
fuente y grupos UNIT/AUX/CI. Son etiquetas/contratos locales, no objetos instalados.

El manifiesto canónico ordena registros/aliases/grupos, delimita por longitud los
textos con espacios y rechaza datos incompletos, duplicados, desconocidos o no
canónicos. El SHA-256 del manifiesto identifica la revisión de esa asociación.
No contiene copias de fuentes/binarios ni instrucciones ejecutables o de restauración.
Role/digest/longitud de cada archivo deben coincidir, con el conjunto completo y
sin extras, antes de entregar un Verified. El verificador nunca busca archivos
por los paths de un manifiesto u observación: recibe sus bytes del caller.

Se usa sha2=0.11.1 sin features por defecto, estable vigente verificado en la
[documentación del paquete](https://docs.rs/crate/sha2/0.11.1). Los siete paquetes
nuevos del lock se resolvieron offline desde caché existente; archives importados
se comprobaron con los checksums del Cargo.lock raíz. Sin descargas ni cambios
de toolchain/host, y sin actualizar otros paquetes del lock. format-file como
dev-dependency reutiliza el mismo paquete path que ya estaba en el grafo.

Es una asociación de los bytes declarados y permite detectar una revisión obsoleta.
No prueba que el compilador los haya usado, procedencia/autoridad, integridad de
un toolchain no declarado, firma, causalidad de build ni cierre de dependencias
del sistema. Editar un recibo produce otra revisión; no existe autenticación de
ese nuevo recibo. No es una certificación general de ABI o reproducibilidad.

## Navegación y snapshots

multifile::References recibe exclusivamente un Verified, reusa las observaciones
GCC y sella snapshots de los ids asociados mediante aliases explícitos. Declaraciones,
llamadas y destinos conservan unidad, nombre, archivo y posición observados.
Las declaraciones aux carecen de columna: se indican como line-only y saltan al
inicio de esa línea; no fabrican una coordenada de token.

El host obtiene un Target con id lógico, revisión de build, revisión de fuente,
fila/columna cero-based y offset de byte. open devuelve el snapshot sellado de
ese id, nunca abre un archivo del sistema. Cada locate/back requiere un conjunto
actual completo y vuelve a comprobar todos los hashes, incluyendo artefactos y
dependencias. Cambios de igual longitud también se rechazan. Inspeccionar una
instantánea antigua es posible; no se permite saltar usando posiciones de esa
revisión sobre bytes actuales distintos.

Los bytes actuales los proporciona el host. No hay observación continua del disco,
lectura atómica de varios inodos, guardado o compilación automática. La integración
con buffers/selección de build del editor instalado sigue siendo responsabilidad
de su driver; este componente no agrega una ruta alternativa de ejecución.

| Control/estado | Resultado |
| --- | --- |
| Flechas, Home/End/Pg | Selección y páginas limitadas al viewport real. |
| Tab | Filtra identidad exacta y conserva selección. Externos por nombre exacto; locales separados por unidad. Sin linkage inequívoco o nombre, identidad opaca de la posición. |
| Enter | Verifica el conjunto actual y devuelve Target; no carga paths inferidos ni cambia fuente. |
| Backspace | Vuelve a una ubicación previa en la pila de navegación de memoria, tras verificar de nuevo los bytes actuales. |
| F3/F12/Esc | Sale aun si el build actual cambió; no ejecuta ni guarda nada. |
| Unmapped/InvalidPosition | Referencia visible; salto rechazado. No busca otra copia o permiso para abrirla. |

La vista real muestra revisión, ubicación, disponibilidad y fragmento del snapshot.
Bajo50×10 informa el tamaño y admite salida; render respeta clipping. Snapshots
ASCII con LF/CRLF y tabs; columnas por bytes. Un probe real GCC14.2 verifica una
llamada con tabulador en columna9, y tests comprueban offset LF/CRLF. No se atribuye
esta política a otros formatos/compiladores ni a columnas Unicode.

Límites:128 archivos, SOURCE/DEPENDENCY/GENERATED/OBSERVATION hasta2MiB cada uno,
ARTIFACT hasta32MiB y128MiB de contenido agregado; recibo hasta64KiB,256aliases,
32grupos. Análisis de observaciones comparte8MiB/65536registros. Snapshots hasta
8MiB/262144líneas agregadas y65536líneas por archivo; vista hasta65536filas y
128ubicaciones de vuelta. Informe CLI hasta8MiB. No se retienen blobs binarios
en el recibo ni se crean bundles/copias completas de proyecto.

## CLI y reproducción

```sh
# La salida es un recibo fino; incluir todas las dependencias declaradas.
cargo run --locked --offline --manifest-path source_tools/Cargo.toml --bin build-references -- \
  capture --name ORDLINE --tool 'GCC14.2 O0, contrato local' \
  --input source SRC unit.c --input dependency HDR api.h \
  --output artifact OBJ unit.o --output observation AUX unit.aux \
  --output observation CI unit.ci --alias SRC unit.c --alias HDR api.h \
  --source C AUX CI > ordline.build
# Repetir --file para cada id del recibo, con paths explícitos del host.
build-references verify --receipt ordline.build --file SRC unit.c --file HDR api.h \
  --file OBJ unit.o --file AUX unit.aux --file CI unit.ci
# list usa el mismo conjunto. locate añade --row INDICE_CERO_BASED.
```

capture/verify/list/locate no ejecutan artefactos, compiladores o fuentes. Los errores
de entrada/verificación ocurren antes de stdout; una falla de escritura de stdout
puede haber entregado bytes. Los paths de --file son explícitos; los aliases son
datos del recibo que sólo eligen entre esos snapshots ya suministrados.

```sh
cargo test --locked --offline --manifest-path source_tools/Cargo.toml
cargo clippy --locked --offline --manifest-path source_tools/Cargo.toml --all-targets -- -D warnings
cargo fmt --manifest-path source_tools/Cargo.toml -- --check
bash source_tools/tests/build_objects/check.sh
```

El último comando usa un target propio fresco y los compiladores existentes;
reutiliza source_objects/check.sh como productor, no sus suites históricas.
El ejemplo build_navigation_preview recibe fixture y módulo RPG emitido explícitos.
Reabre RecordBuild con sus DDS actuales, comprueba igualdad del source RPG/header/
módulo, captura22inputs/outputs reales, serializa/lee el recibo y compone un Frame.
Reutiliza recibo/recipe existentes sólo si sus bytes son idénticos; nunca los
sobrescribe. La CLI no carga el archivo de recipe implícitamente.

## Evidencia y correcciones

PASS:89 pruebas Rust de source_tools,17 nuevas; Clippy all-targets -D warnings,
formato y sintaxis shell/Python. Cubre canonicidad, identidad/revisión, roles,
conjunto completo, cambios de mismo tamaño, aliases, recursos, RecordBuild real,
snapshots LF/CRLF/tabs, ida/vuelta, stale source/dependencia/observación/artefacto,
fuentes no mapeadas/posiciones inválidas, filtros, páginas y clipping, CLI sin
stdout parcial y límite agregado incluso al reutilizar observaciones por grupo.

Se reprodujo y corrigió una clasificación errónea: un nodo definido en la unidad
no es necesariamente static. Antes, el filtro separaba una función global de su
declaración externa; ahora usa el linkage aux y ambas comparten identidad externa.
La regresión conserva selección y pasa antes/después. También se corrigió una
mutación de fixture de test que usaba una longitud literal equivocada y el orden
de comentarios de módulo/API de Path en el ejemplo; no se cambiaron contratos
para aceptar datos inválidos. Revisión de build se calcula una vez por vista,
sin rehashear todo el manifiesto por cada fila.

Integración con GCC14.2/GnuCOBOL3.2/Rust1.99.1 reales:22archivos, recibo4165bytes,
850filas (217mapeadas,633no disponibles,0posiciones inválidas). Las fuentes de esas
633filas no se suministraron, principalmente headers externos; no son saltos
aprobados ni una búsqueda implícita. HEADER378:14 → CGEN141:11 → vuelta, con tokens
reales, Frame y snapshots intactos. Cabecera y artefacto cambiados, dependencia
modificada, input faltante y path no mapeado se rechazan. Python/hashlib verifica
independientemente los22digests/longitudes y la revisión del recibo.

Es compilación/análisis/navegación; no se ejecuta el caller o RPG nativo. No se
repiten ni suman frontend205/native50 o suites runtime sin impacto. F09/cinco
archivos intactos, sin equivalente; warning histórico libxml212/209 y XML sin
calificar, bibliotecas host intactas. Sin fuentes denegadas reintentadas.

## Estado consolidado R08/G07

| Capacidad | Estado al cierre |
| --- | --- |
| Referencias locales | Componentes terminados para perfiles RPG declarados y observaciones GCC/nativas explícitas: D07BU/BV/BX/BY más navegación multifuente D07BZ. No análisis general de todos los lenguajes o llamadas dinámicas. |
| Revisión y asociación de build | D07BZ terminado en proceso para el conjunto declarado: recibo canónico, inputs/outputs por digest, RecordBuild revalidado, snapshots/aliases y salto con rechazo de stale bytes. No autoridad/procedencia ni cierre de dependencias del sistema. |
| Depuración | Motor/vista puros D07BN/BW terminados en su subconjunto; instrumentación nativa/SQL/I/O y driver instalado pendientes. |
| Compilación/binding y lenguajes | Contratos locales C/COBOL/RPG, modelos y compiladores acotados publicados; ABI/prototipos/ILE generales y CALL COBOL original/dinámico necesitan contratos, no se infieren por nombre o hash. |
| Editor/catálogo/programa instalado | Selección de revisión/objeto/versiones/autoridad y driver PDM/SEU pendientes de integración y aceptación. Sus operaciones que usen F09 siguen excluidas, sin ruta equivalente. |
| G07 | Abierto: crear/compilar/depurar/ejecutar desde fuentes catalogadas sin shell, mismo PF/SQL, errores CL, listados/spool y autoridad de punta a punta no calificados. Los componentes locales completos no cierran ese gate. |

Los dos pendientes locales elegidos quedan cubiertos. Lo siguiente de R08 es
integración/contratos y aceptación, no otra variante del recibo o del listado.
DDS condicionado/RPG tradicional conserva sus fuentes antes denegadas; Db2 sigue
objetivo pendiente y requiere entorno autorizado. ISO/full/ARM64/multiusuario/
reinicio no ejecutados. SLS/TIMI excluidos. Misma WIP/PR17 draft/develop; sin editar
PR, merge/tags/Actions, nuevos accesos/credenciales/permisos/seguridad, Andrex o backups.
