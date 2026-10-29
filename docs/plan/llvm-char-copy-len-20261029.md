# LLVM22: copias CHAR conocidas y LEN — 29/10/2026

Este corte de434c7e9 es histórico. [CPF/MONMSG conocido](llvm-cpf-monmsg-retention-20261029.md)
califica el camino runtime de error antes excluido, sin reescribir estas pruebas.

`ef4ad2e` incorpora copias de valores CHAR conocidos en DCL y CHGVAR/VAL.
`434c7e9d0ac4f5d5dd9f2e033397c5b958744856` agrega capacidad LEN explícita y
admite ese descriptor en la entrada de Compiler, conservando su preflight.
Continúan el [perfil cerrado anterior](llvm-literal-assignment-20261029.md).
[Recibo](llvm-char-copy-len-20261029.json).

**120 pruebas Rust actuales PASS**: 94 C/frontend y 26 LLVM, siete nuevas.
Consumidor compacto: tres ELF privados exit0, 29 mensajes de usuario C/LLVM
iguales y 36 rechazos CLI. Cargo Clippy all-targets con `-D warnings`, rustfmt
y diff-check PASS. No se repitió la regresión global ni la aceptación instalada;
estos resultados locales no son CI remota PASS ni cierre del preliminar.

## Contrato y comportamiento

Se usa [D07I](../architecture/D07I-cl-scalar-declarations.md) y el C existente.
Una prueba nativa C previa verificó once mensajes: copia anterior a un DCL
posterior, snapshot independiente de cambios posteriores, autocopia, DCL sin
inicializador que conserva una asignación anterior y LEN por bytes UTF-8.
No se presenta este perfil como semántica completa o default de IBM i.

`VALUE(&ORIGEN)` y `VAL(&ORIGEN)` leen el valor conocido en su posición léxica.
Los símbolos son globales, con texto vacío al entrar. Una copia conserva cada
byte, incluidos espacios y vacío; cambios posteriores del origen no alteran
el texto copiado. No se exponen direcciones ni almacenamiento mutable general.

Para TYPE(*CHAR) explícito, LEN literal de 1 a 2000 expresa capacidad de datos,
sin padding, trim, normalización o truncamiento. Se reutiliza
`declarations::specification` y su capacidad con NUL privado; no se duplica el
parser de LEN. LEN omitido conserva el máximo legacy de 1023 bytes. Un literal
citado de dígitos o con ceros iniciales sigue la regla compartida con C.

Se comprueba el **valor actual contra el destino**, sin exigir que los
descriptores de origen y destino sean iguales: dos bytes de un CHAR(2000)
caben en CHAR(2), mientras que 1024 bytes no caben en un destino legacy.
El consumidor verifica el borde de 2000 bytes y texto multibyte de dos bytes.

Todo se planifica antes de crear IR u objetos. Copias o literales que no caben,
LEN inválido/variable/duplicado, referencias desconocidas, NUL, expresiones y
keywords no soportadas se rechazan. Se preserva el objeto anterior. Overflow
se excluye en compilación: **no se implementa su CPF0006 en ejecución ni MONMSG**.

El rechazo general de descriptores en Compiler permite ahora sólo Legacy/CHAR
hasta el preflight estricto del generador. INT, DEC y LGL siguen rechazados,
con pruebas de preservación de salida. También permanecen fuera inputs, control,
CALL/módulos y mensajes de routing, inquiry o escape. C sigue predeterminado.

## Pruebas, recursos e integridad

TDD de copias: 19 PASS/2 FAIL → 21 LLVM PASS. TDD inicial de LEN: 24 PASS/1 FAIL.
La primera suite integrada detectó el rechazo adicional de LEN en Compiler
(118 PASS/1 FAIL); después de acotarlo y agregar su regresión de tipos no CHAR,
la suite final pasó sus 120 casos, sin ignorados.

El [runner](../../scripts/dev/validate_llvm_literal_candidate.py) conserva las
comparaciones anteriores y agrega copias y LEN. Su modo compacto combina ocho
programas en un par C/LLVM y ejecuta aparte el LLVM vacío; no genera 17 ELF.
Comprueba el banner C existente por separado y compara los mensajes exactos,
no el stdout bruto completo. Los tres ELF y toda la evidencia final son
persistentes. La primera invocación apuntó a un sufijo Cargo inexistente y no
ejecutó el compilador; su log/fuente se conservaron. Se verificó el nombre real
emitido y la ejecución calificada usó otro directorio, sin borrar el intento.

Una sola sesión reutilizó LLVM/dev, Rust1.99.1 y SDK22.1.8, locked/offline,
un job e incremental0. TMPDIR y consumidor se ubicaron en almacenamiento
persistente; `/tmp` conservó su margen limitado previo. El supervisor anterior
se copió byte-idéntico: mínimo inicial 4,5 GiB, crecimiento máximo 1,5 GiB,
reserva 2 GiB, parada adelantada a 3 GiB y aborto de rebuild de dependencia.
La estimación incluyó CLI300 MB, sonda C225 MB, par ELF450 MB, transitorios
250 MB y pruebas/lint100 MB. No es un presupuesto para reconstruir el runtime.

- Inicio disponible: 4.901.875.712 bytes.
- Pico adicional muestreado: 957.161.472 bytes, aproximadamente 913 MiB.
- Mínimo/final de sesión: 3.944.714.240 bytes, aproximadamente 3,67 GiB.
- Sin parada por capacidad, dependencias recompiladas, nueva limpieza o permisos.
- 13 locks, seis artifacts de dependencias, C/runtime y 15 bundles previos
  verificados por hash. Los guards anteriores permanecen intactos.

## Siguiente trabajo revisado, todavía no implementado

El presupuesto cerrado exige 4,5 GiB al iniciar otra sesión; faltan al menos
887.123.968 bytes respecto de su final. No se inicia otro build ni se presume
que el pico de este bloque alcance para runtime/CFG nuevos. No hay autorización
de otra poda. Un presupuesto diferente necesita justificar alcance y pico.

Antes de admitir errores dinámicos/monitores, preparar estos pasos del contrato
existente; esta lista no habilita funcionalidades ni modifica la arquitectura:

1. Sustituir el plan de sólo mensajes constantes por operaciones y caminos de
   estado explícitos. Mantener preflight completo y preservación de artefactos.
2. Implementar y validar almacenamiento/copia con fallo sin mutación y el
   CPF0006 de [D07E](../architecture/D07E-cl-assignment-bounds.md), actualizado
   por D07I. `l400_cl_assign_typed` es un helper **static inline del C generado**,
   no un símbolo que LLVM pueda declarar externo para obtener esa semántica.
3. Contrastar el despacho de MONMSG por comando/programa y error sin monitor
   con `compiler::generate_statements`, `compiler::assignment` y `libl400::ffi`.
   Calificar status/limpieza/finish real, destino previo intacto y supresión de
   efectos posteriores; no inferirlos de una coincidencia de mensajes felices.

Inputs, ramas/bucles, tipos numéricos y ABI de módulos requieren sus propios
contratos/pruebas. [Plan preliminar](preliminary-reconciliation-20261029.md),
LLVM23, Db2, durable17 y aceptación global continúan abiertos.

Rollback por commits: revertir primero `434c7e9`, luego `ef4ad2e` si se desea
retirar también las copias. Documentación/recibo son otro commit. PR17 sigue
draft hacia develop; cuerpo y ramas permanentes conservados, sin merge/deploy.
