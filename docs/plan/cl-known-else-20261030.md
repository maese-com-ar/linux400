# ELSE simple en el plan CLJOB1 — 30/10/2026

El IF de comparación entera literal admite ahora una alternativa inmediata:

```cl
PGM
IF COND(1 *EQ 2) THEN(SNDPGMMSG MSG('then'))
ELSE CMD(SNDPGMMSG MSG('else'))
ENDPGM
```

Se selecciona una sola rama al preparar el plan. ELSE consume la asociación
con el IF inmediatamente anterior; comentarios y líneas vacías no la rompen.
Un comando intermedio o un segundo ELSE la invalidan. CMD admite sólo los
comandos simples cerrados existentes: RUNSQL literal, SNDPGMMSG literal o
RETURN sin parámetros. Se validan ambas ramas antes de publicar el artefacto,
aunque una no se seleccione o un RETURN anterior impida alcanzarla.

La operación seleccionada conserva los errores originales, sin replay ni
cambio de Job/Session. RETURN termina sólo ese plan y permite continuar al
llamador. Cada control y su comando consumen presupuesto:32 pares IF/ELSE
suman128;33 se rechazan antes de efectos. Ese límite es una guarda local.
Variables, composición lógica, condiciones dinámicas, IF anidado, ELSE IF,
DO, MONMSG y comandos fuera del subconjunto siguen rechazados explícitamente.
No cambia Host, formato CLJOB1, ABI, SQL, admisión nativa ni autoridad.

## Contrato y pruebas

[IBM IF](https://www.ibm.com/docs/en/i/7.5.0?topic=i-if) documenta la alternativa
inmediata y la selección según el resultado;
[IBM ELSE](https://www.ibm.com/docs/en/i/7.5.0?topic=e-else) exige un IF asociado
y define CMD. Se consultó texto indexado oficial. La apertura del artículo
explicativo separado recibió403 y no se repitió; un PDF alternativo agotó tiempo,
sin repetirlo. No se atribuye soporte de las formas generales de IBM al subconjunto.

[Recibo](cl-known-else-20261030.json): TDD con cinco fallos antes del cambio;
**33 Rust aislados PASS**,29 plan y4 gramática, siete pruebas nuevas. Cubren
ambas selecciones y roundtrip CLJOB1, RETURN y continuación del llamador,
error SQL original sin replay, comandos inválidos no seleccionados, ELSE
huérfano/duplicado/intermedio, comentarios, asociación más reciente y presupuesto.
Clippy aislado con -Dwarnings, formato y diff-check PASS.

Se compilaron sólo los módulos reales de gramática/plan con rustc1.99.1,
opt0/debug0, reutilizando el mismo ejecutable y metadata del bloque IF.
No se copiaron binarios, SDK o dependencias. Tope4MiB y piso final5GiB,
guarda global4,5GiB y guardas monolítica5,5/PG5,625 intactas.

**El runtime calificado sigue en4d2e18e y todavía no contiene IF/ELSE.**
No se ejecutó otro daemon, build de núcleo completo, Cargo global/raíz/release
ni CI. El siguiente gate es calificar núcleo/runtime y aceptación del consumidor
cuando quepa bajo la guarda vigente. G06 sigue parcial/cerrado; la receta futura
anterior conserva pins obsoletos y necesita nueva calificación y aprobación.

El diagnóstico de capacidad se cerró sin selección segura ni borrado. No se
reconsultaron rutas denegadas, no se alteraron controles ni se inició PostgreSQL.
