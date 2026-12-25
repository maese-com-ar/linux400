# D11F — Concurrencia, deadline batch y RC, Andrex22/10/2026

Continuación de [D11E](D11E-andrex-native-integration.md), base local firmada
9dd4841142e72c2916295c94cc15e81a20803713. Se resuelven los tres controles que
impedían publicar ese bloque. No se declara F11/F05–F13 completo ni sistema instalado.

## Evidencia de cierre

| Control realmente ejecutado | Resultado |
| --- | --- |
| RC all, RUN_BUILD_USERSPACE=0, artifacts existentes, jobs1, umask0077 en hijos | PASS165,97s:1303 Rust, docs, DDS, smokes, backup/restore y metadata upgrade. QEMU/instalación omitidos expresamente. |
| Compilación eBPF dentro de RC | PASS50,51s con nightly1.101.0(20/10), rust-src instalado y bpf-linker0.10.2. Un warning de tipos de debug no emitidos; sin carga/verificador/LSM/BPF activo. |
| Auditoría oficial final | PASS, unresolved vacío; Rust estable1.99.1 y declaraciones/locks compatibles ya actualizados en D11E. LLVM opcional22/llvm-sys221 frente a231 permanece excepción pendiente, no upgrade/gate completo. |
| Python offline | PASS219 métodos:49 observadores (ocho nuevos de grafo),45 puente C (uno nuevo de diagnóstico) y125 restantes. No sumar repeticiones como métodos distintos. |
| Batch PG | PASS72 controles del wrapper --batch: ejecución normal, deadline1s, disconnect/ENDJOB y reapertura. Native normal Exit0/SQL42; disconnect Completed/42; ENDJOB Ended/Signal9/41 observado antes de terminar. |
| Aplicación DB + carrera PG | PASS70 controles del wrapper --cobol --call --order-close --order-close-concurrency;23 controles iniciales D11 y dos por cada una de tres reaperturas. Los cuatro resúmenes del wrapper no son controles independientes adicionales. |
| D11A fijo, C actualizado | PASS32 controles, recompilación C/CL/GnuCOBOL en otra raíz sintética nueva. |
| Cierre ligero | Formato, bash-n, AST/diff,219 unittest y Sign On en PTY originalmente0×0 PASS; sin autenticación/ISO. Clippy l400 y TUI all-targets de D11E siguen aplicables: no cambian Rust/manifests/locks. |

Fuente de evidencia: output/d11f-cbsd292w. Intentos y fallos previos se conservan;
no se presentan como PASS ni se sobreescriben. Reportes finales: rc-all.log y
rc-all/release-gate.*, dependency-audit.json, batch-corrected.json,
concurrency-gated2.json y cuatro concurrency-gated2-order-close-*.json,
order-close-default-final.json, final-light-checks.json y terminal-final.json.
La salida eBPF original es output/test-logs/l400-ebpf-nightly.log.

## Bloqueo de output y guard opcional

La autorización explícita22/10 permite logs/artefactos únicamente en output/, sin
cambiar permisos existentes, montajes o borrar contenido. La primera escritura
con aprobación normal y lectura posterior pasó; cada acción fuera del workspace
sigue usando ese mecanismo. El intento anterior de revertir el orden del guard,
combinado con PG, permanece denegado/no ejecutado: no se repite ni se cambia destino
para eludirlo. No existía un diálogo técnico de RC pendiente: había una pregunta
de alcance, ahora contestada. Una persistencia de inventario lanzada sin aprobación
normal dio EROFS/no creó archivo; la acción revisada correspondiente pasó después.

Se conserva la comprobación de bpf-linker antes de mkdir. Además, el paso opcional
consulta rust-src instalado en lugar de ejecutar rustup component add. Nightly y
rust-src ya estaban instalados; no se instalaron herramientas. RC usa su destino
output/test-logs original y evidencia nueva bajo output, sin tocar servicios reales.
La compilación eBPF no acredita política activa, ZFS/cgroups o perfil full.

