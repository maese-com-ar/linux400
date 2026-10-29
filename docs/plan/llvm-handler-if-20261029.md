# LLVM22: handler MONMSG con IF entero conocido — 29/10/2026

`da99c0cc163d00c75b0f28c2d218b1e7e0b71825` extiende el [IF cerrado](llvm-closed-if-20261029.md)
al handler `MONMSG EXEC(IF COND(...) THEN(command))`, según el contrato
[D07AK/C existente](../architecture/D07AK-cl-inline-conditionals.md).
[Recibo](llvm-handler-if-20261029.json).

139 Rust actuales PASS: 94 C/frontend y45 LLVM, cuatro nuevos. TDD2 PASS/2 FAIL
antes del cambio; suite completa posterior139 PASS/0 FAIL. Ocho Python del
oráculo, Cargo Clippy all-targets estricto, formato y diff-check PASS.
No nueva regresión global ni CI remota PASS.

## Comportamiento acotado

Conserva predicados de enteros literales de hasta15 dígitos y THEN simple
SNDPGMMSG/CHGVAR/RETURN. El primer monitor coincidente limpia el CPF antes de
su handler. Si IF es falso, no ejecuta THEN y continúa; no busca otro monitor.
Si THEN falla, propaga una sola vez sin retry/fallthrough. THEN(RETURN) termina
el PGM completo, también cuando el monitor de programa maneja un DCL fallido.

El preflight comprueba EXEC IF, descendiente THEN, MONMSG y ambas vistas del AST
antes de IR/objeto. Vincula el THEN prestado validado con su EXEC concreto por
identidad, evitando temporales propietarios o selección ambigua entre handlers
iguales. No se introduce unsafe, parser alternativo, conversión dinámica o nueva
ABI. Un handler no alcanzado o THEN falso sigue validando sus efectos y parámetros.
No se reintentaron páginas IBM403; la fuente operativa y el oráculo son el C real.

Anidación, bloques/ELSE/bucles, predicados variables/CHAR/decimales/compuestos,
inputs/status dinámicos y módulos/CALL permanecen excluidos. No es un dispatcher
general de CPF ni el cierre de F07/R09 o del preliminar.

## Pruebas nativas y retención

[H01–H04](../../cl_compiler/clc/tests/fixtures/handler-if/cases.json) cubren falso sin
fallthrough, retorno desde monitor de programa, reparación de valor y handler
fallido sin segundo intento. Cuatro oráculos C preparados y reejecutados por
identidad; ocho ejecuciones de calificación, seis exit0/dos exit1 esperados y
ocho rechazos CLI. El antiguo rechazo handler-if migra a esta cobertura positiva;
el reemplazo negativo mantiene excluida una condición compuesta.

Regresiones IF/RETURN/CPF/literal con el mismo CLI: total de esta tanda35 ejecuciones
nativas,25 exit0/diez exit1 esperados,61 rechazos CLI y17 replays C. La preparación
C no se suma como casos distintos. No catálogo, CALL instalado, RPC ni aceptación
humana/SEU/debugger. El [driver](../../scripts/dev/validate_llvm_literal_candidate.py)
incorpora `--suite handler`; mantiene CLI estable, oráculos por identidad y ELF
privados sin DWARF, sin duplicar otra copia del CLI por checkpoint.

Supervisor: inicio6,334,308,352 bytes, pico muestreado
1,320,378,368, mínimo/final5,013,929,984 bytes.
Mínimo inicial4,5GiB, crecimiento máximo1,5GiB, reserva2GiB y stop3GiB preservados;
sesión cerrada sin stops, rebuild de dependencia o poda. Mismo Rust1.99.1,
SDK22.1.8 y perfil LLVM/dev. Los13 locks,19 bundles previos, seis dependencias,
C/runtime/guards y401 nodos build/tests/Clippy conservan hash. Recibos/ELF persistidos.

## Continuación

El [plan completo](preliminary-reconciliation-20261029.md) sigue abierto.
Siguiente bloque con contrato C: anidación inline cerrada, respetando el límite
existente del parser, inventario descendiente y propagación. Requiere TDD y
presupuesto nuevo; no extrapolar a IF de bloque o estado dinámico.
Conservar la excepción LLVM23, Db2/durable17 y aceptación instalada pendientes.
Publicación sólo WIP/PR17 draft, cuerpo/permanentes intactos; sin merge/deploy.
Rollback funcional: revertir `da99c0c`; recibo/documentación separados.
