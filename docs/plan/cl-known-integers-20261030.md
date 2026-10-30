# Variables INT locales conocidas en CLJOB1 — 30/10/2026

El plan R04/R08/R09 incluye variables CL tipadas, expresiones y control. Este
incremento permite usar valores enteros locales conocidos para seleccionar
secuencias; no incorpora entradas dinámicas del job, SQL o parámetros externos.

```cl
PGM
DCL VAR(&SMALL) TYPE(*INT) LEN(2) VALUE(-4)
DCL VAR(&BIG) TYPE(*INT)
CHGVAR VAR(&BIG) VALUE(&SMALL)
IF COND(&BIG LT 0 *AND *NOT (&SMALL EQ 0)) THEN(DO)
CHGVAR VAR(&SMALL) VALUE(9)
SNDPGMMSG MSG('rama seleccionada')
ENDDO
ELSE CMD(CHGVAR VAR(&BIG) VALUE(0))
IF COND(&SMALL EQ 9) THEN(RETURN)
ENDPGM
```

## Subconjunto y contrato

DCL requiere VAR y TYPE(*INT), acepta LEN(2) o LEN(4), VALUE entero literal,
y campos nombrados únicos en cualquier orden. La longitud por omisión es4
y el inicializador por omisión0. Se verifican los límites firmados de16/32 bits.
Nombres locales ASCII de1–10 letras/dígitos, comenzando con letra, sin distinguir
mayúsculas. Declaraciones sólo al inicio después de PGM, antes de cualquier
comando ejecutable; duplicados, declaraciones dentro de grupos y campos fuera
del subconjunto se rechazan antes de publicar el artefacto.

CHGVAR VAR(&destino) VALUE(...) admite literal que quepa, copia de igual ancho
o ampliación2→4. Copia por valor y autoasignación conservan sus valores. La
reducción4→2 se rechaza incluso si el valor conocido cabría: no se inventa una
semántica de conversión/CPF. No se aceptan aritmética, decimales, cadenas,
variables desconocidas, parámetros PGM, STG/DEFVAR, otros tipos o INT8/ILE.

[IBM: declaración de variables CL](https://www.ibm.com/docs/it/i/7.5.0?topic=commands-declaring-variables-cl-program-procedure)
documenta nombres, orden de declaraciones, inicialización0 y longitud4 por
omisión, y distingue LEN(8) del perfil ordinario;
[IBM: CHGVAR](https://www.ibm.com/docs/en/i/7.6.0?topic=c-change-variable)
y [cambiar el valor de una variable](https://www.ibm.com/docs/en/i/7.4.0?topic=commands-changing-value-variable)
describen la asignación de constantes y valores. Se consultó evidencia primaria
indexada, sin repetir endpoints denegados. Se implementa ese subconjunto, no el
tipado CL completo ni ILE.

Los valores se resuelven al preparar el plan cerrado: no acceden al estado del
host ni quedan expuestos fuera de la preparación. Sólo las asignaciones de
ramas seleccionadas actualizan el entorno conocido. Las demás se validan,
incluso después de RETURN, sin actualizarlo. Las condiciones leen variables
locales declaradas, conservando precedencia y presupuesto de la etapa anterior.
El plan conserva sólo operaciones seleccionadas de host, sin interfaces nuevas.
DCL y CHGVAR también cuentan en el límite128, aun sin emitir operación de host.

## Pruebas e inventario separado

[Recibo e inventario](cl-known-integers-20261030.json): cinco fallos TDD antes
del cambio; **54 Rust aislados PASS**,50 plan y4 gramática, siete pruebas nuevas.
Incluyen la regresión47 anterior; no se suman corridas repetidas. Clippy aislado
-Dwarnings y formato/diff-check PASS, también tras ampliar casos de frontera.

Cubren defaults/capacidades y extremos16/32 bits, nombres/orden/duplicados,
copias por valor y ampliación, asignaciones THEN/ELSE y grupos, condiciones
locales, repetición del mismo plan, RETURN, contexto prestado y error SQL sin
replay. Casos negativos cubren declaraciones tardías, límites desbordados,
conversiones no implementadas, operandos desconocidos, aritmética, campos extra,
ramas inactivas inválidas y capacidad de declaraciones/asignaciones.

Perfil directo rustc1.99.1 opt0/debug0, módulos reales de gramática/plan, mismo
ejecutable/metadata focal reutilizado. Sin nuevas copias de binarios/SDK o
dependencias. Preflight por compilación: guarda global4,5GiB existente,
tope4MiB, piso final5GiB; pico muestreado1.564.672B. Guardas monolítica5,5GiB
y PG5,625GiB intactas.693 hashes protegidos conservados.

**Daemon real calificado:4d2e18e; aún no contiene IF/ELSE/lógica/DO/INT local.**
Sus26 controles sin DB y78 Rust son históricos de ese código. El inventario
separa explícitamente esas funciones de la fuente más reciente probada de
forma aislada. No hubo nuevo build completo o daemon, Cargo global/raíz/release,
CI ni otra tanda PG. G06 sigue parcial/cerrado; la receta futura anterior tiene
pins obsoletos. No se actualizan hashes para simular una nueva calificación.

## Lo que falta para el preliminar

1. Calificar el núcleo/runtime actual y su consumidor real sin DB bajo el
   presupuesto vigente. Los54 módulos aislados no sustituyen ese paso.
2. Aceptación integrada runtime/PostgreSQL/PF/SQL/CALL mediante propuesta nueva
   y aprobación específica. Las pruebas PG históricas no cierran G06 actual.
3. Completar la semántica pendiente de CLJOB1 (inputs, expresiones/conversiones,
   bucles, CALL/MONMSG dinámicos), conservando sus rechazos hasta validarla,
   y los circuitos entre lenguajes/datos/jobs/mensajes del plan.
4. Ejecutar los gates integrales e instalados R01–R15/A01–A11 del
   [mapa reconciliado](preliminary-reconciliation-20261029.md): autoridades y
   concurrencia, TUI/fuentes, trabajos/recuperación, datos/mensajes y spool.
   Ese mapa contiene evidencia histórica fechada; no se reatribuyen sus PASS
   al nuevo HEAD. PostgreSQL es el backend activo de este frente: no se añade
   una obligación Db2 basándose en notas antiguas.

La versión preliminar sigue abierta. El diagnóstico de capacidad permanece
cerrado, sin nuevas selecciones o podas, PG, credenciales, permisos ni consultas
a rutas denegadas. No se modificaron controles para forzar el build pendiente.
