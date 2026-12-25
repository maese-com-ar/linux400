# D07CG: entrada RPG y objeto ELF de enlace

Base publicada: `c71ff4743d2d5c884905ac6d00fc118f2793f305` (D07CF).
R08/R09/F07 pide compilar y llamar desde miembros catalogados. Esta entrega
implementa la parte independiente anterior a enlace/registro: bindings de
argumentos y resultados, emisión de entrada y un objeto ELF real. **No produce
todavía el programa instalado ni ejecuta esa entrada.**

## Contratos existentes y frontera

La revisión de [CALL](../../libl400/src/service/call.rs) confirma hasta64 argumentos
de texto,4096 bytes por valor y65536 agregados, transportados como argv. El servicio
ya proporciona contexto/capacidad del job y hace admisión/autoridad. Los
[compiladores instalados](../../libl400/src/service/compile.rs) usan
`--input source.EXT --output program`, importan un ELF completo y son los únicos
que asignan catálogo/versiones/autoridades. El comando/configuración sólo registra
C/CL/COBOL; su registro no se modificó ni activó.

Las funciones [FFI existentes](../../libl400/src/ffi.rs) son clear_status,
set_status_cpf, sndpgmmsg y finish_program. La entrada nueva sólo declara esas
funciones; no las define ni reemplaza. finish_program conserva el retorno privado
del runtime existente; no se agrega socket, broker, job, lectura de FD/contexto,
reconexión o fallback. sndpgmmsg es el helper de salida textual existente; no se
afirma entrega durable a una cola de mensajes.

No hubo enlace final: no se proporcionó/verificó una biblioteca runtime para este
circuito en las ubicaciones acotadas revisadas de builds/sysroot. Eso no afirma
ausencia global. No se extrajo otro respaldo, reconstruyó el runtime ni creó una
biblioteca ficticia. La instalación/publicación/CALL y cualquier paso dependiente
de F09 siguen fuera; ninguna prueba usa su código pendiente ni un equivalente.

## Perfil explícito L400RPGARGV1

[Bindings](../../rpg_frontend/src/native/entry.rs) reutiliza nombres, tipos,
conversión canónica, INZ y Execution del frontend/backend existentes. El caller
declara listas ordenadas de globales o campos QUALIFIED; los parámetros de un
procedimiento local no se confunden con esos globales. Las listas no son una
DCL-PI IBM ni una firma ILE. No se infieren posiciones por orden de declaración.

| Comportamiento | Contrato del perfil |
| --- | --- |
| Parámetros | Hasta64 nombres explícitos distintos, normalizados igual que RPG. Se rechazan nombres desconocidos/duplicados/opciones no implementadas antes de crear salida. |
| argv | Posición1 corresponde al primer nombre, sin incluir argv0. Todos los valores se validan antes del cuerpo. Límites64/4096/65536 iguales al transporte CALL actual. |
| Faltantes/vacíos | Un faltante conserva INZ/default existente; un vacío explícito se convierte según el tipo. CHAR vacío se rellena; decimal vacío se rechaza. Valores extra no se ignoran. |
| Tipos | CHAR/PACKED/IND/INT(5) canónicos del perfil existente, sin truncación/recodificación, native packed ni copy-out de argv. UTF-8 inválido o datos fuera del tipo se rechazan. |
| Resultados | Lista explícita, hasta64 nombres. Se preparan todos como NAME=valor canónico antes de emitir; máximo65536 bytes agregados. No son parámetros por referencia entre procesos. |
| Errores | El código emitido informa por sndpgmmsg y asigna CPF0006, el identificador genérico ya usado para datos/argumentos inválidos, antes de finish_program. Es una decisión explícita del subconjunto, no equivalencia de excepciones RPG/IBM. Su propagación real no se ejecutó. |

Bindings retiene sólo metadata de los campos, no AST ni estado del runtime.
La entrada generada crea el NativeProgram compilado, liga argv, llama sus
funciones nativas y proyecta la Execution. No analiza fuente ni interpreta AST
en ejecución. SQL/I/O con contexto, terminal y spool se rechazan en este driver;
no se sustituyen por datos ficticios. La factory y FFI requieren luego el mismo
toolchain/rlib y el runtime real para completar el enlace.

## Productor ELF independiente

`rpg-compile --artifact entry-object` usa Rustc `--crate-type=bin --emit=obj`.
Conserva su modo archive por defecto. Nuevas opciones `--parameters` y `--results`
son listas separadas por comas y sólo se admiten con entry-object. No acepta
banderas de bindings que luego ignore en archive.

Escribe NAME.entry.o, NAME.rs, NAME.h, el header común, logs y BUILD_OK en un
directorio nuevo. Mantiene validación completa antes de salida, rechazo de
overwrite y fallos de Rustc preservados sin marker. El objeto debe ser no vacío,
hasta16MiB y un ELF relocatable nativo con el predicate de header existente.
**ET_REL no demuestra ABI de módulo ni habilita su importación como *MODULE.**
El archivo contiene main, el export C previo y referencias no resueltas de
runtime/Rust que el enlace final aún debe satisfacer.

