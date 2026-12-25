# D07CO: presupuesto del buffer fuente y versiones native-musl

Base D07CN: `55e20518eb8d543926ea25429a5895159de459de`, 23/10/2026.
Requisito original R08/F07: controles de edición coherentes con el miembro
fuente. No se agrega un formato de lenguaje, backend o store.

## Desarrollo funcional: mismo contrato en lectura, edición y guardado

El servicio source.rs admite hasta 65536 bytes UTF-8 y rechaza NUL. Los comandos
de línea de SEU ya tenían ese máximo, incluyendo separadores LF, pero el lector
local, Char y Enter no lo aplicaban. Un usuario podía producir un buffer que el
servicio no aceptaría guardar. La prueba inicial reprodujo una inserción que
llevaba un buffer de 65536 a 65537 bytes; falló antes del arreglo y pasa después.

El módulo privado [buffer](../../os400-tui/src/screens/str_seu/buffer.rs) comparte
el máximo con los [comandos de línea](../../os400-tui/src/screens/str_seu/line_commands.rs).
Cuenta bytes UTF-8 más LF, no caracteres ni columnas de pantalla. El lector
local lee como máximo límite+1 y rechaza tamaño, NUL o UTF-8 inválido sin
truncar a una fuente aparentemente válida. Conserva el NotFound inicial para
crear un miembro nuevo, como antes; las cargas inválidas usan el estado D07CN.
La respuesta de una recarga remota también se valida antes de reemplazar datos.

[STRSEU](../../os400-tui/src/screens/str_seu.rs) decide si admite una inserción o
Enter antes de modificar texto, cursor o undo. Enter consume un byte LF.
En OVR, reemplazar o blanquear una celda ASCII no aumenta el tamaño y sigue
funcionando al límite; agregar al final sí se comprueba. Borrar permite liberar
capacidad. NUL se rechaza en INS y OVR. El guardado vuelve a validar el buffer
antes de unir/copiar texto o invocar escritura/RPC. Los comandos de línea
validan también el resultado completo antes de entregarlo al editor.

Un rechazo sólo informa CPF0006 y conserva el estado anterior; no invalida una
carga válida ni exige recargar para continuar borrando/editando. No se agregan
archivos de staging, guardado atómico, journal, recuperación o alteraciones del
hook CPF. Autoridades, permisos y protocolo de catálogo no se modifican.

PASS: **32 tests Rust** (3 buffer, 6 comandos de línea, 23 handlers/editor),
**9 nuevos**, Clippy de biblioteca TUI con -D warnings y formato. Comprueban
límites UTF-8/LF, lector que se detiene en 65537 bytes, overflow aritmético,
NUL, OVR al límite, borrado, undo, lectura y guardado inválidos sin cambiar los
bytes del fixture. La reproducción previa del exceso se conserva como FAIL
esperado anterior, no como fallo pendiente del producto.

Las pruebas de render del cierre anterior no se repiten porque este cambio
afecta admisión/lectura y ya se conoce su efecto CPF. No se desactiva ni se
extrae ese hook para fabricar pureza. Se ejecutan los nuevos tests y regresiones
de handlers sin render, con GNU 1.99.1 ya instalado; el root sintético permaneció
vacío antes/después de todos los comandos. No hay QHST nuevo, servicio instalado,
l400cmd, compilación de programas de usuario, CALL o ensayo F09 en esos tests.

## Ensamblado y sólo dos diagnósticos native-musl aprobados

Andrés aprobó preparar los prefixes privados y ejecutar únicamente rustc -Vv
y cargo -V (Sentinel_e743ee4f61908191a6250f9978ee324b). Se usó exactamente la
[propuesta revisada](../plan/native-musl-provision-proposal-20261023.json) de
D07CN, sin ampliar sus argv ni ejecutar instaladores, scripts APK o ldconfig.

Se ensamblaron 152 archivos de los manifest.in oficiales Rust y los dos archivos
de runtime musl/libgcc ya verificados, más dos enlaces internos del loader:
**154 archivos regulares, 804276890 bytes**. Se verificaron hashes/modos por
archivo. Los nuevos prefixes permanecen bajo /tmp/linux400-native-musl-1.99.1;
no se modificaron /lib, /usr, /etc, Rustup, HOME, PATH global, credenciales o
configuración del host. Los cinco comprimidos canónicos se conservan.

Los dos comandos exactos por loader privado terminaron con exit 0:

- rustc 1.99.1, commit 58cf8f9c35b355199727627d07ae34a4e2846d67,
  host x86_64-unknown-linux-musl, LLVM 23.1.1.
- cargo 1.99.1, commit 5f94df478, fecha 2026-08-27.

[Recibo portable](../plan/native-musl-private-installation-20261023.json):
argv, stdout, hashes, modos y enlaces. Esto acredita ejecución de las versiones
de herramientas musl mediante loader privado sobre este Cloud; el host base
sigue GNU. No se compiló con ellas, ejecutó linker/proc macros, hizo Cargo build,
activó configuración Linux/400 o ejecutó otro binario nuevo.

## Siguiente operación concreta, todavía no autorizada ni ejecutada

La [sonda propuesta](../plan/native-musl-next-probe-20261023.json) contiene el
fuente literal de una función pública que usa std::mem::size_of, un directorio
nuevo y un único argv para emitir metadata de biblioteca con sysroot privado. Rust documenta
[--emit=metadata y --sysroot](https://doc.rust-lang.org/rustc/command-line-arguments.html).
Se propone un presupuesto de 128 MiB de disco temporal y las reservas existentes.
El directorio no se creó ni se ejecutó ese comando: la aprobación recibida sólo
cubrió las dos versiones. Metadata tampoco certificaría enlace o una release.

Para una construcción real falta además calificar cómo la receta lanza Rustc,
Cargo y sus procesos hijos con el loader privado. Hoy espera paths directamente
ejecutables; el intérprete absoluto de esos ELF no existe en /lib del host.
No se instaló un wrapper, cambió ese intérprete o utilizó un runtime alternativo
para omitir esta frontera. Cualquier sonda/enlace/build nuevo requiere el alcance
correspondiente; el gate de release existente no se vuelve a presentar como
desarrollo ausente ni se ejecuta con insumos no calificados.

R08/G07 instalado, PF/LF tipados/atomicidad, ILE/depuración nativa y Db2 siguen
parciales con sus propios contratos. ISO/full/ARM64 no calificados. F09 y sus
cinco archivos intactos, sin ensayo equivalente; SLS/TIMI excluidos y Code for
IBM i/TN5250 futuros fuera del cierre actual. Misma WIP/PR17 draft/develop,
sin PR edits, merge, tags, Actions, nuevos backups o trabajo en Andrex.
