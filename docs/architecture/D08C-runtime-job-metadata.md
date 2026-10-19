# D08C — Metadata contextual de jobs durables

Contrato congelado en evidence/runtime-job-metadata-20261019/CONTRACT.md,
con enmiendas previas para herencia SBMJOB y log de cancelación. Base57e0b10da7b7e12dc4e7c585026eaa88ac7775d9,
árbole42ec747587e7d63957e24a5dcb6b1023487db8c,590 entradas; metadata71.

## Comportamiento

Con sesión autenticada, F4, ayuda y DSPCMD/WRKCMD proyectan el contrato durable:
WRKACTJOB sin filtros PID; WRKJOB/HLDJOB/RLSJOB/ENDJOB/DSPJOBLOG usan JOB numérico
persistente. ENDJOB expone OPTION, sin PID ni CONFIRM heredado. La metadata
legacy permanece intacta para contexto directo. La lista de parámetros del
backend se comparte con su validación; una prueba de conformidad cubre16 comandos.

Se incorporan al catálogo/aliases ocho operaciones ya implementadas por el
scheduler: HLDJOBQ, RLSJOBQ, CHGJOBQ, STRSBS, ENDSBS, CHGSBSD, RCVJOB y DSPJOBLOG.
No se añaden efectos ni facultades administrativas. RCVJOB exige confirmación
explícita; su ayuda pide revisar efectos y nunca reproducir el intento.
Sin runtime los aliases no buscan procesos PID como alternativa.

SBMJOB autenticado deja JOBQ/JOBPTY vacíos en prompting: hereda JOBD cuando existe,
o los defaults del backend QBATCH/50. Antes F4 inyectaba esos defaults incluso
con JOBD y cambiaba silenciosamente la cola/prioridad. Se conserva el contrato
legacy. La prueba nativa crea una cola propia y JOBD prioridad7 y verifica la
captura efectiva y ejecución de C, sin sustituir el backend por un mock.

DSPJOBLOG de un job cancelado antes de ejecución explica que no produjo salida.
Sólo se acepta archivo ausente cuando estado/result son Cancelled, sin proceso ni
session_binding. No crea log ni cambia el job; otros terminales sin salida siguen
siendo error. Esto corrige ENOENT descubierto por la primera prueba nativa.

## Validación local

Evidencia inmutable en evidence/runtime-job-metadata-20261019. Fixture privado
same UID, socket autenticado y C/CL compilados desde SRC; no contenedores,
instalaciones, PostgreSQL, host/cgroups ni credenciales nuevas. Se prueban44 checks
nuevos: definición/ejecución/control/cola/subsistema, cancelación y logs, JOBD,
CLI y CL, argumentos legacy rechazados sin efectos y reinicio sin replay.
La regresión de jobs por perfil conserva29 checks con schema71. La prueba de
RCVJOB verifica negativa en Queued: recuperación positiva de un intento
interrumpido no se ejecutó y no se acredita. PASS final:1051 Rust (649lib/74clc/9creador),90 Python, formato/build/Clippy,
terminal80x24 y RC local. Cinco unidades nuevas (tres lib/dos UI) dentro del total.
Los cinco hashes de binarios de ambas pruebas nativas coinciden después de RC;
no se repitieron sin necesidad. Gates y hashes en VALIDATION.json.

Se conservan los FAIL iniciales:24 checks anteriores a ENOENT, luego regresión
unitaria colocada inicialmente fuera de su módulo (error de compilación), corregida
sin cambiar contrato. La enmienda inicial decía25; CANCELLED-LOG-FAILURE-DETAIL.json
corrige el conteo a24 sin borrar el documento anterior. No se suman reruns.
La sonda UID Docker sigue NO EJECUTADA; runner local rechaza drivers excluidos.

## Límites y continuación

No toda metadata legacy está proyectada por contexto ni existen comandos dinámicos.
El nivel operacional de entradas preexistentes no equivale a certificación ISO.
MAXACT conserva el rango positivo u32 actual del backend; políticas/recursos
agregados siguen abiertos. No protocolo/storage/deps/lock nuevos. No aceptación
full/ARM64 protegido/UID ajena real/PG/ISO/persistencia física/reboot/Oracle.
PostgreSQL es la base vigente; Db2 sólo posibilidad futura. F05–F13 siguen
obligatorios; continuar backups/migración DTAQ y los demás requisitos independientes.
PR17 no contactado ni modificado; cuota actual desconocida bajo restricción de red.
Integración futura exclusivamente develop, sin main/tag/release.
