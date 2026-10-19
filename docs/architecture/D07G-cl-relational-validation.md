# R04/R09/F07: condiciones CL con operadores explícitos

Continuación: [D07J](D07J-cl-logical-conditions.md) incorpora composición lógica.
*AND sigue sin ser un operador relacional; entre comparaciones sí cumple su
contrato lógico nuevo. Esta descripción conserva el alcance histórico de D07G.

Corrección2026-10-19 desde25fdf90c30b8f826549b1605bf20d65a7718ede9.
El mínimo de lenguajes del plan maestro, sección2.2, exige diagnosticar elementos
no soportados con ubicación y explicación. Antes de esta corrección, un operador
desconocido se convertía en falso en C: IF ejecutaba ELSE, DOWHILE omitía el
cuerpo y DOUNTIL lo ejecutaba. Además, &EQ se interpretaba como EQ estático,
sin leer el valor de esa variable. Cuatro binarios de la base lo reprodujeron.

## Contrato

El parser exige un operador relacional literal conocido para IF, DOWHILE y
DOUNTIL, también dentro de bloques anidados. La lista conserva las seis
comparaciones y sus18 spellings existentes:

| Comparación | Spellings aceptados |
| --- | --- |
| Igual | *EQ, EQ, = |
| Distinto | *NE, NE, <> |
| Mayor | *GT, GT, > |
| Menor | *LT, LT, < |
| Mayor o igual | *GE, GE, >= |
| Menor o igual | *LE, LE, <= |

Se conserva el tratamiento previo de case y aliases literales entre comillas.
Variables como &EQ en la posición del operador se rechazan; variables en los
operandos siguen admitidas. ==, !=, *AND u otros tokens no se convierten en
comparaciones nuevas ni en falso. No se añade operador calculado, expresión
booleana compuesta o sintaxis de otro lenguaje.

Un operador no soportado produce CPF0006, línea real de la sentencia y columna1,
con explicación del dominio soportado. Un operador dinámico se identifica como
tal. El diagnóstico de COND ausente nombra IF/DOWHILE/DOUNTIL según corresponda.
La ubicación es la sentencia, no una nueva promesa de columna exacta del token.

La validación sucede antes de emitir C, compilar, publicar o reemplazar un
artefacto. No se ejecutan ramas ni bucles de un programa inválido. El parser y
la generación C comparten RelationalOperator; el backend ya no tiene fallback
silencioso a0 para un operador desconocido. Un AST construido internamente debe
respetar esa invariante. El AST mantiene su campo textual operator.

Condiciones válidas mantienen el contrato exacto de [D07B](D07B-cl-numeric-conditions.md)
y el orden lexical de CHAR. [D07E](D07E-cl-assignment-bounds.md)/
[D07F](D07F-cl-parameter-binding.md), buffers, parámetros, MONMSG y CPF de datos
numéricos inválidos no cambian. No se incorpora aritmética, ABI tipada general,
metadata, protocolo o formato persistido. Recompilar programas CL con clc
actualizado. LLVM no fue ejecutado; el rechazo sintáctico es compartido, sin
certificar el lowering de las condiciones válidas de ese backend.

## Circuito y evidencia

Tres unidades nuevas cubren ubicación/rechazo en los tres controles, aliases y
operandos variables, y72 decisiones numéricas/CHAR en C generado. La sonda
test_cl_numeric_conditions.py conserva sus19 comprobaciones y añade30:
108 decisiones nativas con los18 spellings,36 bucles terminantes y18 fuentes
rechazadas sin reemplazar artefactos. Las comparaciones y bucles internos no
se suman como otros144 checks.

El runtime privado compila una fuente SRC válida, ejecuta CALL en el job del
llamador y recibe cuatro intentos de reemplazo inválidos (IF/WHILE/UNTIL y &EQ).
Comprueba diagnóstico con ubicación, checksum/ID del programa anterior intactos
y ausencia de efecto de esas fuentes. La generación anterior sigue ejecutable
después de cada rechazo y tras reiniciar el runtime, aun con SRC posterior
inválido. No se reejecuta un programa ni se adopta una generación fallida.

Resultados: evidence/cl-condition-validation-20261019/VALIDATION.json del
entorno guardado. El oráculo600 original y las unidades repetidas por RC no se
suman al total. No hay nueva medición de cobertura ni aceptación independiente.

PASS final: fmt/build locked-offline/Clippy estricto,946 Rust (50 clc incluidas),
89 Python, sonda nativa49, terminal80x24 y rechazo de peers6. RC/DDS67/smokes/
backup frío/upgrade PASS; BPF sin linker y QEMU con RUN_E2E_INSTALL=0 se omiten.
No hubo fallo de validación final ni inicial; los cuatro FAIL de la base son
los defectos reproducidos antes del cambio y se conservan por separado.

Presupuesto previo665,8MiB disponibles, compilación256MiB, archivo65MiB,
reserva mínima256MiB y temporales/restauración600MiB en /tmp separado. Ejecución
serial, sin borrar fuentes/cachés/paquetes, instalar, nuevos contenedores,
uploads, GitHub o cambios del host. PostgreSQL actual y Db2 opcional según D04D.
ISO, ARM64 protegido, ABI/lenguajes generales y durabilidad en disco permanecen
sin calificar. No se ejecuta PostgreSQL ni se usa PGDATA en RAM en este bloque.
