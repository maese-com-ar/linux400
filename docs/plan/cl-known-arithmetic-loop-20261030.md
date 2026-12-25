# Aritmética y DOWHILE conocidos en CLJOB1 — 30/10/2026

El plan R04/R08/R09 incluye expresiones y bucles CL. Este conjunto permite
preparar secuencias repetidas sobre valores locales conocidos, conservando
Host, Job/Session y formato CLJOB1 existentes.

```cl
PGM
DCL VAR(&I) TYPE(*INT)
DOWHILE COND(&I LT 3)
SNDPGMMSG MSG('iteracion')
CHGVAR VAR(&I) VALUE(&I + 1)
ENDDO
IF COND(&I EQ 3) THEN(RETURN)
ENDPGM
```

## Aritmética entera cerrada

CHGVAR VALUE admite +, -, *, signos unarios y paréntesis con operandos enteros
literales o INT locales conocidos. Multiplicación precede a suma/resta; éstas
se asocian de izquierda a derecha. Se mantienen copias por valor y la restricción
de no estrechar variables4→2. Operadores separados, como `&I + 1`, y literales
con signo, como `-4`, pertenecen al subconjunto explícito.

Cada operando e intermedio debe caber en firmado32 bits y el resultado en el
ancho2/4 declarado del destino. El límite de intermedios es una guarda local,
no una afirmación de la aritmética decimal general de IBM. Se rechazan también
expresiones cuyo resultado final cabría pero exceden ese límite intermedio.
No hay wrap, división, potencia, redondeo, conversión fraccional o CPF inventado.
Hasta las expresiones no seleccionadas y posteriores a RETURN se validan.
Cada expresión tiene256 unidades y32 niveles de grupos/signos como máximo.

Fuentes primarias: [operadores CL](https://www.ibm.com/docs/en/i/7.6.0?topic=commands-operators-in-expressions),
[expresiones CL](https://www.ibm.com/docs/en/i/7.4.0?topic=elements-expressions-in-cl-commands)
y [CHGVAR](https://www.ibm.com/docs/en/i/7.6.0?topic=c-change-variable).
Se consultó texto indexado oficial; sólo se implementa la aritmética exacta
limitada anterior, no todos los operadores/conversiones documentados.

## DOWHILE de estado conocido

DOWHILE COND(...) prueba la condición antes de cada visita al cuerpo cerrado por
ENDDO. El cuerpo puede contener los comandos/grupos ya soportados, asignaciones
e IF/ELSE; los cambios locales seleccionados alimentan la siguiente prueba.
Se permiten bucles anidados y DOWHILE como comando THEN/ELSE. El ámbito de
asociación IF/ELSE sigue siendo propio de cada secuencia.

[IBM DOWHILE](https://www.ibm.com/docs/en/i/7.6.0?topic=procedure-dowhile-command-in-cl-program)
documenta pretest y retorno al control desde ENDDO. Si inicialmente es falso,
se valida el cuerpo una vez sin operaciones ni cambios locales. Un bucle dentro
de una rama inactiva se valida una vez aunque su condición sea verdadera.
RETURN seleccionado termina el plan y evita otra iteración; el resto de la
fuente sigue sujeto a validación. Errores de Host se propagan intactos; tres
iteraciones SQL explícitas son tres operaciones, no replay tras un fallo.

La preparación repite sólo sobre valores locales conocidos y conserva una
secuencia acotada. Cada visita al cuerpo, ENDDO y reevaluación de condición
consume el presupuesto128 existente. Bucles sin cota o que exceden ese
presupuesto fallan antes de construir/publicar el artefacto o llamar al Host.
No se amplió la guarda para acomodarlos. Profundidad conjunta DO/DOWHILE16.
Inputs de SQL/job, parámetros externos, bucles dinámicos generales, DOFOR,
DOUNTIL, LEAVE/ITERATE y MONMSG dinámico permanecen rechazados.

## Evidencia e inventario

[Recibo y capacidades separadas](cl-known-arithmetic-loop-20261030.json).
TDD: cinco fallos iniciales de aritmética y seis de bucles. Etapa aritmética62
Rust PASS; final **71 Rust aislados PASS**,67 plan y4 gramática,17 pruebas nuevas.
Los71 incluyen62 y54 previos, no se suman como pruebas distintas. Clippy
-Dwarnings de ambos módulos, formato y diff-check PASS.

Pruebas de precedencia, signos/grupos, límites/overflow, tipos y operandos no
ocultos; cero/tres iteraciones, bucles anidados, selección THEN/ELSE, RETURN,
contexto prestado y errores SQL sin replay; sintaxis inválida, profundidad,
validación de cuerpos inactivos y presupuesto42/43 iteraciones en un caso mínimo.

Perfil directo rustc1.99.1 opt0/debug0, sólo módulos reales de gramática/plan,
sin nuevo núcleo/daemon. Mismo ejecutable/metadata reutilizados, sin copias de
binarios/SDK o dependencias. Cada build focal tuvo preflight global4,5GiB,
tope4MiB y piso final5GiB; pico muestreado1.703.936B.693 hashes protegidos
intactos; guardas monolítica5,5GiB y PG5,625GiB sin cambios.

**Daemon real calificado:4d2e18e, aún sin IF/ELSE/lógica/DO/INT/aritmética/bucles.**
Sólo publicación CLJOB1 base, RUNSQL/SNDPGMMSG literales y RETURN tienen su
calificación histórica en ese daemon. No hubo Cargo global/raíz/release,
CI, nueva tanda PG, poda o permisos. G06 permanece parcial/cerrado y la receta
futura anterior conserva pins de fuente obsoletos.

## Calificación mínima propuesta, sin ejecutar

Primero debe caber la guarda monolítica5,5GiB; no se baja ni se pide una poda
sin seguridad acreditada. Un único conjunto candidato para todo el HEAD actual
permitiría compilar núcleo, tests y runtime una sola vez con el grafo privado
calificado existente, sin reconstruir dependencias/SDK ni crear bundles.

Se preservan4d2 y los693 originales. Los nuevos productos irían a un único
conjunto acotado de staging (biblioteca/runtime/tests/metadata), que no se duplica
por cada bloque. Presupuesto acumulado512MiB y piso final5GiB, detención ante
crecimiento/deadline. La evidencia previa de388,9MB de pico es una referencia,
no garantía del nuevo código. Si falla, se conserva el único candidato y se
inspecciona antes de repetir; no hay promoción ni retiro automático.

Luego hacen falta regresión core/consumidores y fixture del daemon real sin DB
que publique/llame programas de IF, asignaciones y bucle, verifique salida/RETURN,
reemplazo inválido/OBJID y rechazo SQL sin adaptador. El runner existente debe
recibir esos casos; todavía no se afirma que los ejecute. Sólo tras PASS se
puede considerar calificado el runtime y preparar otra propuesta G06 con nuevos
pins y aprobación. El perfil privado no cierra el Cargo global/RPG pendiente.

La propuesta exacta queda en evidencia privada. No se ejecutó. El diagnóstico
de capacidad permanece cerrado y el preliminar sigue abierto: faltan aceptación
runtime/PG integrada, semántica de lenguajes restante y gates instalados/globales
del [mapa vigente](preliminary-reconciliation-20261029.md). No se reatribuyen
pruebas históricas ni se agrega Db2 por notas antiguas; este frente usa PostgreSQL.
