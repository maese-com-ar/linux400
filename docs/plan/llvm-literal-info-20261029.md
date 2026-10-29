# LLVM22: primer lowering de mensajes literales — 29/10/2026

Checkpoint histórico5e233df. El incremento posterior
[fc26667 y recuperación de capacidad](llvm-positional-capacity-20261029.md)
califica también un literal posicional, preservando el resto de los rechazos.

`5e233dfa41b0847eeca0f427af5f690c58018b9d` agrega lowering real de
`SNDPGMMSG MSG('literal')` y su variante con `MSGTYPE(*INFO)` literal opcional.
Se conserva LLVM22.1.8/llvm-sys221 e Inkwell0.11; C sigue predeterminado.
No se declara LLVM completo ni migración23. [Recibo](llvm-literal-info-20261029.json).

**230 pruebas Rust focalizadas PASS**: source_tools128 y CL con LLVM102,
que incluyen94 C/frontend y8 específicas LLVM. No sumar nuevamente las8 ni
los filtros repetidos. La base agregada762/4 Python es histórica y no fue
repetida en esta tanda; no hay aceptación instalada/humana o CI remota PASS.

## Contrato y cambio

El contrato positivo procede de `compiler.rs` y de la ABI real existente
`libl400::ffi::l400_sndpgmmsg(const char*)`: recibe texto UTF-8 terminado en NUL,
retorna void e imprime el mensaje informativo. No se agrega un transporte de
mensajes de operador ni se infiere semántica IBM que falta documentar.

El programa se valida completo antes de crear funciones/globales IR. Se admiten
marcos PGM/ENDPGM sin argumentos y sólo MSG StringLiteral, exactamente una vez,
con MSGTYPE Keyword/StringLiteral *INFO opcional, único y sin distinción de caso
en el valor. Se rechazan NUL y parámetros/valores restantes. Los dos árboles
commands/statements deben coincidir en orden y contenido: una divergencia no
puede omitir mensajes. No se aceptan control de flujo, CALL, módulos, parámetros
PGM, declaración/variable, MSG posicional, duplicate keywords, MSGF/MSGID/TOMSGQ,
*INQ o *ESCAPE. Los guards previos de Compiler y el C predeterminado se conservan.

Cada literal genera una constante terminada en NUL y una llamada ordenada a
la función externa `void(ptr)`, no variádica. Main retorna0. La emisión verifica
el módulo antes de escribir el objeto. La prevalidación impide efectos parciales
IR y conserva un objeto anterior si la compilación falla.

TDD:6 PASS/2 FAIL→8 PASS. Los fallos fueron literal todavía rechazado y falta
 de diagnóstico de las vistas AST inconsistentes. Tres regresiones nuevas cubren
ABI/llamadas ordenadas, formas no soportadas antes de cualquier IR y divergencia
commands/statements. Los cinco tests previos conservan programa vacío ejecutado,
rechazos y preservación de objeto. El negativo antiguo de mensaje se cambia a
*ESCAPE, porque la forma literal informativa ahora está implementada.

## Consumidor real reproducible

[Runner](../../scripts/dev/validate_llvm_literal_candidate.py), sin dependencias
Python adicionales: requiere dos compiladores ya calificados, el archive real
canónico libl400.a y un directorio de evidencia **nuevo**. No fabrica librerías
ni publica catálogo. Ejemplo con rutas seleccionadas por el operador:

```sh
python3 scripts/dev/validate_llvm_literal_candidate.py \
  --llvm-compiler "$LLVM_COMPILER" --c-compiler "$C_COMPILER" \
  --runtime-library "$QUALIFIED_LIBL400_A" --evidence "$NEW_EVIDENCE_DIR"
```

Tres ELF privados se enlazan/ejecutan: mensajes LLVM, mensajes C y vacío LLVM.
Se verifica SHA del archive antes/después, ELF, ausencia de etiquetas de objetos,
exit0 y stderr vacío. Mensajes FIRST, vacío, UTF-8 con comillas/apóstrofo/backslash
y FIRST repetido llegan completos y en orden a la ABI real, sin mocks.

