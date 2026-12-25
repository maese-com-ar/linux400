# D11L — Diagnóstico ligero del arranque, 22/10/2026

Base firmada e54f678a85d9a11b37a7cdf760b0237df550eb73 conservada. El candidato
productivo sigue siendo d143528973012e5032fa7efadff608aa9574fe3c, sin cambios
C/CL, instalador, runtime, dependencias o configuración. La calificación D11K
sigue parcial: 32 controles lifecycle reales, 11 carreras y 16 cortes en faults1;
no matriz completa V2 ni tres reaperturas calificadas. READY0 en edit jobs3/4 de
faults2 continúa sin causa demostrada. No se reenvió ni canceló esos jobs.

## Preparación realizada

Se extrae la observación de arranque a observe_startup, con callbacks de lectura
y reloj inyectados. Cada muestra lee ambos WRKJOB antes de DSPDTAQ READY, también
cuando READY vale 0. Conserva copias de los estados y el tiempo transcurrido;
rechaza identidades distintas de las dos entregadas y UID diferente. Una lectura
fallida queda identificada y se propaga una sola vez, sin retry ni acciones de
control. La captura parcial alcanza el checkpoint FAIL exterior.

Sólo dos jobs Running/CURRENT, PID distinto, contexto POSTGRESQL y READY2 permiten
pasar a la observación de locks ya existente; no califican por sí solos una carrera.
Un terminal observado detiene la espera. Se mantienen startup8s y polling50ms;
una respuesta completada al llegar o superar8s no puede producir ready=true.
Este presupuesto controla la aceptación de muestras; no interrumpe una RPC
bloqueante ni cambia su timeout. WAIT10, job30, SQL/locks y contención1,5s intactos.

Las capturas de DSPJOBLOG, WRKJOBQ y WRKACTJOB al fallar y los diagnósticos acotados
PROBE_RPC/PROBE_GATE_NO_TOKEN proceden de D11K. No se añaden liberaciones GO,
ENDJOB, reenvíos, cambios de MAXACT o límites para producir un PASS.

## Verificación ejecutada y límites

El 22/10/2026 a las08:41:55UTC, el módulo puro
scripts/test/test_order_entry_fault_observations.py pasó47 pruebas en0,215s:
32 previas y15 casos nuevos de startup. Casos nuevos: READY0/1 con estados,
Queued→Running, identidades/PID/UID/contexto, terminal temprano, fallo de lectura
sin retry, límite8s, copia de historial y respuestas READY inválidas. Reloj y
callbacks son sintéticos. AST de tres scripts y git diff --check PASS.

No se ejecutaron compiladores, Cargo, DSO de contratos C, runtimes, sockets,
PostgreSQL, Docker ni integración en este bloque. No se heredan gates completos
para este harness modificado. No push hasta nueva tanda coherente y revisión.

## Lectura del próximo intento autorizado

| Evidencia nueva | Qué permite investigar; no conclusión automática |
| --- | --- |
| Ambos Queued, READY0 | Cola/despacho: contrastar WRKJOBQ y WRKACTJOB retenidos. |
| Running/CURRENT, READY0 o1 | Último PROBE_RPC y log: localizar antes del anuncio o salida del gate. |
| Failed/Completed antes de READY2 | Resultado y DSPJOBLOG propios; no tratarlo como carrera calificada. |
| Error de WRKJOB/DSPDTAQ | Acción/identidad y error retenidos; detener esa lectura, no evadir ni reintentar. |
| Dos Running/CURRENT y READY2 | Continuar validación de backends/grafo propio/efecto; startup solo no es PASS del caso. |

LCC tiene la franja pesada. La comprobación previa a las08:33:35UTC no encontró
procesos de calificación propios ni contenedores de prueba activos. El próximo
ensayo requiere una nueva asignación: fixture nuevo, mismo SDK/candidato,
captura diagnóstica, matriz V2 completa y tres peers realmente nuevos. Conservar
cada intento fallido y corregir únicamente lo demostrado; no mezclar prefijos de
fixtures como una sola matriz. Sin cambios de seguridad/servicios ni datos reales.

Evidencia ligera y respaldo en el punto externo D11B/integration-9b20aaf/
d11l-20261022T-startup-observation: offline-result.json y
offline-startup-observations.log. D11K y sus bundles/evidencias se conservan.
