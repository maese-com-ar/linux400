# Condiciones lógicas y grupos DO de CLJOB1 — 30/10/2026

Se completaron dos bloques del intérprete cerrado que permiten seleccionar
secuencias de comandos usando condiciones conocidas:

```cl
PGM
IF COND(1 EQ 2 *OR *NOT (3 LT 2)) THEN(DO)
SNDPGMMSG MSG('rama seleccionada')
DO
SNDPGMMSG MSG('grupo interior')
ENDDO
ENDDO
ELSE CMD(DO)
SNDPGMMSG MSG('alternativa')
RETURN
ENDDO
SNDPGMMSG MSG('continua')
ENDPGM
```

## Condiciones literales

Se admiten relaciones i64 ya existentes, combinadas con *NOT, *AND, *OR y
paréntesis. Relaciones/NOT preceden a AND, que precede a OR; los paréntesis
controlan el agrupamiento. La forma coincide con la precedencia usada por el
frontend CL existente. No se admiten variables, números decimales, lógica
bare ni tipado dinámico. Se validan todos los operandos antes de seleccionar;
una rama booleana no oculta un literal fuera de rango o una sintaxis inválida.
Límites locales:256 unidades por condición (relación3, composición/unario/grupo1)
y32 niveles combinados de grupos y NOT, sin alterar las guardas operativas.

Fuentes primarias: [operadores lógicos CL](https://www.ibm.com/docs/en/i/7.4.0?topic=procedure-not-operators)
y [precedencia](https://www.ibm.com/docs/en/i/7.4.0?topic=expressions-operation-precedence).
Se consultaron los índices oficiales y el parser CL versionado. No se reabrieron
los endpoints que anteriormente rechazaron lectura.

## Secuencias cerradas

DO/ENDDO agrupa comandos, como sentencia independiente o como THEN(DO) y
ELSE CMD(DO). Cada grupo mantiene su propia asociación IF/ELSE: el IF interior
no presta un ELSE al exterior. Permite IF/ELSE dentro de grupos, con condiciones
conocidas. La variante inline THEN(IF...) sigue rechazada. Los delimitadores
incompletos, argumentos de DO/ENDDO y ELSE entre niveles se rechazan.

[IBM Do Group](https://www.ibm.com/docs/en/i/7.5.0?topic=d-do-group) define grupos
cerrados y anidados; [IBM DO en CL](https://www.ibm.com/docs/en/i/7.4.0?topic=cpwcpcp-do-command-do-groups-in-cl-program-procedure)
explica la omisión del grupo cuando la selección es falsa. Este incremento no
implementa bucles. Conserva los comandos simples RUNSQL literal, SNDPGMMSG
literal y RETURN sin parámetros. RETURN dentro de un grupo termina ese plan,
no sólo el grupo, y el llamador conserva su contexto. Un error seleccionado
se propaga intacto y sin replay. Nada abre o termina otro Job/Session SQL.

Se prepara y valida toda la fuente, incluso grupos inactivos o posteriores a
RETURN, antes de conservar las operaciones seleccionadas. Profundidad local
máxima16 DO y presupuesto128 que cuenta controles, comandos y ENDDO; PGM y
ENDPGM no consumen ese presupuesto. No son límites generales atribuidos a IBM.

## Evidencia y alcance

[Inventario separado y recibo](cl-logical-groups-20261030.json). TDD por etapas:
cuatro fallos antes de la lógica y seis antes de los grupos. Lógica:39 Rust
PASS. Final: **47 Rust aislados PASS**,43 plan y4 gramática;14 pruebas nuevas.
Los47 incluyen los39 anteriores: no son86 pruebas distintas. Clippy aislado
-Dwarnings en ambas etapas, formato y diff-check PASS.

Casos cubiertos: precedencia/grupos/NOT, límites e inválidos ocultos por una
selección, alternativas con múltiples comandos, grupos anidados y asociación
ELSE, roundtrip CLJOB1, RETURN y continuación del llamador, contexto prestado,
error SQL sin replay, grupos inactivos y delimitadores/profundidad/presupuesto.

Perfil directo rustc1.99.1 opt0/debug0, sólo módulos reales de gramática/plan.
Mismo ejecutable/metadata focal de IF/ELSE reutilizados; sin nuevas copias de
binarios, SDK o dependencias. Cada compilación tuvo preflight con la guarda
global4,5GiB existente, tope4MiB y piso final5GiB; pico muestreado máximo1.306.624B.
Guardas monolítica5,5GiB y PG5,625GiB intactas.693 hashes protegidos conservados.

**Daemon calificado:4d2e18e, todavía sin IF/ELSE/lógica/DO.** Sus26 controles
sin DB y78 Rust son históricos de ese código. No hubo nuevo build de núcleo
completo, ejecución de daemon, Cargo global/raíz/release ni CI PASS. El
inventario diferencia funciones en fuente probada aisladamente de las que ya
están en ese daemon. Las capacidades del compilador CL nativo mantienen su
propio historial; estos límites describen sólo CLJOB1.

G06 permanece parcial/cerrado; la receta futura anterior tiene pins obsoletos.
Primero hace falta calificar núcleo/runtime y consumidor sin DB cuando quepa
bajo la guarda vigente; una prueba PG posterior exige propuesta y aprobación
nuevas. El diagnóstico de capacidad quedó cerrado: sin nueva selección,
poda, consultas a rutas denegadas, credenciales o cambios de permisos.
