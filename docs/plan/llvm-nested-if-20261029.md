# LLVM22: anidación inline de IF enteros conocidos — 29/10/2026

`61ad2332d7cd3556ecfa2e3bcedd4e012be590b5` incorpora anidación inline cerrada según
[D07AK/C](../architecture/D07AK-cl-inline-conditionals.md), tanto en THEN como
en handlers MONMSG. [Recibo](llvm-nested-if-20261029.json).

144 Rust actuales PASS: 94 C/frontend y50 LLVM, cinco nuevas. Ocho Python del
oráculo, Cargo Clippy all-targets estricto, rustfmt focalizado y diff-check PASS.
No nueva suite global, CI remota ni aceptación completa del preliminar.

## Contrato y validación

Se mantienen los enteros literales con signo/hasta15 dígitos,18 alias y efectos
cerrados de SNDPGMMSG informativo/CHGVAR/RETURN. Un THEN puede contener otro IF
con el mismo contrato. El planner pliega sólo predicados conocidos, conserva
valores en orden léxico y vincula cada descendiente prestado a su propietario
exacto; dos árboles iguales evalúan los valores actuales, no resultados cacheados.

Respeta el límite de32 niveles embebidos del parser compartido, incluido el
comando final: hasta32 IF desde la sentencia principal,31 dentro de MONMSG EXEC.
El nivel siguiente se rechaza. No cambia parser/gramática/AST público. El gate
antiguo de anidación sólo admite programas que superan el planner cerrado completo.
No habilita variables/CHAR/decimales/exponentes/composición en COND, almacenamiento
observable, inputs/status dinámicos, bloques/ELSE/bucles, módulos/CALL u otra ABI.

Valida el inventario descendiente completo, ambas vistas, parámetros y comandos,
aun en ramas falsas o no alcanzadas. Un IF raíz construido directamente como
Statement::Command se rechaza: debe conservar la vista estructurada del parser.
Ese test adicional reprodujo una omisión antes de corregirla, sin afectar las
entradas CLI normales que ya construyen el árbol completo. No hay unsafe ni una
exención para descartar silenciosamente comandos ocultos.

MONMSG conserva primer matching, limpieza previa y propagación única. Un error
anterior no alcanza IF; un handler fallido no cae en otro monitor. RETURN desde
un THEN profundo termina el PGM completo. Los bloques y estados dinámicos siguen
siendo trabajo pendiente, no cubierto por este plegado constante.

## TDD y consumidores actuales

Primer TDD:1 PASS/2 FAIL en selección, transferencias y límite. La primera suite
completa dio143 PASS; la revisión añadió el caso de AST IF raíz sin descendientes:
0 PASS/1 FAIL. Tras cerrarlo,144 PASS/0 FAIL. El quinto test conserva asignaciones
por referencia de valores actuales entre árboles idénticos.

[N01/N02](../../cl_compiler/clc/tests/fixtures/nested-if/cases.json) compactan
selección falsa sin overflow, asignaciones, profundidad32, retorno desde handler
de profundidad31 y handler anidado que falla. Dos C preparados, luego reejecutados
por identidad, y dos LLVM nuevos: cuatro ejecuciones de calificación, dos exit0
y dos exit1 esperados; diez rechazos CLI. Se verifican profundidad excesiva,
predicado variable/decimal, CALL/escape oculto, RETURN inválido, bloque y módulo,
así como preservación del output existente. Los rechazos históricos de IF anidado
migran a positivos; se mantienen negativos para condiciones compuestas anidadas.

Regresiones handler/IF/RETURN/CPF/literal: conjunto actual39 ejecuciones nativas,
27 exit0/doce exit1 esperados,71 rechazos y19 replays C. La preparación inicial
no se suma como casos distintos. Runtime y compilador C reales; no catálogo,
CALL instalado, RPC nuevo, aceptación humana, SEU/debugger o carga BPF.
El [driver](../../scripts/dev/validate_llvm_literal_candidate.py) agrega `--suite nested`
y conserva ruta CLI estable, verificación por identidad y ELF privados sin DWARF.
No se reintentaron fuentes IBM403; el contrato operativo calificado es el C existente.

## Recursos y límite de continuación

Mismo Rust1.99.1/SDK22.1.8/perfil LLVM/dev, locked/offline/un job/sin incremental.
Inicio5,012,459,520 bytes, pico muestreado1,320,538,112,
mínimo/final del supervisor3,691,921,408. Sesión cerrada sin stops,
rebuild de dependencia, nueva poda o copia adicional del CLI por checkpoint.
Los13 locks,20 bundles previos, seis dependencias, C/runtime/guards y401 nodos
build/tests/Clippy conservan hash. Reserva2GiB, stop3GiB, techo1,5GiB y mínimo
inicial4,5GiB intactos. Recibos/ELF quedan persistidos.

El siguiente bloque no se lanzó: disponible al preflight3,691,827,200 bytes,
frente al mínimo inicial4,831,838,208; faltan1,140,011,008
para ese umbral. Sólo quedan470,601,728 antes del stop. Repetir
los consumidores actuales y calificar otro bloque requeriría aproximadamente23
ELF nuevos de63MB más150MB de margen CLI/tests:1.599.000.000 bytes. La proyección
quedaría en2,092,827,200, por debajo incluso de la reserva2GiB.
Es un presupuesto pendiente, no una compilación fallida ni permiso de poda futura.
No bajar guards ni recuperar espacio borrando evidencias sin autorización específica.

## Diseño siguiente, no implementado ni probado

Para IF THEN(DO)/ELSE cerrado: validar primero el raw IF padre y ambos inventarios
de ramas; el parser omite ELSE/ENDDO como Commands. Elegir sólo la rama conocida,
pero prevalidar ambas. Respetar alcance de monitores internos/programa y el salto
al monitor adyacente exterior que omite el resto del compuesto. TDD pendiente:
true/false/ELSE, CPF dentro de bloque con monitor externo/interno, RETURN total,
handler fallido sin reintento y CALL en rama no elegida preservando objeto.
La fuente C actual generate_statement/generate_statements aporta ese contrato.
No hay implementación o PASS nuevo de este diseño mientras falte capacidad.

El [preliminar](preliminary-reconciliation-20261029.md) y LLVM general siguen abiertos,
con LLVM23, Db2/durable17 y aceptación instalada pendientes. PR17 draft, cuerpo y
permanentes intactos; sin merge/deploy. Rollback funcional: revertir `61ad233`;
recibo/documentación son un commit separado. El bloque previo de handlers queda
recuperable por `da99c0c` y su propio bundle.
