# LLVM22: inicializadores de caracteres conocidos — 29/10/2026

Este corte de a4543cd es histórico. La continuación de
[CHGVAR literal](llvm-literal-assignment-20261029.md) amplía las asignaciones
conocidas y registra el consumidor compacto; no reescribe estos resultados.

`a4543cddde535292ddc477b258cb810310f491fb` amplía el perfil LLVM22 a
`DCL VAR(&TEXT) TYPE(*CHAR)` sin LEN, con VALUE literal opcional, y lecturas
de ese texto en SNDPGMMSG nombrado o posicional. Se propagan valores conocidos
de un programa cerrado; no se acredita almacenamiento mutable/debug general.
[Recibo](llvm-closed-character-20261029.json).

**109 pruebas Rust actuales PASS**:94 C/frontend y15 LLVM, cinco nuevas.
Consumidor real:9 ELF privados exit0 y22 rechazos CLI. Cargo Clippy all-targets
-D warnings, rustfmt y diff-check PASS.13 locks, dependencias y C predeterminado
permanecen. La regresión global y aceptación instalada/humana no se repitieron;
estos PASS locales no son CI remota PASS ni un cierre del preliminar.

## Contrato que se implementa

El contrato procede de [D07I](../architecture/D07I-cl-scalar-declarations.md),
`declarations::Spec::Legacy`, `compiler::generate_command_call` y el helper C
`l400_cl_assign_typed`. TYPE(*CHAR) sin LEN conserva el buffer textual legacy
de1024 bytes, con máximo1023 bytes de datos y sin padding añadido. No se generaliza
ese límite al descriptor CHAR con LEN ni se presenta como el default de IBM i.

Antes de ampliar LLVM se compiló/ejecutó el C preservado con el archive real:
variables inicialmente vacías, inicializadores en orden léxico, un valor UTF-8
de1023 bytes y fallo de ejecución al intentar1024 bytes. El contrato de símbolos
globales permite leer vacío antes de un DCL posterior. No se inventa otra regla
de inicialización por conveniencia del backend.

Ejemplo del perfil ampliado:

```text
PGM
DCL VAR(&TEXT) TYPE(*CHAR) VALUE('hola')
SNDPGMMSG MSG(&TEXT)
ENDPGM
```

El planificador comparte validación de declaraciones y nombres de storage con C.
Valida todos los DCL, semillas vacías y mensajes antes de crear IR; aplica cada
inicializador en su posición de fuente. Con literales, sin inputs ni operaciones
que muten/expongan direcciones, esas lecturas pueden emitirse como constantes.
Reutiliza la ABI informativa real void(const char*), main/return0 y verificación
del módulo. No altera Compiler ni sus guards existentes.

TYPE debe ser explícito *CHAR; VALUE, si existe, debe ser un literal UTF-8 sin
NUL que quepa en la capacidad legacy. TYPE omitido, LEN explícito, tipos
numéricos/lógicos, inicializadores por copia/expresión, CHGVAR, parámetros PGM,
control, CALL/módulos y routing/inquiry/escape permanecen rechazados. El runtime
calificado trata el argumento de mensaje como texto de sólo lectura; el perfil
no expone direcciones de variables.

Un inicializador demasiado largo se excluye del perfil LLVM durante compilación
y conserva el objeto anterior. **No se afirma equivalencia del error con C**:
C produce su fallo en ejecución/CPF; bajar ese camino requiere implementar sus
errores y monitores. No se trunca un valor ni se omite una declaración que fallaría.

## Pruebas y consumidor

TDD inicial:12 PASS/2 FAIL→14 PASS; se añadió después un control de AST crudo y
la suite final contiene15 tests LLVM. Los cinco nuevos comprueban orden/defaults,
objeto real desde Compiler, capacidad por bytes UTF-8, exclusiones, objeto previo
intacto y ausencia de IR ante declaraciones crudas inválidas/duplicadas/NUL.
La comparación commands/statements y la prevalidación completa siguen activas.

El [runner](../../scripts/dev/validate_llvm_literal_candidate.py) conserva las
pruebas literal/posicional y agrega programas de inicialización y borde UTF-8:
lectura anterior al DCL, valor posterior, vacío, espacios preservados y1023 bytes.
Se usa el mismo archive runtime real y el C calificado conservado; no se reconstruye
un grafo C. Los mensajes de ambos coinciden exactamente. El banner C preexistente
se comprueba por separado. Nueve ELF y22 negativos, sin catálogo/installed CALL.

Fuentes, stdout/stderr, hashes y tres ELF representativos comprimidos quedaron
en almacenamiento persistente. El archivo de prueba tiene138.028.967 bytes y
sus miembros se verificaron contra los ELF originales. Los datos del runtime
y compilers se identifican por hashes en los recibos.

## Presupuesto específico, no relajación de un rebuild

El guard anterior de6GiB se conserva byte-idéntico. Se informó antes de ejecutar
un presupuesto nuevo sólo para este alcance/cache LLVM/dev: mínimo4,5GiB,
crecimiento máximo1,5GiB, reserva2GiB y parada adelantada a3GiB libres. La base
medida anterior no se extrapola a un rebuild completo. Se comprobaron los
artifacts de l400/InkWell/llvm-sys y el resto de dependencias directas calificadas.

La nueva sesión mantiene Rust1.99.1, manifest/features/dev, locked/offline,
un job, incremental0,13 locks y el mismo SDK. El supervisor muestrea cada0,1s,
vigila crecimiento y termina sólo su grupo de procesos si pierde margen.
También aborta ante `Compiling` de una dependencia distinta de clc, incluso al
revisar el log final de un proceso rápido. No se deshabilitan controles de host.

- Inicio:6.069.129.216 bytes disponibles.
- Crecimiento máximo muestreado:429.830.144 bytes, incluyendo preservación.
- Mínimo/final de sesión:5.639.299.072 bytes.
- Ninguna dependencia recompilada o distinta por hash; no hubo stop de margen.
- Sin borrados, otra toolchain/perfil/SDK, cambios de permisos o entorno nuevo.

Los stop handlers no se declaran certificados por un ensayo de agotamiento;
no fue necesario activarlos. Las cifras califican este bloque acotado, no otras
configuraciones. Otro bloque debe identificar su cache, artifacts y presupuesto
antes de compilar; no hereda permiso de limpieza de los15 archivos anteriores.

## Plan abierto y rollback

R04/R09 avanzan por un subconjunto útil de inicialización de texto. El
[mapa preliminar](preliminary-reconciliation-20261029.md) sigue parcial:
CHGVAR/copia/inputs/control y demás lowering requieren desarrollo; LLVM23,
Db2/SDK, durable17, contratos IBM incompletos, recuperación/PTF e instalación/
aceptación conservan sus dependencias. SLS y clientes futuros no se inician.
No hubo BPF/kernel/VM, servicios o admisión de programas instalados.

Rollback funcional:revert de a4543cd. El guard precedente y backups/refs se
conservan; documentos y recibos son otro commit. Publicación por la WIP existente,
PR17 draft hacia develop, sin merge de PR, retarget, deploy o modificación de cuerpo.
