# D07BC — Referencia/CONST, expresiones y hosts SQL locales RPG

Base `5983a711e03f6f8967274430bb33f40b44215340`, linux400 Codex Cloud,
23/10/2026. Continúa los procedimientos F07/R09 del
[plan original](../plan/implementation_plan.md) y D07BB. Se amplía el perfil
RPG-FREE1; no se afirma compatibilidad completa de RPG, IBM i o ILE.

## Parámetros y evaluación

La interfaz interna DCL-PI admite hasta16 parámetros CHAR/PACKED/INT(5)/IND:

| Declaración | Contrato del perfil |
| --- | --- |
| VALUE | Copia de entrada con conversión exacta; mutarla no modifica el actual. |
| Sin VALUE/CONST | Referencia mutable a una variable del tipo exacto, incluida longitud/precisión/escala. Literales, expresiones y conversiones se rechazan. |
| CONST | Referencia de lectura a una variable del tipo exacto; los demás argumentos compatibles se convierten a un temporal de lectura. |

Una referencia conserva la misma celda al reenviarse a otra función o al pasar
dos veces el mismo actual. CONST impide asignación directa, forwarding mutable y
salidas SQL sobre ese nombre; sigue observando cambios hechos por otro alias
mutable de la misma celda. No se implementa copy-out ni se copia una referencia
al retornar. Los temporales y locales escalares duran una activación, incluso en
recursión; un DCL-S local puede ocultar un global sin modificarlo.

Las llamadas con resultado pueden aparecer en argumentos, aritmética,
comparaciones, condiciones y RETURN. Las llamadas void siguen siendo sentencias.
Se comprueban firmas, clase de resultado y modos antes de ejecutar. Cada
conversión conserva el contrato exacto existente, sin truncar o redondear.

Este perfil define evaluación de operandos y argumentos de izquierda a derecha;
AND/OR conservan cortocircuito. Una asignación compuesta evalúa primero el RHS y
después lee el destino. Es una decisión explícita de Linux/400: IBM documenta
que no garantiza el orden de evaluación de parámetros. No se debe inferir
portabilidad IBM de expresiones que dependan de esos efectos.

Los límites compartidos siguen siendo100000 pasos y32 niveles por defecto,
reducibles. Cada llamada de expresión consume un paso además del sitio de la
sentencia; el parser limita también la profundidad de las expresiones. El mismo
presupuesto se aplica al intérprete y al código nativo.

## Coherencia nativa

El backend genera funciones Rust y celdas escalares tipadas. VALUE y temporales
crean celdas nuevas; referencias y CONST exactos comparten celda. Las lecturas
y escrituras son breves y las expresiones se calculan en el orden anterior.
No se interpreta AST en el módulo generado ni se expone una nueva ABI C/ILE de
procedimientos. La ABI C global v1 y su prueba compilada existente se conservan.
Todos los programas con SQL siguen rechazados antes de la emisión nativa.

[reference_expressions.rpgle](../../rpg_frontend/examples/reference_expressions.rpgle)
se compila y ejecuta por ambos recorridos: alias mutable4, CONST temporal5,
expresión4, llamada anidada7, recursión4 y argumentos con efectos22; el último
compound deja N6. DOW/DOU con llamadas dejan LoopCount5; referencias CHAR/IND
producen Label/Saw='B  ' y Ready=*ON. Cortocircuito no llama Touch.

## Hosts SQL de la activación

La precompilación marca el ámbito léxico de cada host y de cada indicador NULL.
El dispatcher recibe una vista de globales más locales de la activación actual,
con grupos de alias y CONST. Un plan local no puede ligarse a un frame global
homónimo; una vista guardada no sirve para ligar hosts locales después de que
termine su activación. Las escrituras validadas se aplican a las celdas reales,
incluidos parámetros de referencia; un callback que reemplaza el esquema/contexto
se rechaza conservando el frame real.

INTO/FETCH validan todos sus destinos antes del envío: no se escribe CONST ni
se permiten destinos/indicadores físicamente solapados mediante alias distintos.
La conversión de una fila sigue siendo atómica. OPEN captura sus parámetros;
FETCH no vuelve a ligar los inputs locales de OPEN, que pueden haber terminado.
No se añaden cierres, commits, rollback o reconexión automáticos.

SQLSTATE opt-in continúa siendo un CHAR(5) global explícito: se rechaza que un
local/parámetro oculte ese nombre y que un INTO/FETCH lo alias mediante un
parámetro. Una referencia CONST al estado global sí puede observar sus cambios.
El alcance de nombres de cursor continúa siendo el del programa, con declaración
léxica anterior al uso; no se agrega semántica SQL de ámbitos por procedimiento.

[sql_local_hosts.rpgle](../../rpg_frontend/examples/sql_local_hosts.rpgle) ejecuta
BEGIN, una llamada con Start VALUE, Total por referencia y State CONST, cursor
con input local, FETCH sobre locales/NULL, cálculo Amount y CLOSE/COMMIT explícitos.
Con respuestas sintéticas devuelve Total25.00; el global N permanece100 aunque
exista un local N. DECLARE cuenta como instrucción de metadata: ocho completadas,
siete operaciones del driver, parámetro de OPEN7. No ejecuta un motor SQL.

## Evidencia y límites

La calificación usa únicamente los tres crates separados frontend/sesión/ejemplo
nativo y sus dependencias locales. Incluye alias en vivo, CONST/conversiones,
reenviado, orden y cortocircuito, recursión/límites, bindings locales y expirados,
NULL/EOF, rechazo antes del envío y paridad compilada. El caller C existente se
compila con sus comprobaciones. No se ejecuta runtime ni el código/ensayo F09
excluido. No se modifican bibliotecas del host.

PASS:149 tests (79 frontend,54 sesión,16 nativo),17 nuevos. La paridad de límites
comprueba24 combinaciones de pasos/profundidad. Clippy all-targets -D warnings y
formato de los tres crates, además de core sin features, PASS.

SQL real/Db2, SQL nativo, prototipos externos/ABI/ILE, arrays/STATIC/estructuras
locales, I/O RPG y la integración instalada con job/PF/LF/aislamiento/locks siguen
pendientes. El driver PostgreSQL permanece opcional; dos pruebas live ignoradas.
Fixtures de protocolo no califican un motor ni F07/ISO/full/ARM64. La advertencia
libxml heredada permanece y XML no se considera validado.

Referencias primarias de semántica consultadas: [CONST](https://www.ibm.com/docs/en/i/7.4.0?topic=keywords-constconstant),
[parámetros prototipados](https://www.ibm.com/docs/en/i/7.4.0?topic=parameters-prototyped),
[referencia de lectura](https://www.ibm.com/docs/en/i/7.4.0?topic=styles-passing-by-read-only-reference)
y [orden de evaluación](https://www.ibm.com/docs/en/i/7.4.0?topic=overview-parameter-passing-considerations).
Se documenta el subconjunto propio y sus rechazos; no se inventa equivalencia
completa a partir de estas referencias.