La comprobación pura de [ELF](../../libl400/src/compiler/elf.rs) y NativeArtifact
se movió sin cambiar su lógica desde compiler.rs; éste reexporta los mismos
nombres públicos. El frontend consume esa misma fuente pura. Se verificó la
igualdad del bloque extraído con el original y tests de headers/truncación/
arquitectura/tipos. No se ampliaron formatos aceptados ni se modificaron los
validadores de archivo, permisos, catálogo, versiones o autoridades del importador.

El marker L400RPGENTRYOBJ1 consigna perfil, prefijo, listas normalizadas,
L400RPGCALL1/L400RPGARGV1, tamaño y BUILT_NOT_LINKED_OR_INSTALLED. Es evidencia de
finalización local, no objeto, identidad, firma, autoridad o habilitación de CALL.

```sh
export CARGO_TARGET_DIR=/tmp/l400-rpg-entry-target
export CARGO_INCREMENTAL=0
export RUSTFLAGS='-C debuginfo=0'
cargo build --locked --offline --manifest-path rpg_frontend/Cargo.toml --lib --bins
"$CARGO_TARGET_DIR/debug/rpg-compile" --profile free --prefix invoice \
  --source rpg_frontend/examples/compiler_invoice.rpgle \
  --runtime-rlib "$CARGO_TARGET_DIR/debug/libl400_rpg_frontend.rlib" \
  --dependency-dir "$CARGO_TARGET_DIR/debug/deps" --rustc rustc \
  --out-dir /tmp/l400-invoice-entry --artifact entry-object \
  --parameters PRICE,QTY --results TOTAL
# Inspección exclusivamente: no enlazar/ejecutar el objeto.
python3 rpg_frontend/tests/entry_object/check.py \
  --compiler "$CARGO_TARGET_DIR/debug/rpg-compile" \
  --runtime-rlib "$CARGO_TARGET_DIR/debug/libl400_rpg_frontend.rlib" \
  --dependency-dir "$CARGO_TARGET_DIR/debug/deps" --rustc rustc \
  --out-dir /tmp/l400-entry-check
```

## Evidencia y lo que falta

PASS:231 tests Rust del frontend, ocho nuevos: seis de bindings y dos del
predicate ELF compartido. Los bindings se prueban con el programa real puro
(defaults25.00, decimal exacto18014398509481984.06, orden explícito, qualified,
límites y rechazos); **no se ejecuta el main nuevo ni su FFI**. Una firma de
lifetime del helper de test se simplificó; la fixture inicial de CHAR excedía el
límite original65536 de almacenamiento y se corrigió sin cambiar ese límite.

17 controles de compilación/inspección producen dos objetos reales x86_64:
FREE77808 bytes y COLUMN82448 bytes. readelf/nm muestran main y el export C
definidos y las cuatro FFI existentes sin resolver, sin reemplazos. Se verifica
header C con syntax-only, bindings inválidos, salida existente intacta y fallo
real de Rustc sin BUILD_OK. No enlace ni ejecución de esos objetos.

22 regresiones del modo archive con sus callers C puros existentes, Clippy
all-targets -D warnings y formato pasan. No es ejecución del runtime instalado.
No se repiten suites TUI/servicio o módulos ajenos; sus aceptaciones no se deducen.
Dependencias/locks sin cambios, build offline y grafo sin l400/libl400; únicamente
se incluye el contrato puro de header ELF compartido.

El siguiente hito sigue siendo miembro catalogado→compilación/corrección→CALL
en PDM/SEU sin shell. Ahora la entrada tiene implementación y objeto de enlace;
faltan, con dependencias concretas:

1. Enlazar con frontend/stdlib y runtime reales del toolchain compatible, validar
   el ELF final y luego su comportamiento/contexto/CPF. No se puede reemplazar
   esa validación por inspección del relocatable o funciones ficticias.
2. Adaptar el productor al contrato instalado input/output y a una configuración
   de toolchain explícita; transportar los bindings declarados y formato sin
   inferirlos. Registrar metadata/comando y despacho PDM/SEU sólo cuando el
   productor completo esté listo, conservando las validaciones existentes.
3. Validar fuente/revisión, autoridad, versión/catálogo, publicación, listados y
   CALL reales. No se ejecutan aquí y cualquier dependencia de F09 permanece
   detenida, sin otra ruta de historial o recuperación.

No hay aceptación G07/A03 instalada, PF/LF tipados/atomicidad, Db2 real,
ISO/full/ARM64 o multiusuario/reinicio. SLS/TIMI excluidos y Code for IBM i/TN5250
futuros fuera del cierre. F09/cinco archivos intactos. Sin nuevas credenciales,
permisos, servicios, bibliotecas host, backups, merge/tags/Actions o Andrex.
