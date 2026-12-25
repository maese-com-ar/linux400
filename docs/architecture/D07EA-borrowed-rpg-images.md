# D07EA — imágenes RPG-FREE1 con contexto prestado

25/10/2026. Continúa [D07DZ](D07DZ-borrowed-cobol-images.md). Bloque finito de
compilación, paquete, imagen y consumo RPG propios en proceso; imágenes Rust de
fuente propia quedan para el siguiente bloque. No ABI IBM/Rust general ni
integración instalada, Worker/CALL o código arbitrario.

`BorrowedProgram::signatures` valida el mismo perfil del emisor antes de devolver
exports seleccionados; admite DCL-PR explícitos y preserva CONST/VALUE/referencia.
`rpg::borrowed::validate_tables` comparte las comprobaciones completas anteriores.
El perfil sigue siendo procedure-only RPG-FREE1: sin main, SQL/DCL-F, ciclos o
búsqueda de imports. El descriptor2, perfil y tablas de passing ordenadas se
contrastan con los exports/imports del frontend antes de compilar.

`compiler::service::borrowed::native` produce un objeto ELF propio con factories
privadas de creación y tablas. La receta canónica `L400NATIVEBPKG1` fija productor
RPG, descriptor/perfil, CONST/VALUE/referencia, fuente/emisión, frontend exacto,
prefix derivado y módulo. No contiene un presupuesto nuevo por servicio.

El build usa el **mismo compilador y rlib/dependencias compatibles con unwind**
para objeto y bridge. La preparación inicial `panic=abort` fue rechazada por el
compilador; se preparó `CARGO_PROFILE_DEV_PANIC=unwind` sólo en el target temporal.
La fachada rlib de Cargo requiere además el directorio real de dependencias: se
verificó el mismo SHA del rlib de `deps`. No se cambió la configuración del repo
ni se instaló software. Un rlib incompatible nunca se presenta como imagen válida.

El bridge se enlaza dentro de la misma imagen con el objeto y el frontend exacto.
Boxes, traits, Vecs, allocators y diagnostics Rust no salen de ella. El host ve
sólo C ABI2: prefijo data/length y slot opaco, spans de texto canónico y callbacks
prestados. Init compara tablas reales con metadata antes de crear estado; dispose
libera dentro de la imagen, explícitamente. No se castea C/COBOL/ABI1 a este host.

`BorrowedContext` del bridge traduce paso/enter/leave/import al host C2. Los
imports usan el alias y contrato completo fijados, buffers privados, copias
íntegras validadas y aceptación final de las referencias/retorno. No se pasan
valores Rust entre imágenes. Estado E2 privado por job/versión y A3 en entrada/
aceptación siguen en binder/manager. Un presupuesto único cubre grafo, bucles,
procedimientos y servicios; no es enforcement de CPU ni interrupción nativa.

La imagen managed fija metadata exacta, requisitos dinámicos medidos en dos
pasadas y receipt. `L400NATIVEBIMAGE1` transporta paquete+receipt+ELF,<=16MiB;
decode verifica schema, bounds, digests, tablas e imagen sin aprobar ni cargar.
La admisión exige revisión unsafe del código propio y del cierre de runtimes ya
residentes. Hashes/nombres no prueban procedencia. Carrier mixto se valida antes
de mapping y origen/dirección de símbolos y runtime se verifican después.

Residente/leases/drain/dispose se reutilizan. NODELETE implica cierre lógico,
código hasta terminar el proceso. El bridge captura unwind antes de C; Internal8
marca la instancia inutilizable y rechaza la invocación; Rejected9 queda sticky.
La observación del status nativo es interna y no cambia C ABI2 ni los adaptadores
previos. No hay replay/reset/rollback ni limpieza nativa en Drop. La fixture de
unwind de fuente Rust se califica separadamente al implementar ese productor;
estas fixtures RPG verifican errores de lenguaje y presupuesto, no panic deliberado.

Dos imágenes reales ejecutan ROOT→POST dos veces, counter/observe, decimal exacto
superior a2^53 (.05/.07), referencias y CONST, locales reinicializados y estado
separado en otro job. Se prueban calls/depth/work compartidos, error después de
efectos, capacidad y un bucle cooperativo. Driver Rust propio revoca/reemplaza el
leaf después de aceptar una respuesta privada; salida/error externos se retienen
sin reingresar al job. La respuesta aceptada queda sólo en el estado retirado del
driver. Plan/prototipos, tablas, frontend, aprobación/runtime y codec inválidos
fallan explícitamente.

55 pruebas únicas PASS (8 nuevas/47 regresiones),1 generador manual no ejecutado.
Regresiones de RPG estático prestado, C prestado, imágenes C prestadas, imagen
RPG anterior, binder y grafo. Frontend se valida con su manifest independiente.
Clippy estricto core/frontend, formato y check TUI PASS en el recibo D07EA; no batería
completa del producto.

Faltan imágenes de fuente Rust propia, comandos/configuración y contextos SQL/DDS.
F09/cinco archivos, AUTL y registro17/sidecars intactos. Sin aceptación instalada,
Db2, pools físicos, ISO/full/ARM64/musl/XML. Code for IBM i/TN5250 futuros y SLS/
TIMI/LIC excluidos mantienen su estado. Sólo Cloud local, sin GitHub ni cambios
de identidad/credenciales después del401 registrado.
