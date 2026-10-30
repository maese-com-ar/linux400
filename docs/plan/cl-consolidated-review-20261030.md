# Revisión consolidada de CLJOB1 — 30/10/2026

Se revisó el conjunto ya implementado sin ampliar sintaxis o semántica:
IF/ELSE y lógica conocida, grupos DO, INT locales, CHGVAR con aritmética
comprobada y DOWHILE conocido. La comparación de fuentes confirma que los
módulos de producción coinciden con8f92bba; el único cambio en cl_plan.rs es
registrar un módulo bajo cfg(test). No apareció un defecto funcional reproducible
en las interacciones nuevas. Eso no prueba el runtime completo ni todos los
programas admitidos.

## Regresión cruzada

[Inventario/estado por causa](cl-consolidated-review-20261030.json): **79 Rust
aislados PASS**,75 plan y4 gramática, ocho pruebas nuevas que incluyen la
regresión71 anterior. Las nuevas pruebas pasaron en su primera corrida: no se
presentan como una corrección TDD roja→verde. Clippy aislado -Dwarnings,
formato y diff-check PASS.

- 168 combinaciones se comparan con un bucle imperativo independiente: inicio,
límite, paso y RETURN temprano, con selección de mensajes y contexto prestado.
- 49 combinaciones contrastan asignación con la identidad matemática A+3B,
para observar que todos los operandos se leen antes de reemplazar el destino.
- 14 combinaciones inyectan fallos en cada posición del Host. Incluyen rechazo
antes de efecto y transporte incierto después de efecto: error intacto,
sin replay, operaciones posteriores o limpieza del contexto por el plan.
Son modelos de Host, no aceptación de transporte real/SQL ni de Resource job.
- 30 combinaciones negativas colocan comandos inválidos en control directo,
ramas falsas, bucles de cero iteraciones y después de RETURN. Todas fallan
antes de crear el artefacto. También se cubren RETURN en bucle anidado,
RETURN inactivo, quoting/UTF8/comentarios y límites4096/5000 por bytes.

Las matrices son vectores internos de ocho tests, no cientos de nuevas pruebas
Rust distintas. Se reutilizó el ejecutable/metadata focal; perfil directo
rustc1.99.1 opt0/debug0, sin núcleo completo o dependencias nuevas. Preflight
global4,5GiB existente, tope4MiB y piso final5GiB. Pico muestreado1.859.584B;
693 hashes protegidos intactos. No copias de binarios/SDK, bundles o poda.

## Riesgo de cobertura encontrado

El runner histórico del runtime filtra compiler::cl_plan::tests::. Si se
reutilizara sin adaptar, dejaría fuera las ocho pruebas del módulo nuevo
interaction_tests. La consulta real --list del ejecutable aislado encuentra67
con el filtro estrecho y75 con cl_plan::. El ejecutable de core baseline4d2
contiene15 tests del plan y ninguno de interacción; el aislado no coincide
con el namespace compiler::cl_plan:: del core real.

La propuesta actual exige compiler::cl_plan:: para el candidato de core,
más cl::tests:: y las suites de consumidor. Antes de correrlos debe comprobar
registro esperado y no vacío, presencia de ambos módulos del plan, namespace
de core y binding de fuente/argumentos/hash del build. Un --help o un filtro que
ejecuta0 tests no califica nada. No se modificó ni ejecutó el runner histórico:
además conserva rutas de salida del baseline protegido y no debe reutilizarse
ciegamente.

## Capacidades y límites actuales

| Frente | Evidencia actual | Qué falta |
| --- | --- | --- |
| Daemon4d2e18e | Publicación CLJOB1/OBJID/autoridad, RUNSQL y SNDPGMMSG literales, RETURN;26 controles sin DB históricos | No incluye las extensiones posteriores |
| Fuente CL más reciente |79 pruebas aisladas; IF/ELSE/lógica, DO, INT local, aritmética y DOWHILE conocidos | Calificación core y consumidor del daemon real |
| CL dinámico/general | Rechazado explícitamente en CLJOB1 | Código y contratos: parámetros/tipos, conversiones, MONMSG/status, otros bucles/CALL |
| Runtime/PG/PF/SQL/CALL | G06 parcial y cerrado | Aceptación integrada con nueva propuesta/aprobación después de calificar runtime |
| Cargo global/RPG/CI e instalación | Perfiles y pruebas históricas separados | Builds legítimos/aceptación y gates globales, no cubiertos por79 módulos |

Las variables son locales conocidas de preparación; no son entradas dinámicas
del job o SQL. El límite de intermedios INT4 y el rechazo de conversiones,
bucles no acotados o expresiones inválidas inactivas son gates del subconjunto,
no fallos ocultados ni semántica CL general ya completa. La preparación cuenta
visitas repetidas en128; el Host conserva sus propios límites y errores, que
requieren aceptación con el consumidor actual.

## Próxima calificación mínima — propuesta, no ejecutada

El bloqueo del build actual es capacidad bajo la guarda5,5GiB, no ausencia de
implementación de las extensiones anteriores. La falta de CL dinámico sí es
trabajo funcional pendiente: más espacio no lo completa. No se bajó la guarda
ni se reabrió el diagnóstico de limpieza.

Se propone un único conjunto candidato para todo el HEAD: biblioteca, runtime,
test de core y metadata Clippy, con el grafo privado calificado existente, sin
copiar SDK/dependencias y conservando4d2 y los693 originales. Staging único,
crecimiento acumulado≤512MiB, piso final5GiB y reloj único300s, sin reiniciar
el presupuesto por fase. La referencia previa388,9MB no garantiza el pico nuevo.

Secuencia: verificar fuente/build y registro de tests; compilar una vez;
correr todas las suites pertinentes con counts explícitos; añadir los casos
nuevos al fixture del daemon sin DB y verificar publicación/CALL/OBJID/autoridad,
cuotas/cancelación/errores, salida/RETURN y rechazo SQL sin adaptador. El runner
nuevo y esos casos aún deben prepararse para el HEAD candidato: el script viejo
no es esa calificación. Conservar recibos y detenerse ante fallo o margen;
sin promoción, reemplazo del baseline, retiro de artefactos o retry incierto.

Sólo después de PASS corresponde preparar otra receta G06 con pins nuevos y
aprobación específica. Cargo global/raíz/release y CI siguen separados. La
versión preliminar continúa abierta por semántica y aceptación instalada del
[mapa R01–R15/A01–A11](preliminary-reconciliation-20261029.md), sin reatribuir
PASS históricos ni sumar Db2 por notas antiguas. Este frente usa PostgreSQL.

No se ejecutaron build pesado, daemon nuevo, PG, permisos, poda o deploy.
