# LLVM22: IF de bloque y ELSE conocidos — 29/10/2026

`85b111c95ca58c37129b7c4c54aa89bfadac4c3c` incorpora el siguiente bloque de
[D07AK/C](../architecture/D07AK-cl-inline-conditionals.md), diseñado en el
[cierre anterior](llvm-nested-if-20261029.md). [Recibo](llvm-block-else-20261029.json).
Es un subconjunto cerrado: enteros literales de hasta15 dígitos y18 alias,
CHAR/CHGVAR/SNDPGMMSG informativo/RETURN y CPF0006 conocidos. No condiciones
variables, CHAR/decimales/composición, inputs/status dinámicos, bucles, CALL,
módulos ni LLVM general. El contrato operativo es el generador C existente;
no se reintentaron endpoints IBM denegados ni se inventó otra semántica.

## Selección, monitores y validación

THEN(DO)/ELSE admite secuencias y otros IF de bloque dentro de32 niveles
estructurados; el nivel33 falla antes de emitir. Es un límite nuevo del planner
LLVM, no un cambio del parser ni del límite32 inline. El parser sigue omitiendo
ELSE/ENDDO del inventario Commands: el AST estructurado define las fronteras,
como en C. Se comprueban el IF raw padre, condición, parámetros y ambos
inventarios completos y ordenados. El inventario plano no pretende acreditar
independientemente la partición entre ramas. Se prevalidan también las ramas
no elegidas; CALL u operandos ocultos no sustituyen un output previo.

El planner evalúa sólo la rama conocida y conserva valores léxicos. MONMSG
adyacente al compuesto intercepta su fallo, omite los efectos restantes del
compuesto y aplica primer matching/fallback según C. Sin monitor exterior,
los hijos conservan los monitores de programa. Un handler fallido no se
reintenta al salir de cada bloque ni cae al siguiente monitor. RETURN desde
cualquier rama termina el PGM completo, conservando el CPF no manejado.

## TDD y calificación actual

151 Rust PASS:94 C/frontend y57 LLVM, siete nuevos. Primer red corregido:
1 PASS/4 FAIL; el intento previo conservado incluía un fixture negativo que
el parser ya rechazaba, corregido sin relajar ese parser. Revisión posterior
añadió un red0 PASS/1 FAIL para el reintento indebido del handler de programa:
se emitían tres setters de CPF donde correspondían dos. Corregido y repetida
la suite completa. Clippy all-targets estricto y formato focalizado PASS.

[B01/B02](../../cl_compiler/clc/tests/fixtures/block-else/cases.json) verifican
selección/ELSE, asignaciones, capacidad, monitores internos y del compuesto,
handler fallido y RETURN. Dos oráculos C reales preparados una vez y después
reproducidos por identidad; dos LLVM recién compilados/ejecutados. Cuatro
ejecuciones de calificación, ocho rechazos CLI. Regresión conjunta de las siete
suites:43 ejecuciones nativas,29 exit0 y14 exit1 esperados;79 rechazos y21
replays C. La preparación inicial C no se suma como casos nuevos. No catálogo,
CALL instalado, nueva suite global, CI remota o aceptación del preliminar.

Ocho tests Python del oráculo y nueve nuevos de retención PASS. El driver admite
un índice explícito de copias canónicas: compila y ejecuta de nuevo cada LLVM,
registra compilador/fuente/stdout/exit y luego comprueba bytes/hash/tamaño/modo,
propietario, identidad y enlace único de ambos archivos. Sólo puede retirar el
duplicado recién generado bajo su directorio fixtures nuevo. Conserva journal
fsync antes/después, copia canónica y evidencias; no crea hardlinks, cambia
cachés anteriores o utiliza el resultado anterior en lugar de ejecutar el nuevo.
Los negativos Python preservan archivos ante corrupción, escapes, symlinks,
hardlinks, modo alterado o ausencia de ejecución; los ELF sintéticos no se ejecutan.

En esta tanda21 duplicados de trabajo recién generados se retiraron después de
la comprobación, evitando retener1.256.119.128 bytes lógicos. Se conserva el
nuevo LLVM distinto y los dos nuevos C; ninguna evidencia histórica adicional
fue podada. La ruta CLI mutable estable se recompila sin duplicarla por checkpoint.

## Capacidad y recuperación

La limpieza previa aprobada retiró exactamente50 ELF históricos del manifiesto
revalidado: recuperación física medida2.826.465.280 bytes, sin hardlinks.
Las50 copias preservadas mantienen hash/inodo/enlace único. Se verificó uso
observable; la infraestructura opaca no se presenta como inspeccionada. No hay
autorización implícita de podas futuras. Los recibos/restore-map anteriores
conservan cómo copiar los bytes idénticos a un nombre retirado si se necesitara;
el inodo/ctime anterior no se recupera.

Mismo Rust1.99.1/LLVM22.1.8/perfil dev, locked/offline, un job, sin incremental.
Supervisor: inicio6.515.601.408 bytes, mínimo5.973.372.928,
final6.035.759.104 y pico muestreado542.228.480. Incluye la calificación SQL
local concurrente en su medición global del volumen; no atribuir todo ese pico
a LLVM. Reserva2GiB, stop3GiB, techo1,5GiB y mínimo inicial4,5GiB intactos.
No rebuild de dependencia CL. El primer intento SQL detuvo un subgrafo local
no previsto; su posterior calificación acotada se registra por separado.

13 locks,21 bundles previos, seis dependencias CL, C/runtime/guards y401 nodos
de metadata del grafo build/tests/Clippy preservados. Hash de fuentes del CLI
calificado vinculado al commit funcional; fsck independiente PASS. La evidencia
persistente Cloud queda en `llvm-block-else-20261029/` del almacén de recuperación.
Rollback funcional: revertir `85b111c`; los recibos no exigen volver a crear
los duplicados. PR17 sigue draft; no merge/deploy ni cambios del cuerpo del PR.

El preliminar permanece parcial. PostgreSQL activo se valida por su frente
propio; el alcance actual de Db2 no se infiere de notas históricas contradictorias.
LLVM23, tipos/inputs/status dinámicos, registry17, aceptación instalada y
recuperación global siguen fuera de esta calificación.
