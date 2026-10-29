# LLVM22: CPF0006 conocido, MONMSG y construcción estable — 29/10/2026

`2d663dbd6f3c0ca417b2066245f125282eda68c2` baja errores de capacidad CHAR
conocidos y monitores simples del contrato C. `73cbcd5` agrega construcción
privada en ruta estable, oráculos C verificados y fixtures sin DWARF.
[Recibo](llvm-cpf-monmsg-retention-20261029.json).

**124 Rust actuales PASS**:94 C/frontend y30 LLVM, cuatro tests nuevos.
TDD24 PASS/6 FAIL→30 LLVM PASS. Ocho tests Python de integridad del oráculo PASS.
Clippy Cargo all-targets con `-D warnings`, rustfmt y diff-check PASS.
No se repitió la suite global ni se declara CI remota/aceptación preliminar PASS.

## Alcance funcional

Se mantiene el programa cerrado de [CHAR/capacidad](llvm-char-copy-len-20261029.md),
sin inputs ni direcciones observables. DCL/CHGVAR que no caben ahora producen
CPF0006 en ejecución, conservando el valor anterior; DCL fallido deja vacío.
Sin monitor, `l400_finish_program` devuelve fallo antes de efectos posteriores.
Este camino ya no se presenta como una forma de fuente no soportada.

El planner valida todas las formas y ambas vistas del AST antes de crear IR,
incluidos EXEC no alcanzados. Conserva símbolos globales, orden léxico y
capacidades de [D07I](../architecture/D07I-cl-scalar-declarations.md).
Reconoce monitores de programa en la sección inicial PGM/DCL y los hermanos
adyacentes de comando. Gana el primer matching en orden de fuente: exacto
CPF0006 o genérico CPF0000. Sin coincidencia local, se busca el de programa.
Se limpia status antes del handler. Un handler fallido propaga una sola vez,
sin repetir el comando ni caer en el siguiente handler.

Este incremento exige MSGID literal nombrado. EXEC admite CHGVAR o SNDPGMMSG
informativo, o puede omitirse. Valores/errores son conocidos; se pliega la
selección del handler y se emiten set_status_cpf/clear_status/finish reales.
No se promete almacenamiento mutable general o despacho de status dinámico.
La ABI booleana de matches_cpf no se importa en este lowering; su calificación
LLVM general del TDD escrito queda pendiente. No se inventa un extern para el
helper C static inline l400_cl_assign_typed.

Inputs, expresiones, tipos no CHAR, IF/bucles/transferencias, CALL/módulos,
handlers complejos, mensajes autenticados/inquiry/escape y otras formas de
monitor siguen rechazados. La CLI conserva su rechazo de output existente,
incluido para un programa cuyo fallo runtime ahora está soportado. Formas
no soportadas conservan el objeto anterior y no dejan IR parcial.

## Consumidores y pruebas

Diez fuentes CM01–CM10 del [catálogo de expectativas](../../cl_compiler/clc/tests/fixtures/cpf-monmsg/cases.json)
se validaron contra C y LLVM en cuatro programas: manejados, fallback de
programa, no manejado y handler fallido. Ocho ejecuciones frescas:cuatro exit0
y cuatro exit1 esperado. Los cuatro ELF C se volvieron a ejecutar por identidad,
sin recompilarlos. Se comprobaron seis rechazos CLI, incluida preservación de
output. CM11 cubre un handler CALL excluido; las discrepancias de vistas del
AST se prueban en Rust. El catálogo contiene expectativas, no recibos de ejecución.

Regresión literal/CHAR: tres ejecuciones nativas,29 mensajes C/LLVM iguales y
29 rechazos CLI. Siete antiguos rechazos por tamaño migraron a pruebas de
capacidad Rust y al camino CPF runtime; no se oculta ese cambio de admisión.
El banner C se verifica por separado. No hubo catálogo ni CALL instalado.

## Retención y capacidad

Sólo se retiraron los92 archivos aprobados del manifiesto SHA256
`78a560b452375ce720cb7f1084f55ae70628b6b17cf213e4428d8cd256a256b8`.
Asignación5.285.822.464 bytes; ganancia disponible medida5.285.801.984 bytes.
Fuentes/basal,13 locks,16 bundles, SDK, evidencias, compiladores calificados y
runtime se verificaron conservados. Se registró la visibilidad parcial de
procesos de infraestructura; no se afirma inspeccionarlos ni se ampliaron permisos.

El inventario había omitido unidades host/check de Clippy. Dos supervisores
detuvieron compilaciones no previstas; se resolvió el DAG local mediante
Cargo metadata offline y se recompuso sólo ese subgrafo con límite512MiB,
reserva2GiB, stop3GiB y aborto de paquetes externos. Clippy finalmente pasó.
Se recrearon seis rutas de caché retiradas; no se volvieron a borrar. Las seis
dependencias/archives calificados permanecieron por hash. Futuras propuestas
deben conservar todos los modos activos:build, tests y Clippy, incluidos sus
build scripts; el snapshot actual tiene401 nodos y ninguna referencia sin resolver.

La [ruta estable](../../scripts/dev/build_llvm_candidate.py) aplica
`-C strip=debuginfo` sólo al target final, sin RUSTFLAGS/perfiles globales ni
otra copia CLI por checkpoint. Registra hashes de inputs antes/después del
build. El [consumidor](../../scripts/dev/validate_llvm_literal_candidate.py)
califica `--strip-native-debuginfo` con adaptador cc privado; no cambia cc del host.
La clave del oráculo incluye fuente, C/runtime, target, compilador de enlace y
receta; también comprueba el ELF antes de reejecutarlo. No acepta recibos obsoletos.

Mediciones:CLI291,3→126,5MB; fixture221,6→62,8MB. En fuentes idénticas C/C y
LLVM/LLVM coinciden stdout completo, exits y seis secciones código/datos/unwind.
No quedan secciones DWARF; `.debug_gdb_scripts` asignada se conserva. No se
aplica a aceptación SEU/debugger que requiere DWARF. Opciones documentadas por
[Cargo](https://doc.rust-lang.org/cargo/commands/cargo-rustc.html) y
[rustc](https://doc.rust-lang.org/rustc/codegen-options/index.html#strip).

Todos los supervisores conservaron mínimo inicial4,5GiB, reserva2GiB y stop3GiB;
el bloque principal tuvo techo1,5GiB y los chequeos acotados512MiB. No hubo
parada por capacidad, nueva poda, SDK/permisos/security/locks cambiados ni uso
nuevo de /tmp para fixtures. Los ELF y recibos permanecen en almacenamiento
persistente; las sesiones cerraron. No se promete retención cero para fixtures
nuevos ni autorización de podas futuras.

## Continuación y rollback

El [plan preliminar](preliminary-reconciliation-20261029.md) sigue abierto.
Status/inputs dinámicos, formas adicionales de monitor, control/expresiones,
tipos, ABI módulos y LLVM23 requieren sus propios contratos, TDD y consumidor.
Db2, durable17 y aceptación instalada conservan sus límites. Sin kernel/BPF/VM,
merge o deploy. PR17 permanece draft; cuerpo y ramas permanentes preservados.

Rollback funcional: revertir2d663db; para retirar el driver, revertir después
73cbcd5. La limpieza aprobada no es reversible por git: esos perfiles históricos
se reconstruyen desde fuentes conservadas. Documentación/recibo son otro commit.
