# D11J — Probes preparados de concurrencia/COMMIT, Andrex22/10/2026

Candidato de negocio preservado: D11I firmado
`d143528973012e5032fa7efadff608aa9574fe3c`, con antecesores D11G/H y D11F6673044.
Este bloque sólo prepara harness/evidencia. **No se ejecutaron carreras, cortes,
compiladores C/Rust, runtime, sockets, PostgreSQL o reaperturas.** RENT ocupa la
franja pesada desde04:38UTC, según actualización de coordinación. No hay nuevo resultado integrado ni push.

## Entregables

- order_entry_fault_sources.py: verifica árbol productivo exacto del SHA, rechaza
  fuentes productivas sin seguimiento y genera nueve C de laboratorio (3 fuentes
  por3 barreras), con el texto original como un span exacto y hashes registrados.
- order_entry_fault_support.py: oráculo independiente de filas/cantidades/Decimal,
  contratos fijos de casos y validadores de procesos/backends/efectos/persistencia.
- test_order_entry_faults.py: probe optativo inicial o reopen sólo lectura;
  reservado ORDPROBE nuevo y prefijo J de datos aislados, sin adoptar parciales.
- test_order_entry_fault_observations.py:30 métodos Python con evidencia sintética.
- test_runtime_database.py: conecta la opción al laboratorio PG existente y a sus
  tres reaperturas; no altera servicios del host, límites ni fuentes productivas.

Fuentes C/CL, instalador Rust, core/ABI/manifests/locks siguen idénticos a d143528.
No se usa LD_PRELOAD, cambio de FD/credencial/autoridad o hook del runtime productivo.
El generador define una envoltura del ABI l400_command_buffer: antes de STRCMTCTL
calienta/observa su backend, y en la barrera elegida publica PID nativo, UID y PID
PG en DTAQ propia. Una cola GO sólo admite token G con WAIT10; no amplía los30s
batch ni lock_timeout2s. DTAQ es barrera de laboratorio independiente de SQL, no
parte de una nueva transacción distribuida. Los C generados **no están compilados
ni comprobados por un compilador todavía**; sólo se validó el generador Python.

## Evidencia que exigirá cada carrera

Once casos fijos: alta duplicada; misma revisión de edición; edit/cancel;
edit/close; cancel/cancel; close/close; cancel/close; RID duplicado; dos pedidos
por una existencia; edición simultánea de cliente y de artículo. Total22 workers.

Dos WRKJOB Running/CURRENT con NUMBER/PID distintos, UID propio y contexto PG,
coincidentes con los PID nativos anunciados por los C. Dos PID backend distintos
se observan después en pg_blocking_pids, con grafo cerrado hacia el bloqueo que
mantiene nuestra sesión, directo o detrás del otro worker. No valen dos etiquetas,
una sola conexión/backend, PIDs externos, reconexiones o un job terminal previo.
Calentamiento antes de tomar lock; contención observada máximo1,5s antes de soltar,
sin aumentar timeouts. Error/denegación/timeout aborta y conserva evidencia sin retry.

Tras release: mismos NUMBER/UID/contextos y resultados terminales. Sólo fallos de
negocio/23505 explícitos del caso; no convertir transporte, timeout o55P03 en éxito.
Los dos cancel/cancel y close/close deben completar por replay; los demás exigen
un ganador y un conflicto conocido. El oráculo calcula todo el snapshot esperado
(desde cantidades/Decimal, sin interpretar SQL emitido): no sólo stock final.
Así se detectan doble movimiento, recibo/estado erróneo o modificación ajena.

## Cortes alrededor de COMMIT

Dieciocho casos: BEFORE y AFTER para alta/edición de pedido, alta C/A, edición C/A,
recepción, cancel y close. Cada worker incorpora exactamente la fuente de negocio
seleccionada; no pasa por el driver CL. El circuito secuencial anterior sí prepara
C/CL reales. No se amplía la aplicación para inyectar fallos de producción.

BEFORE detiene antes de enviar COMMIT. Se exige XID ExclusiveLock real de ese
backend y snapshot confirmado anterior sin efectos visibles. AFTER detiene después
de recibir COMMIT exitoso en la envoltura y antes de devolverlo a la aplicación:
no XID activo y snapshot confirmado exacto del oráculo, sin ack de aplicación.
No es corte durante envío/ejecución de COMMIT, pérdida del ack en transporte,
powerloss ni kill del runtime dentro de COMMIT; esas fronteras no quedan probadas.

