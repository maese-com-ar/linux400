# D07CL: depuración RPG con registros de trabajo

Base D07CK: `f6f7915ffaed504949f04a80a97ef5758dcd35fa`, 23/10/2026.
Requisito original R08/F07: depurar fuentes con breakpoints, pasos, variables y
contexto de ejecución. D07BN/BW sólo admitían Program puro; IoProgram/InputSession
ya implementaban I/O de registros en memoria, pero no podían depurarse. Este
incremento conecta ese intérprete y su widget, sin agregar otro formato o store.

## Desarrollo funcional

[InputSession::debug](../../rpg_frontend/src/io.rs) ejecuta una sola invocación
cooperativa sobre el frame y registros explícitamente vinculados. Usa el mismo
Engine y las mismas operaciones/validaciones que execute. Los hooks sólo observan
los sitios antes de ejecutarlos; no repiten una operación para mostrar su estado.
No se cambian parser, USAGE, claves, codec L400TXT1, indexación o semántica CRUD.

IoProgram::debug_sites incorpora CHAIN/SETLL/READ/READE/WRITE/UPDATE/DELETE como
RecordIo, incluyendo procedimientos y bucles. Stop conserva un mapa propio de
flags FOUND/EQUAL/EOF por archivo, junto con variables visibles/globales, pila,
scope, aliases y CONST ya existentes. Sin I/O el mapa está vacío y el debugger
puro conserva su comportamiento. Los límites de pasos/profundidad siguen siendo
los del intérprete; no se miden ni cambian procesos o recursos del host.

Step/next/out/continue y breakpoints reutilizan el controlador existente. Terminar
una invocación antes de WRITE impide ese WRITE; los cambios de memoria completados
antes permanecen. No se implementa rollback, reanudación, persistencia o recovery.
Los snapshots son texto/flags propios de sólo lectura, no referencias mutables
a filas o a un job instalado. Invalidar un breakpoint/frame no escribe registros.

[IoDebugger](../../source_tools/src/debugger.rs) recibe fuente RPGLE free, Options
y InputFile explícitos. Compila y valida todos los bindings antes del inicio;
posee el working set. Comparte View y teclado con el debugger puro y agrega el
panel Files: flags actuales durante las pausas y finales al terminar. La vista
pura conserva su ciclo de cuatro paneles; el modo registros tiene cinco.

El buffer debe coincidir byte por byte antes del inicio. Inputs globales inválidos,
source alterado, perfiles SQLRPGLE, SQL o archivos sin binding se rechazan.
Una vista que terminó no inicia otra vez. El caller puede exportar sus filas de
trabajo mediante records; no hay apertura, publicación o escritura de PF/LF.
No se añade depuración SQL, de ELF nativo, catálogo, spool o terminal instalada.

## Ejemplo y pruebas

```sh
cargo test --locked --offline --manifest-path rpg_frontend/Cargo.toml
cargo test --locked --offline --manifest-path source_tools/Cargo.toml
cargo run --locked --offline --manifest-path source_tools/Cargo.toml \
  --example debug_working_records
```

El [fuente RPG real](../../rpg_frontend/examples/debug_records.rpgle) lee una fila,
modifica su importe, la actualiza, escribe otra, recorre la clave, elimina la
primera y observa EOF. El ejemplo muestra el widget real sobre Buffer, sin bucle
de terminal. Resultado: **8 sitios I/O**, una fila `ID=2 AMOUNT=2.00`, `N=2`.
Los mismos registros y globals coinciden con execute ordinario, byte por byte.

PASS: **344 tests Rust** (237 frontend,107 SourceTools),10 nuevos. Cubren cada
opcode una vez, flags previos/EOF, breakpoints, finalización antes de WRITE,
mutaciones previas conservadas, frame/buffer inválidos, presupuesto y pasos
into/out/next con DS local. Pruebas de renderizado usan el widget y eventos
reales; no mocks de resultados. Clippy all-targets/formato de ambos componentes,
ejemplo y compilación de integración de os400-tui PASS. No se ejecutó la TUI
instalada ni se sumó ese check como aceptación interactiva.

