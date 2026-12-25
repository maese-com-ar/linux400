# D07J — Composición lógica de condiciones CL

Continuación: [D07K](D07K-cl-exact-arithmetic.md) incorpora aritmética VALUE.
Las exclusiones siguientes describen el alcance propio de D07J.

Desarrollo del requisito original R04/R09/F07 desde
2ff6ca429b8c21db636eca61520f1c0769493601. El contrato v0.1 previo a código se
conserva en evidence/cl-boolean-conditions-20261019 del entorno, separado de sus
resultados ejecutados. Backend C; no cambia ABI pública, transporte, metadata62,
formatos de objetos, autoridades ni tipos de D07I.

## Gramática y evaluación

IF/DOWHILE/DOUNTIL admiten comparaciones escalares existentes, grupos entre
paréntesis, `*NOT`, `*AND` y `*OR`. Precedencia, de mayor a menor: grupos,
comparación, NOT, AND, OR. NOT niega la comparación/grupo siguiente; no es un
operador aritmético sobre un escalar aislado. AND/OR asocian a izquierda.

```
IF COND(&A *EQ 1 *OR &B *EQ 1 *AND &C *EQ 1) THEN(DO)
    SNDPGMMSG MSG('A o ambos B y C')
ENDDO
IF COND(*NOT (&A *EQ 1 *OR &B *EQ 1)) THEN(SNDPGMMSG MSG('ninguno'))
```

Se conservan los seis operadores relacionales y sus18 spellings de D07G,
incluidos aliases citados/case. Los operadores lógicos son keywords *AND/*OR/
*NOT, sin aliases nuevos. Literales citados son texto opaco: `'*AND'` no es un
operador y `&A` dentro de un literal no se interpola. Se utiliza el tokenizer
CL compartido; no se crea una gramática de comandos paralela.

Evaluación de izquierda a derecha con cortocircuito: falso AND omite la derecha;
verdadero OR la omite. Datos inválidos en una comparación omitida no provocan
CPF. Una comparación numérica ejecutada sigue usando D07B exacto. Si falla, se
conserva CPF0006 y no se evalúa el subárbol siguiente ni THEN/ELSE/cuerpo. NOT
no convierte ese error en una verdad válida. MONMSG conserva precedencia y CPF,
y puede continuar conforme a sus efectos explícitos. DOWHILE/DOUNTIL conservan
su semántica pre-test y vuelven a evaluar en cada iteración.

El AST distingue relaciones, AND, OR y NOT. C utiliza sus operadores de
cortocircuito y comprueba el estado antes del siguiente operando. La detección
recursiva de comparaciones numéricas asegura la comprobación de CPF antes de
elegir ramas o entrar en el cuerpo. LLVM rechaza composición no implementada;
no se instala ni ejecuta ese backend para esta aceptación.

## Rechazos y límites

Comparaciones requieren dos operandos escalares y operador relacional literal.
Falta de operandos, grupos vacíos/inválidos, operador dinámico/desconocido,
tokens extra, AND/OR sin condición o símbolos desconocidos dentro de grupos
fallan con CPF0006 y línea/columna1 de sentencia antes de C/artefactos.
El error de un operador conserva el nombre IF/DOWHILE/DOUNTIL en el diagnóstico.
CRTCLPGM mantiene CPF0001 envolvente con el CPF0006 ubicado y el programa previo
utilizable, sin cambiar su ELF o ID.

Máximo256 tokens sintácticos por condición, incluidos nodos de grupo; máximo32
niveles combinados de grupos y NOT. Literales citados cuentan como un token.
Los límites se comprueban antes de recursión excesiva. Se prueban32 grupos,
32 NOT,16+16 niveles y64 comparaciones AND (255 tokens), y sus primeros excesos.
No se introduce bool escalar/*LGL, aritmética, coerción general, expresiones
VALUE, parámetros por referencia, procedimientos ni controles de loop nuevos.
El rechazo de VALUE compuesto del catálogo D07I sigue vigente.

## Verificación

`test_cl_boolean_conditions.py` ejecuta128 decisiones contra un oráculo Python
independiente, con todas las combinaciones de tres entradas para16 expresiones.
Incluye precedencia, grupos/NOT, aliases relacionales, texto citado/UTF-8,
DEC por encima de2^53 y exponente legacy. Sus37 comprobaciones incluyen once
recorridos de cortocircuito/CPF, cuatro loops, quince fuentes inválidas con
artefacto conservado, cuatro límites válidos y compilación SRC/CALL con UID real,
job del llamador, monitor exterior, reemplazo rechazado y reinicio privado.
Las128 decisiones no se suman como otros128 checks. Tres unidades Rust nuevas
comprueban límites/símbolos y ejecutan C con stub de estado; esa capa se distingue
de la sonda nativa con libl400 y runtime reales.

Regresión: catálogo de104 declaraciones D07I y sonda numérica D07G con600
comparaciones exactas/aliases/loops. No se vuelven a presentar como pendientes
funciones cerradas en D07I. El resto del inventario CL/ABI continúa en desarrollo.
Esta aceptación no califica instalación, ISO, rootfs, ARM64, full BPF, PostgreSQL,
otro UID entre namespaces, disco, reboot ni pérdida de energía.
