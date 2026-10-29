# LLVM22: RETURN del PGM cerrado — 29/10/2026

`36502194de82e075d722341d9dd921af1bc03bdc` incorpora el siguiente bloque F07/F11: `RETURN` sin operandos,
tanto directo como en `MONMSG EXEC(RETURN)`, dentro del programa CHAR cerrado.
[Recibo verificable](llvm-closed-return-20261029.json).

129 Rust actuales PASS: 94 C/frontend y 35 LLVM, cinco tests nuevos.
TDD 32 PASS/3 FAIL→129 PASS; ocho Python del oráculo, Cargo Clippy all-targets
con `-D warnings`, rustfmt focalizado y diff-check PASS. No se repitió la suite
global ni se atribuye CI remota PASS.

## Contrato y límites

Sigue [D07AI y el backend C](../architecture/D07AI-cl-return.md): RETURN termina
la función del PGM mediante `l400_finish_program`. Un handler limpia primero el
CPF y termina todo el PGM. Un fallo previo no manejado detiene la evaluación;
no alcanza ni borra status mediante un RETURN posterior. El planner distingue
continuación, fallo y retorno, sin confundir éxito de handler con fin de programa.

El preflight sigue validando ambas vistas y todo el AST, incluso fuente y handlers
no alcanzados después de RETURN. No acepta operandos/RTNVAL/VALUE, CALL, módulos,
IF/bucles/LEAVE/ITERATE/GOTO, inputs, tipos no CHAR, expresiones o status dinámico.
Las formas excluidas fallan antes de IR/objeto y conservan output existente.
No se habilita ABI de valores ni se declara control CL general completo.

La referencia primaria IBM sobre [RETURN y el paso de control](https://www.ibm.com/docs/en/i/7.4.0?topic=procedure-using-return-command-pass-control)
corrobora el propósito básico en su índice. La página completa devolvió 403;
no se reintentó ni se atribuyen a ella detalles no leídos. El contrato acotado
implementado y probado es el C existente de Linux/400, no toda la semántica IBM i.

## Calificación nativa y regresiones

[Cuatro fuentes y expectativas](../../cl_compiler/clc/tests/fixtures/closed-return/cases.json)
cubren retorno directo, handler de comando, handler de programa y fallo anterior
no manejado. Se prepararon cuatro oráculos C, luego reejecutados por identidad
sin recompilar; cuatro ELF LLVM nuevos: ocho ejecuciones frescas, seis exit0 y
dos exit1 esperados. Se verificaron ocho rechazos CLI: operandos, RTNVAL, handler
inválido, CALL/handler excluidos tras RETURN, IF, módulo y output existente.

Regresión CPF/MONMSG: ocho ejecuciones, cuatro exit0/cuatro exit1 esperados,
seis rechazos y cuatro C reutilizados. Regresión literal/CHAR: tres ejecuciones
exit0, 29 rechazos y un C reutilizado. En conjunto19 ejecuciones de calificación
actual y nueve replays C; la preparación C inicial se registra aparte y no se
suma como casos distintos. stdout y exits se comparan con el runtime real.
No hay catálogo, CALL instalado, RPC nuevo ni aceptación humana/SEU/debugger.

Se reutilizan [ruta CLI estable](../../scripts/dev/build_llvm_candidate.py),
[driver](../../scripts/dev/validate_llvm_literal_candidate.py) `--suite return`
y oráculos con fuente/compilador/runtime/receta/ELF por hash. Los fixtures privados
siguen sin DWARF, tal como se calificó en el [bloque anterior](llvm-cpf-monmsg-retention-20261029.md).
Los recibos y ELF quedan persistidos; el JSON público conserva hashes de evidencia.

## Recursos, preservación y continuación

Mismo Rust 1.99.1/SDK 22.1.8/perfil LLVM/dev, locked/offline, un job y sin incremental.
Inicio8,224,030,720 bytes; pico muestreado817,520,640;
mínimo/final del supervisor 7,406,510,080 bytes. Mínimo inicial 4,5 GiB,
techo de crecimiento 1,5 GiB, reserva 2 GiB y stop anticipado 3 GiB preservados. Sesión
cerrada sin stops de capacidad ni rebuild de dependencias. Cero archivos podados.
Los 13 locks, 17 bundles previos, seis dependencias calificadas, C/runtime y guards
conservan hash. Los 401 nodos build/tests/Clippy permanecen con metadata idéntica;
Clippy sólo volvió a comprobar clc. El CLI estable pesa126,568,984 bytes;
no se conserva otra copia CLI por este checkpoint ni se usa /tmp para fixtures.

El [plan preliminar](preliminary-reconciliation-20261029.md) sigue abierto.
Siguiente bloque requiere contrato y presupuesto propios para más control o
expresiones; estado/inputs dinámicos, ABI módulos/CALL/matcher general, LLVM23,
Db2/durable17 y aceptación instalada permanecen pendientes. No se amplía ninguna
limpieza, gate o permiso. Publicación sólo WIP/PR17 draft; cuerpo y ramas
permanentes intactos, sin merge/deploy. Rollback funcional: revertir `3650219`;
el recibo/documentación se mantiene como evidencia histórica separada.