Los dos fallos iniciales eran fixtures fuera del contrato existente: faltaba
USAGE(*INPUT) y se puso cuerpo principal después de procedimientos. Se corrigieron
las fixtures manteniendo el parser; luego todas las pruebas pasaron.

## Investigación musl admitida en este mismo Cloud

Actualización posterior: [D07CM](D07CM-rpg-sql-debugger.md) registra la aclaración
que permite descargar/inspeccionar archivos públicos sin nueva aprobación y
su preparación efectivamente completada. La espera descrita debajo corresponde
al cierre histórico D07CL; instalación y ejecución nuevas siguen separadas.

La [documentación oficial de plataformas](https://doc.rust-lang.org/rustc/platform-support.html)
incluye x86_64 y aarch64 musl con host tools. Eso significa que hay compiladores
para ejecutarse como herramientas musl, además de targets de salida.
[rustup explica](https://rust-lang.github.io/rustup/cross-compilation.html) que
agregar un target instala su stdlib; no cambia el host del compilador y puede
necesitar un linker adicional. Un cross build válido no equivale a una toolchain
nativa. El productor/receta actual no tiene un target cross implícito.

Se revalidó mediante GET pequeño el manifest oficial stable: Rust1.99.1,
fecha2026-10-15, SHA256 fb152be80975c194aa5fc684b2aec3a6e14e2b855efe2faa4e5f8ae6e590f463,
idéntico al cache local. Declara rustc/Cargo/std x86_64-musl disponibles. HEAD200
confirmó los tres archivos: **162591252 bytes comprimidos (155.06MiB)** en total,
sin descargar sus cuerpos. La disponibilidad no certifica ejecución o cuotas.

Los caches instalados sólo tienen host/rustlib GNU (1.99.1 actual,1.99.0 previo).
Las definiciones musl del crate libc no son una stdlib o libc instalada. No hay
entradas en los filtros de imágenes Docker rust/alpine/linux400/l400 consultados;
no se afirma ausencia global de cualquier imagen. No se hizo pull/run, extracción,
instalación, cambio de acceso, usuario, librerías del host o loader.

La [propuesta mínima revisable](../plan/native-musl-provision-proposal-20261023.json)
enumera URLs oficiales, SHA256, tamaños y prefix nuevo en /tmp. Requiere aprobación
para obtener/desempaquetar los tres componentes e inspeccionar sus ELF/manifests,
sin ejecutar install.sh, ldconfig o los compiladores nuevos. Esa inspección debe
determinar si requieren loader/runtime/CRT adicional antes de proponer instalación
privada exacta. No se supone que un prefix aislado resuelva un intérprete ausente.
La delegación vigente exige no instalar software no autorizado: **no se ejecutó**.

No se usó Rustup sobre rutas anteriormente denegadas ni se alteraron credenciales.
No se vuelve a ejecutar el diagnóstico E0463 o gates ya cerrados para fabricar
avance. La toolchain oficial existe; faltan provisión autorizada y calificación
local, no una nueva afirmación de imposibilidad general de producir musl.

## Frontera restante

Este componente cierra depuración de registros de trabajo en proceso para el
subconjunto declarado. R08/G07 general sigue parcial: editor/programa catalogado,
autoridades/revisión y ejecución instalada, SQL/depuración nativa/multilenguaje
requieren sus integraciones. No se extrae un servicio sin historial para probarlas.
F09 y sus cinco archivos permanecen excluidos e intactos. Db2, PF/LF persistentes,
ISO/full/ARM64 y native-musl/release no quedan calificados por estos resultados.
SLS/TIMI excluidos; Code for IBM i/TN5250 siguen futuros fuera del cierre actual.