## Qué fallaba en batch de un segundo

batch-diagnostic.json registra Failed/Signal9, EFFECTIVE_EXECUTION_SECONDS1,
mensaje elapsed execution deadline exceeded y SQL0. La prueba anterior exigía
que el worker hubiera confirmado SQL41 antes del segundo. El presupuesto incluye
asociación y preparación de CALL; no promete progreso de negocio antes del corte.

El caso deadline mantiene CPUSEC1/MEMMB64/TIMEOUT1. Ahora parte de un baseline41
confirmado por el observador y exige conservarlo, además del Signal9 y diagnóstico
de deadline explícito. No prueba una primera escritura del worker; la evidencia
marca worker_first_commit_proved=false. El elapsed de sumisión a liquidación incluye
arranque/cleanup y no se declara igual a1s. ENDJOB conserva su prueba distinta y
estricta: baseline0, observar SQL41 del worker mientras corre, hold/terminación
explícita, estado Ended y41 persistente. Disconnect exige Completed y42. No se
amplían límites ni se atribuye el fallo anterior a permisos/RAM o pérdida de commits.

## Concurrencia demostrada, no sólo etiquetas

Los intentos D11E Queued/Starting no probaron overlap. La barrera C actual se
compila desde RACESRC en el runtime privado y crea dos DTAQ privadas de dos entradas.
Cada worker ejecuta SELECT pg_backend_pid(), anuncia ese PID y espera un token G
con WAIT10. Se exigen dos procesos Running/current/PID distintos/UID propio y dos
backends distintos listos antes de tomar el lock del stock NUT.

