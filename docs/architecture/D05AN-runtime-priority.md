# D05AN — Prioridad RUNPTY de ejecución nativa

Implementación original R05/F05 desde7e0b5772c468cdfd12aba84427822f219bc56e99.
JOBPTY ya ordenaba por prioridad/FIFO; RUNPTY estaba ausente. Contrato previo,
baseline y resultados nuevos separados en evidence/job-run-priority-20261019.

## Clase y ejecución

L400CRTCLS/L400REVCLS admiten RUNPTY(1..99|*INHERIT). Menor valor significa mayor
prioridad relativa. El subconjunto Linux/400 usa nice0..19 mediante
ceil((RUNPTY-1)*19/98):1→0,50→10,99→19. Los99 valores comparten20 niveles; no
equivalencia IBM, realtime, timeslice o garantía CPU agregada. Omitir en creación
es *INHERIT: conserva nice del launcher, sin inventar RUNPTY. Omitir en revisión
conserva el campo anterior; *INHERIT explícito lo limpia. Definiciones inmutables.

Sólo el hijo de CALL recibe el ajuste después del cambio de identidad cuando
corresponde y antes de exec. RUNPTY explícito admite SCHED_OTHER/SCHED_BATCH.
Se verifica el valor real tras setpriority. No se modifica nice del daemon/
cliente, scheduler policy, capacidades, credenciales, cgroups o seguridad del
host. Si nice heredado supera el target, falla aun con launcher privilegiado:
no boost. Hay preflight de lectura y comprobación después del fork, sin fallback
o reintento. *INHERIT conserva el camino legacy sin syscalls nuevos de prioridad.

## Captura, rutas y formatos

CLS v4 exige run_priority presente/válido; v1..3 lo rechazan. Conserva CPU/AS y
TIMEOUT hasta120 segundos. Clear genera versión legacy apropiada a límite y
lineage. JOBD mantiene versión/pin CLS por nombre/ID/SHA. ExecutionPolicy captura
RUNPTY y se revalida antes de binding y cada CALL, incluidos anidados, sin refresh.
Una ruta toma la clase ganadora, incluso si *INHERIT reemplaza una base explícita.
RTGE v2 exige prioridad; v1 exige ausencia. RoutingRule lleva el campo y comprueba
el contenido capturado; no lo descarta ni cambia de ruta al fallar.

Scheduler v13 conserva el campo en jobs/templates. v12 y anteriores con valor
efectivo se rechazan antes de migrar; sin él conservan ausencia, IDs, secuencias
y estados, migrando a13. Activos al reabrir siguen Interrupted, sin adopción/replay.
Metadata63 documenta RUNPTY/defaults; ABI pública C/COBOL, protocolo, tipos/índices
de objetos y catálogo no cambian. DSPCLS/DSPRTG muestran JSON por vistas existentes;
snapshot de soporte conserva policy y refs. Target nice no se presenta como
medición posterior ni se inventa log operacional completo. JOBPTY/holds/cupos no
cambian y aging sigue pendiente. Autoridad y revisión ID/DIGEST/CONFIRM se conservan.

Errores de definiciones mantienen su código: rechazo baseline de parámetro
desconocido CPF9898, diferente de CPF0006 de fuente CL. Kernel/preflight conserva
error de CALL/spawn antes del programa; no se remapean todos los fallos a CPF0006.

## Evidencia y límites

Baseline con servicio/jobs reales: ocho checks, prioridad10 antes que70, FIFO
entre iguales, Held prioridad1 excluido hasta release, efectos en DTAQ y un slot.
RUNPTY rechazado sin publicar clase. Ausencia de aging es inspección estática:
no hay tiempo/crédito y la clave es (priority,number); no se ejecuta algoritmo ausente.

Siete unidades nuevas:99 valores monotónicos, hijo aislado sin boost, snapshot/
migración/smuggling de templates, clase/revisión/clear y clase ganadora sin refresh.
964 Rust (59 clc),89 Python, build offline, Clippy, terminal80x24 y peers negativos6 PASS.

test_job_run_priority.py:30 checks con C real consultando getpriority/getuid y
fallando si difieren: nice0/10/19/herencia, CALL anidado, daemon intacto, revisión
afectando sólo admisiones nuevas, cambio de bytes rechazado por digest antes del
programa, clear y routing. Un runtime privado nice5 rechaza target0 sin lanzar;
clear hereda nice5 tras reinicio. Sólo esa instancia de fixture se deprioriza,
nunca el host. Nativo usa SCHED_OTHER; SCHED_BATCH se admite en código y no tiene
nueva calificación nativa. No se suben privilegios para probar.

C buffer API cachea resultado anidado y no imprime dos veces stdout. Su éxito
se verifica por assert nativo de nice, código0 e historial depth1/CPF0000. Primer
fixture esperaba dos copias: fallo conservado y corregido. Otro asumía CPF0006
en definiciones y se ajustó al CPF9898 observado. Primer build omitió campo nuevo
en literal de test: corregido. Sin FAIL final. RC/DDS67/smokes/backup frío/upgrade
PASS sin sumar repeticiones; BPF sin linker y QEMU omitidos.

No califica aging, recursos/cgroups agregados, nice negativo, operación/migración
real, multiusuario entre namespaces, PostgreSQL nuevo, ARM64 protegido, rootfs/
ISO/instalación ni persistencia/disco/reboot. F05/G05 continúan abiertos.
