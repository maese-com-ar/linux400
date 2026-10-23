# D07BV — navegador de buffer RPG con SQL y record I/O

R08/F07 pide fuentes, referencias y navegación en el entorno de desarrollo.
D07BU incorporó el índice tipado SQL/I/O y dejó su consumo por source_tools
como próximo faltante. Este bloque conecta ese índice al navegador de buffer
existente: no ejecuta fuente, SQL, registros ni un programa instalado. El índice,
las teclas, el modelo y Widget/Frame son reales; los buffers/backend de prueba
son sintéticos. No se ejecuta ni modifica F09 o una operación equivalente.

## Selección y uso

RpgReferences::new acepta RPGLE y SQLRPGLE, conservando el límite total de 65536
bytes antes de copiar. El tipo de miembro no elige un perfil ni inicia análisis.
RPG tradicional, CBL, CLP y otros tipos siguen rechazados. El usuario elige:

| Tecla | Perfil | Modelo real utilizado |
| --- | --- | --- |
| 1 | RPG free | Program::compile y cross_reference. |
| 2 | RPG columns | Program::compile_fixed y cross_reference. |
| 3 | RPG SQL | SqlProgram::precompile y cross_reference. |
| 4 | RPG record I/O | IoProgram::compile y cross_reference. |
| 5 | RPG SQL + I/O | SqlProgram::precompile_with_records y cross_reference. |

Sin autodetección, conversión de fuente o análisis parcial. Un perfil incorrecto
o diagnóstico produce cero filas; F4 vacía índice/filtro/selección y vuelve a
la elección. F3/F12/Esc cancela en elección, error o listado. Releases y teclas
de elección con Control/Alt no despachan análisis. Las cinco opciones y F12
caben en el mínimo 40×10; tamaños menores conservan la salida con F12.

La vista mezcla definiciones y ocurrencias de símbolos/recursos en orden de
posición física. Muestra SqlInput/Output/NULL, parámetros diferidos de cursores,
DS completas y operaciones/status de archivos con su metadata real D07BU.
Los detalles diferencian enlace en DECLARE de lectura en OPEN, salidas SQL
condicionales y DS origen/destino; no son trazas ni efectos ejecutados.

Entry.identity es EntryIdentity::Symbol(SymbolId) o Resource(ResourceId), con
accesores symbol()/resource(). Sustituye el campo symbol anterior; los callers
de Entry deben usar la identidad tipada. El hook SEU existente no usa ese campo:
constructor, Action, handle, help y Widget permanecen con la misma interfaz.
No cambia ABI externo, manifiestos, Cargo.lock o dependencias. FILE/NAME,
CURSOR/NAME y *GLOBAL/NAME no son alias entre sí. Un filtro Tab conserva la
ocurrencia elegida y restringe por identidad completa, incluso ante homónimos
cursor/archivo, cursor/variable o locales/globales de SQL.

Flechas/Home/End/PgUp/PgDn usan el viewport real y limitan la selección; Tab
vuelve a todas las referencias sin perder la ocurrencia. Enter devuelve una
posición cero-basada sólo tras comparar todo el buffer con la instantánea y
comprobar la frontera de carácter. Una edición, fila ausente o cambio UTF-8
invalida el listado, aunque la coordenada vieja todavía quepa. No guarda,
modifica fuente, llama al runtime o navega sobre posiciones obsoletas. Una
identidad cualificada como ROW.AMOUNT se declara sobre el token AMOUNT; no se
fabrica un prefijo ROW en la posición de declaración.

## Integración y ejemplo reproducible

El hook F21 de str_seu ya pasa lines/member_type al constructor y usa las acciones
Locate/Cancel/Continue y el widget. Se revisó su interfaz desde el blob publicado,
sin modificarlo, compilarlo o ejecutarlo. La conexión nueva pertenece a
source_tools, cuya clausura no incluye l400/libl400. El binario TUI completo y
PDM/SEU instalado siguen sin calificar por su grafo excluido; no se extrae ni se
reformula la operación detenida para ejecutar esa aceptación.

```sh
cargo test --locked --offline --manifest-path source_tools/Cargo.toml
cargo clippy --locked --offline --manifest-path source_tools/Cargo.toml --all-targets -- -D warnings
cargo fmt --manifest-path source_tools/Cargo.toml --check
cargo run --locked --offline --manifest-path source_tools/Cargo.toml \
  --example sql_references_preview
```

Requiere las dependencias de registro ya bloqueadas/en caché y toolchain estable
existente; usar un CARGO_TARGET_DIR propio con presupuesto. No descarga ni instala
herramientas. El ejemplo compone buffer modificado, índice real y un Frame de
Ratatui/TestBackend 80×14, sin abrir terminal. Una línea nueva sin guardar después
de **free desplaza FETCH de NEXTROW a59:28; Tab deja cuatro filas de CURSOR/C,
y Enter devuelve row58/column27. Verifica la fuente sin cambios y muestra:

```text
RPG SQL + I/O | CURSOR/C | 4/4
CURSOR/C caller=NEXTROW | source resource occurrence
  25:18  DEF/Cursor       CURSOR/C
  26:15  RES/Open         CURSOR/C
  36:16  RES/Close        CURSOR/C
  59:28  RES/Fetch        CURSOR/C
```

## Evidencia y pendientes

PASS: 33 pruebas Rust, 13 nuevas (20 previas incluyen dos del teclado compartido).
Clippy all-targets -D warnings, formato y ejecución del ejemplo PASS. Metadatos
Cargo locked/offline: 69 paquetes, seis path, sin l400/libl400. Se conservaron
pins/checksums/cache y los perfiles puros/columnas; no actualización de host.

Las pruebas recorren el índice real completo de SQL/I/O/combinado, cada una de
las 58 coordenadas del fixture combinado, filtro por identidad/homónimos/ámbito,
páginas/viewport/reset, perfil equivocado/diagnósticos sin filas, snapshots
cambiados, lectura sin mutación, cancelación/modificadores y el menú mínimo.
La primera expectativa nueva confundía identidad de campo cualificada con su
token de declaración; se corrigió el fixture sin alterar posiciones del AST.
Pruebas frontend/nativas anteriores y crates sin cambios no se repitieron ni se
sumaron al total; tampoco se revalidó el warning libxml/XML de GnuCOBOL.

Desarrollo del navegador de componentes implementado y probado. No es aceptación
instalada de SEU/PDM/terminal, SQL/Db2 real, PF/LF, ISO/full, ARM64, rootfs o reinicio.
F09/cinco archivos intactos y excluidos; SLS/TIMI excluidos; Db2 objetivo pendiente.
DDS condicionado/SFLCTL mantiene el bloqueo concreto de fuentes/contrato D07BU;
no se reintentó ninguna lectura denegada ni se agregó semántica supuesta.

R08 general sigue parcial: depurador visual de fuente pura (motor D07BN existente),
referencias externas/multilenguaje y herramientas/programas instalados son
faltantes distintos. El adaptador visual del motor puro requiere revisar sus
contratos/dependencias; no se inicia ni se sustituye por otra variante de listado
en esta tanda. Lo instalado dependiente de F09 conserva su exclusión; las pruebas
reales del sistema y el objetivo Db2 tienen sus propios requisitos pendientes.