El observador toma únicamente su propia transacción/lock y libera los dos tokens.
Consulta pg_blocking_pids() de los dos PID exactos anunciados. El oráculo exige un
grafo cerrado que llegue al bloqueador propio para ambos workers; admite el bloqueo
indirecto detrás del primer worker y rechaza PID externos, ciclos, duplicados,
backends no bloqueados o identidades malformadas. [PostgreSQL18](https://www.postgresql.org/docs/18/view-pg-locks.html)
recomienda esta función para identificar bloqueadores; no se infieren conflictos
uniendo modos de locks manualmente ni se aumenta autoridad SQL.

La espera de arranque es independiente de la contención. El sondeo crítico se
limita a1,5s desde la primera espera observada, conservando lock_timeout2s; el límite
batch30s tampoco cambia. observed_lock_wait_seconds es tiempo del observador, no
una medida exacta de latencia del servidor. Se conservan terminales/logs/snapshot
antes de decidir el resultado; no se cancela/resomete un job como reparación.

En concurrency-gated2 se observaron207→208→209, con209 bloqueador propio, workers
nativos distintos/current, job1 Failed/Exit16 con SQLSTATE23505 y job2 Completed/Exit0.
Se confirmó un único descuento2NUT/7TAPE/3WIDGET, intent/spool/recibo y productor;
el reintento explícito conservó el snapshot. El proof native-gate-pg-lock-v1 es
obligatorio para adoptar una evidencia concurrente en verify-restart.

El primer ensayo con barrera ya demostró contención, pero falló la clasificación:
el rollback sustituía el último mensaje y quedaba sólo CPF0001. El puente C ahora
copia/imprime el diagnóstico SQL acotado a2048 bytes antes de ese reemplazo. No
cambia CPF numérico, propiedad de la transacción, rollback ni retry. Una regresión
nativa con transporte simulado exige conservar SQLSTATE23505 antes de ROLLBACK;
el caso PG posterior conserva ese diagnóstico real en el joblog.

## Recuperación y límites

Snapshots de inputs/stock/ledger/spool/productores/control/IDs idénticos después
de cierre ordenado, SIGKILL del runtime y SIGKILL/restart del contenedor PG propios.
SO_PEERCRED cambió510026→511512/511523/511875, mismo UID/GID1000. Ambos jobs
conservan resultados, comando, cola, UID, sesión y contexto PostgreSQL en las tres
reaperturas. Esta comparación no relee byte por byte los dos joblogs concurrentes;
no se extiende esa prueba desde la retención externa del diagnóstico inicial.

PostgreSQL18.6 usa la imagen ya cacheada por digest y un fixture explícitamente
autorizado nuevo, sin red/puertos publicados. No es aceptación del servicio
operativo, multiUID global, Oracle, ARM64, QEMU/ISO instalada/IPL, BPF activo,
ZFS/cgroups/full, soak o powerloss. Los cortes dentro de carga/COMMIT/spool/recibo
y checkpoint/backup/replay coordinados aún requieren desarrollo/aceptación.
Clientes/artículos/cabecera-detalle-stock generales y RPG/DSPF/PRTF/ILE y operación
originales siguen parciales: éste es un subconjunto usable de F11, no su cierre.

Franja pesada liberada al terminar los recorridos nativos; el cierre conserva
bundle verificable, candidato SDK/manifiestos y evidencia anterior. Publicación
únicamente ordinaria en WIP/PR17 draft/develop después de revisar tips/PR/worktrees/
workflows actuales; no merge, force, ramas permanentes, tags, despliegue o CI nuevo.

## Revisión del 25 de diciembre de 2026 · Plazo durante una llamada privada

El mismo plazo corto puede vencer antes de que el programa emita
otra solicitud, o mientras el servicio prepara una respuesta. La
prueba de `scripts/test/runtime_batch_database_probe.py` comprueba
el motivo de CPF0001, el identificador del trabajo, la salida y el
historial de comandos. Se conservan tres escenarios separados.

| Escenario | Plazo | Prueba que debe quedar |
| --- | ---: | --- |
| `deadline` | 1 s | Se conserva el valor inicial 41. Se identifica la terminación por señal 9 o la interrupción de una solicitud SQL sin entregar. Esta observación por sí sola no demuestra una escritura del programa. |
| `nativecut` | 4 s | Se observa la espera nativa en la salida del UID y PID originales. No hay solicitudes SQL del programa. El resultado debe ser `Failed` y `Signal(9)`. |
| `sqlcut` | 4 s | Desde cero, otro trabajo ve el cambio a 41 y PostgreSQL confirma la espera del rol específico del trabajo. Se reconoce un UPDATE confirmado y una segunda sentencia cancelada. El estado y resultado deben ser `Interrupted`. |

En todos se verifica que ya no están el proceso nativo ni la conexión
del trabajo. Si quedó una respuesta sin entregar, el operador comprueba
primero el estado, los efectos y la reserva de 64 MiB. La prueba exige
rechazo sin confirmación y desde una sesión con conexión SQL. Después
de `RCVJOB CONFIRM(*YES)`, el estado se mantiene y sólo cambia el resultado
a `InterruptedAcknowledged`. La reserva se libera. El mismo intento no se
puede confirmar de nuevo. Se cotejan otra vez los datos y, al reiniciar el
servicio, el historial y el log completos. El operador de la prueba actúa
sobre una base desechable. La recuperación de un caso real requiere una
decisión sobre sus efectos antes de confirmar.

La prueba de `sqlcut` también solicita `WRKJOB JOB(n)` mediante la
sesión autenticada de la consola. El ejemplo `runtime_client_probe`
selecciona la pestaña de registro con F11 dos veces. Dibuja la primera
y la última página en terminales de prueba de Ratatui de 80×24 y 132×27
con una fila reservada para el estado de la aplicación. El registro de
este caso cabe entre ambas páginas. El verificador reúne sus filas,
elimina la superposición y compara las palabras en orden con
`DSPJOBLOG`. Coteja número, UID, PID, resultado y ayuda de F1 antes
y después de reconocer la interrupción. Tras reiniciar se exige la
misma vista que tras el reconocimiento. Se guarda el detalle en
`batch_lifecycle`, en los campos `console_before`, `console_after` y
`console_restarted`. El [procedimiento de operación](../OPERACION.md#consultar-un-trabajo-interrumpido)
incluye la lectura de registros más largos.