Los mensajes del programa coinciden byte por byte. **El stdout completo difiere**:
C ya imprime su banner de compilación con el path fuente antes de esos mensajes;
el runner comprueba ese prefijo exacto por separado. LLVM conserva el vacío sin
salida y no añade ese banner. No se oculta una divergencia filtrando líneas
arbitrarias. Doce casos CLI negativos comprueban ausencia de salida publicada y
residuos temporales: CALL, escape, inquiry, MSGF/MSGID, TOMSGQ, variable, IF,
MSG duplicado, MSGTYPE duplicado, posicional, NUL y módulo.

El C comparado es el binario previamente calificado y preservado por SHA; su
implementación no cambia en esta tanda. Un intento innecesario de reconstruirlo
agotó el espacio y **no** se declara PASS. El consumidor sí usa el C conservado.

## Herramientas, límites de recursos y comprobaciones

Se eliminaron exactamente dos salidas antiguas cuyo contenido coincidía con el
inventario: c2a858a634bd6990.a y06410421f07db55d.a. df recuperó1.068.965.888 bytes.
Fuentes versionadas,58 ejecutables/archives actuales y11 bundles conservaron sus
hashes inmediatamente después. No se amplió esa limpieza.

source_tools y la fase roja LLVM reconstruyeron variantes adicionales. El
intento C terminó por ENOSPC; el volumen de trabajo quedó sin espacio disponible.
No había compilaciones activas al verificarlo. No se borraron otros artifacts,
SDK/archives oficiales, caché offline o backups para continuar.

Para terminar la calificación se usaron salidas transitorias en tmpfs con las
dependencias ya construidas: `cargo rustc --profile test -- -o <temporal>`
selecciona el harness, sin añadir --test otra vez; rustc adapta el nombre cuando
hay múltiples tipos de salida. Se ejecutó el binario real resultante, no la ruta
antigua que Cargo podría anunciar. El CLI LLVM se produjo igual en dev. Los logs
conservan los errores de preparación (flag --test duplicado/nombre adaptado).
No se falseó un resultado de Cargo test ni se reconstruyeron las dependencias
en tmpfs. Las salidas temporales no se consideran un backup durable.

Clippy-driver1.99.1 estricto sobre la unidad LLVM en modo test y binario PASS,
reproduciendo los argumentos reales de Cargo con dependencias calificadas y
el entorno derivado del manifest. Metadata/logs se escribieron en tmpfs. No se
informa un nuevo Cargo Clippy all-targets PASS. Rustfmt/diff-check PASS y13 locks
byte-idénticos. No se cambiaron manifest/pins, controles, permisos o servicios.

El código probado se guarda y publica desde checkout temporal del mismo Cloud
sobre la base legítima a6efff9; original y11 bundles permanecen. El checkout
original conserva HEAD a6efff9 y el mismo codegen modificado hasta recuperar
capacidad y poder sincronizarlo. No afirmar comparación original/remoto0/0.
La copia incremental y el recibo final temporales requieren preservación durable
posterior; la publicación Git proporciona el commit recuperable por el remoto.

## Continuación y rollback

Sólo quedó calificado este perfil literal informativo. Control/valores/módulos/
CALL y demás lowering, ABI23, Db2, contratos IBM incompletos, integración durable17,
recuperación/PTF e instalación/aceptación conservan sus pendientes del
[mapa preliminar](preliminary-reconciliation-20261029.md).
Antes de compilar más, recuperar capacidad con otra decisión específica; no
reutilizar la autorización de esos dos archivos para limpiar otros outputs.
El rollback funcional es revert de5e233df, manteniendo guards y ABI22. Runner y
recibos son commits separables. PR17 sigue draft; no merge, retarget ni deploy.
