# LLVM22: IF inline con predicado entero cerrado — 29/10/2026

`4e6eb331818e818b11519248d30ff6cd2bf52b32` avanza F07/R09 mediante `IF COND(...) THEN(command)` con
comparación entre enteros literales conocidos. [Recibo](llvm-closed-if-20261029.json).
135 Rust actuales PASS: 94 C/frontend y 41 LLVM, seis tests nuevos. Ocho Python
del oráculo, Cargo Clippy all-targets `-D warnings`, rustfmt focalizado y diff-check
PASS. No se repitió la suite global ni se declara CI remota PASS.

## Contrato y frontera

Sigue el [IF inline C existente](../architecture/D07AK-cl-inline-conditionals.md):
se ejecuta THEN una vez si la condición es verdadera y no existe un error previo.
El índice oficial IBM de [IF](https://www.ibm.com/docs/en/i/7.5.0?topic=i-if) y de
[expresiones relacionales CL](https://www.ibm.com/docs/en/i/7.5.0?topic=commands-relational-expressions)
confirma la selección condicional y el uso de operandos numéricos. Ambas páginas
completas devolvieron 403; no se reintentaron ni se atribuyen detalles no leídos.
La paridad efectiva se acredita contra el compilador C y runtime reales existentes.

El candidato acepta únicamente enteros decimales literales con signo opcional y
hasta 15 dígitos, incluidos ceros iniciales. Compara exactamente sin floats los
seis operadores EQ/NE/GT/LT/GE/LE y sus 18 alias existentes. El techo 15 es la frontera
de admisión de este incremento, no un límite general nuevo para C o IBM i.
No cambia la gramática/tokenizador ni convierte texto/variables a número.

THEN admite las formas cerradas existentes de SNDPGMMSG informativo, CHGVAR o
RETURN sin operandos. Se pliega el predicado conocido y se emiten sólo efectos
de la ruta elegida; no se presenta como CFG o almacenamiento dinámico general.
RETURN termina el PGM completo. Un error CHAR en THEN conserva destino, pasa al
MONMSG adyacente/programa o propaga; un fallo anterior no alcanza IF ni se borra.
Una rama falsa no ejecuta asignaciones ni crea errores runtime por capacidad.

Antes de IR/objeto se comprueban ambas vistas, condición, child/raw IF y parámetros,
todo el inventario y código no alcanzado. Un CALL oculto en THEN falso sigue
rechazado. El gate numérico sólo admite un programa que supera el planner cerrado
completo; no existe una exención general por contener IF. Inputs/status dinámicos,
variables/CHAR/decimales/exponentes en COND, composición, bloques/ELSE/anidación,
handlers IF, bucles, módulos/CALL y tipos no CHAR siguen excluidos.

## TDD y consumidores

TDD 3 PASS/3 FAIL: comparaciones, selección de asignaciones y transferencias fallaban
antes del cambio; rechazos y consistencia ya pasaban. La primera regresión completa
dio 134 PASS/1 FAIL y detectó el viejo gate numérico en la ruta Compiler; se restringió
la admisión mediante validación completa y la segunda dio 135 PASS/0 FAIL.

[Fuentes y expectativas I01–I04](../../cl_compiler/clc/tests/fixtures/closed-if/cases.json)
cubren los 18 alias verdaderos y falsos, signos/ceros, extremos de 15 dígitos,
THEN RETURN, asignación falsa sin efecto, capacidad fallida manejada y error previo
no manejado. Cuatro oráculos C preparados y después reejecutados por identidad;
cuatro ELF LLVM nuevos. Ocho ejecuciones de calificación: seis exit0 y dos exit1
esperados; diez rechazos CLI, incluidos output existente y módulo.

Regresiones con el mismo CLI: RETURN ocho ejecuciones (seis 0/dos 1 esperado) y ocho rechazos;
CPF/MONMSG ocho (cuatro 0/cuatro 1 esperado) y seis rechazos; literal/CHAR tres exit0 y 29 rechazos.
En conjunto 27 ejecuciones de calificación, 53 rechazos y 13 replays C sin recompilar.
La preparación inicial de cuatro C no se suma como casos distintos. Un primer
intento del catálogo se detuvo por la clave messages/user_messages antes de compilar;
se corrigió la expectativa y se preparó en otro directorio, conservando el fallo.

Tres rechazos históricos (IF simple, IF que lee CHAR y THEN RETURN) migran a
cobertura positiva; sus reemplazos negativos verifican bloque, predicado variable
y condición compuesta respectivamente. No se oculta el cambio de admisión.
Los demás rechazos y hashes de los oráculos previos se mantienen. No catálogo,
CALL instalado, RPC nuevo, aceptación humana ni prueba de debugger/DWARF.

## Construcción y capacidad

Mismo perfil LLVM/dev, Rust 1.99.1 y SDK 22.1.8, locked/offline/un job/sin incremental.
[Ruta CLI estable](../../scripts/dev/build_llvm_candidate.py),
[consumidor](../../scripts/dev/validate_llvm_literal_candidate.py) `--suite if`,
oráculos por identidad y fixtures privados sin DWARF reutilizan el bloque previo.
No nueva copia CLI por checkpoint, dependencia recompilada, poda o fixture en/tmp.

Supervisor: inicio7,405,023,232 bytes; pico muestreado
1,069,187,072; mínimo/final6,335,836,160 bytes.
Mínimo inicial 4,5 GiB, techo 1,5 GiB, reserva 2 GiB y stop 3 GiB preservados, sin stops;
sesión cerrada. Los 13 locks, 18 bundles previos, seis dependencias calificadas,
C/runtime/guards y 401 nodos build/tests/Clippy conservan hash. CLI estable:
126,596,744 bytes, SHA256 `b33fbf3b1891e58d3181044dce005a2eea7bac503d374c6864876aaae0b7c741`. Recibos/ELF persistidos.

El [plan preliminar](preliminary-reconciliation-20261029.md) continúa abierto.
Próximo control acotado posible: IF entero conocido dentro de MONMSG EXEC o bloques
cerrados, primero contrato/TDD/preflight de sus árboles y presupuesto propios.
No habilitar variables/estado dinámico, módulos, LLVM23, Db2/durable17 ni aceptación
instalada por extrapolación. PR17 draft, cuerpo/permanentes intactos, sin merge/deploy.
Rollback funcional: revertir `4e6eb33`; documentación/recibo son un commit separado.