Sólo se permite ENDJOB *IMMED del NUMBER recién sometido, con PID/UID/CURRENT
revalidados inmediatamente antes; nunca os.kill a PID/servicio externo. Debe quedar
Ended/Signal(9), sin ack nativo de negocio, sin XID vivo. Snapshot posterior debe
ser exactamente el anterior (BEFORE) o el efecto único íntegro (AFTER). No se
reintenta automáticamente ni se reparan los datos de estos casos. Antes de reabrir,
las18 decisiones siguen tal como resultaron del corte, incluidos efectos ausentes.

## Persistencia y candidato

El wrapper registrará SHA256 de siete artefactos públicos exactos (runtime,
bootstrap, l400cmd, instalador, c400c, clc, libl400.so), nunca config/password/env.
Esos hashes se revalidan en cada fase junto al SHA productivo y los hashes de las
nueve fuentes generadas. Esto congela los archivos usados; no demuestra por sí
solo que un binario provenga del SHA: build/gates/proveniencia quedan pendientes.

Reopen compara todos los ocho PF/16 IDs de ORDAPP,12 IDs de ORDPROBE,40 workers
con NUMBER/UID/STATE/RESULT/SESSION/COMMAND/PG/JOBQ y contenido de logs. Revalida
los11+18 proofs, cobertura única, cada fixture y efecto en una cadena completa de
snapshots hasta el baseline final. No se aceptan reportes incompletos o reetiquetados.

Cada fase compara SO_PEERCRED con la fase anterior, mismo UID/GID y nuevo PID;
la historia exige PIDs no repetidos. Una reconexión al mismo proceso falla aunque
sea distinto del proceso inicial. Las reaperturas son sólo lectura y no reejecutan
operaciones. El wrapper usa reopen orderly, runtime-kill y PG-kill existentes de
su fixture. Con faults, los snapshots se comparan contra el baseline posterior a
los faults; no contra el baseline secuencial anterior a los nuevos datos J.

## Verificación real y siguiente batería

PASS30 métodos Python offline finales en0,093s, AST de cinco scripts y diff.
El pase previo de esos mismos30 en0,120s no se suma. La revisión final excluye
sólo README de documentación al comprobar el árbol productivo; no omite C/CL,
Rust, ABI, manifests o locks. El primer commit firmado5dcfa49 queda preservado. Los27 del
primer pase son subconjunto de esos30, no se suman. Incluye evidencia positiva
sintética y rechazos por mismo proceso, backend/PID duplicados, identidad ajena,
lock externo, terminal sustituido, efecto doble, ack existente, XID persistente,
cobertura incompleta, cadena desconectada o logs alterados; Decimal exacto y
fuentes productivas d143528 inalteradas. No ejecuta compilador, socket o servicio.
Los72 C/RPC de D11I siguen históricos, no se repitieron ni se suman a estos30.

Al liberar la franja actualmente ocupada por RENT: comprobar recursos/toolchains; build
userspace targeted jobs1 y gates rápidos obligatorios; congelar los binarios del
mismo candidato; ejecutar en una raíz nueva y con logs nuevos:

```text
PYTHONDONTWRITEBYTECODE=1 python3 scripts/test/test_runtime_database.py \
  --bin-dir SDK --toolchain-bin-dir SDK --call --order-entry \
  --order-entry-faults \
  --order-entry-candidate d143528973012e5032fa7efadff608aa9574fe3c \
  --evidence NUEVO.json
```

Es comando **preparado/no ejecutado**. --order-entry-faults exige el candidato
exacto y --order-entry; el flag anterior requiere --call/evidencia nueva. Cualquier
fallo conserva JSON/log/IDs, sin auto resubmit ni cambios de cuotas. El fixture es
descartable y sus directorios temporales tienen el lifecycle ya existente; los
reportes serializan los estados para inspección, no son un SAVSYS recuperable.
Después corregir fallos reales y pasar regresiones afectadas/RC antes de push.
No repetir el fixture por una denegación ni usar destinos alternativos para evadirla.

Bloque listo para iniciar la calificación cuando corresponda, sin atribuir éxito
nativo. C inyectado, APIs, locks/ENDJOB, artefactos y duración todavía pueden fallar
en integración y requieren corrección. No abrir UI/RPG/PRTF/recovery más amplio,
ISO/ARM64/full/cgroups/multiUID/Oracle ni nuevos servicios. Commits/bundles previos
se conservan; no push/merge/tag/CI ni descripción PR/Actions denegados reintentados.
