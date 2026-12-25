# Recorrido batch nativo con PostgreSQL sintético

## Control de trabajos después de STRSQL

Una vez abierta la sesión SQL, `SBMJOB`, `CHGJOB`, `HLDJOB`, `RLSJOB` y
`ENDJOB` requieren una conexión utilizable sin transacción en curso.
Con una transacción pendiente o fallida se conserva el estado y se
rechaza la orden antes del planificador. Consultar `WRKUSRJOB` y
`WRKJOB`, decidir entre `COMMIT` y `ROLLBACK` según corresponda y
revisar la cola antes de volver a enviar. Ante un fallo de validación
posterior se debe cotejar el historial y `DSPJOBLOG` antes de reintentar.

La comprobación de admisión se aplica al trabajo que emite la orden.
El planificador conserva sus comprobaciones de perfil, programa,
autoridad, límites y destino. El proceso batch usa su propio trabajo.
El llamador conserva su identificador y la conexión PostgreSQL original.
La creación, revisión y baja de clases y descripciones de trabajo usa
el mismo criterio de conexión inactiva. Se puede consultar la definición
confirmada con una transacción abierta. El catálogo sigue comprobando
autoridad, referencias y dependencias. No se amplía la admisión de rutas,
subsistemas ni recuperación manual de efectos inciertos.

Con `test_runtime_database.py --batch`, la cola se retiene antes de enviar
el programa. Se contrasta el identificador de transacción alrededor de
siete denegaciones y se provoca un error SQL para comprobar que la
transacción no se resuelva implícitamente. Después del rollback se
comparan número, prioridad, estado, proceso e inventario de trabajos.
La prueba instalada `installed_jobs_probe.py` repite estos controles
y observa un efecto FIFO único tras dos reinicios del servicio.

La prueba diferencia dos estados del ejecutor. Al observar el
`pg_sleep(5)` del trabajo en `pg_stat_activity`, `HLDJOB` debe avisar que
el servicio está ocupado y conservar `Running`. La variante `HOLD`
espera después cinco segundos en el programa C. Una vez terminada la
consulta y observado `IDLE_AT_SAMPLE`, se exige el acuse real de
`HLDJOB` y el estado `RunningHeld` antes de `ENDJOB OPTION(*IMMED)`.
El dato confirmado antes de la espera debe seguir en 41. El recorrido
ordinario termina en 42.

Con `--batch --long-batch` se comprueba también la consulta de
`L400DSPBUD` y la modificación del presupuesto con `L400CHGBUD`.
La publicación exige el trabajo SQL en reposo, la identidad vigente de
la cola, la autoridad y la confirmación habituales. El ensayo comprueba
la denegación dentro de una transacción y el saldo sin cambios.
Con un límite de 128 MiB sólo se admite el programa con clase.
La reserva de 64 MiB corresponde al espacio de direcciones declarado.

En la segunda variante larga, la consulta empieza después de 31 segundos.
Se comprueba que la conexión pertenezca al trabajo mediante su rol en
la base de laboratorio. Interrumpirla durante la llamada al servicio deja
el estado y el resultado en `Interrupted`. Antes de conciliar hay que
comprobar la salida del proceso, la desaparición de la conexión, la fila
confirmada en 51 y el PID en el historial. Se verifica la reserva pendiente
y se rechaza el acuse sin confirmar y desde el trabajo SQL.
En el laboratorio, una sesión de operación independiente y autorizada
revisa la evidencia y ejecuta `RCVJOB JOB(n) CONFIRM(*YES)`. El resultado
pasa a `InterruptedAcknowledged` y se libera la reserva. Se rechaza un
segundo acuse. El historial debe conservar la interrupción y los efectos
confirmados, sin reejecución ni cambios en la identidad del intento.

## Recorrido original y continuidad

Continuación [D05AD](D05AD-active-job-process-observation.md) corrige el panel para consultar WRKACTJOB y agrega mediciones/verificación al terminar. Las referencias siguientes al panel reutilizando WRKUSRJOB describen el checkpoint histórico.

Validación cloud del 2026-10-09; no certifica ejecución de este recorrido dentro
de la ISO, instalación, persistencia después de reboot ni perfil full.

El runtime admite `--database-config /ruta/privada/database.conf`, archivo
administrativo protegido con la conexión PostgreSQL. La sesión batch recibe su
propia conexión/job de la misma base configurada; no toma credenciales del
programa ni un socket de runtime suministrado por éste. CALL entrega un descriptor
autenticado al ejecutable catalogado, conservando UID y contexto admitidos.

Prueba reproducible desde la raíz, con los binarios userspace y examples/runtime_client_probe ya construidos y
Docker disponible:

```sh
unset L400_RUNTIME_SOCKET L400_RUNTIME_FD L400_ROOT L400_RUN_DIR L400_SPOOL_DIR
python3 scripts/test/test_runtime_database.py --batch \
  --bin-dir target/debug \
  --evidence output/validation/batch-database.json
```

El fixture crea directorios temporales privados, PostgreSQL identificado por
digest y sin red, conexión por Unix socket, password aleatorio exclusivamente de
prueba y archivo de configuración0600. Verifica SCRAM efectivo. No usa bases ni
credenciales del usuario; termina el runtime y elimina su contenedor/directorios
al cerrar. El JSON sólo conserva resultados, identidades y evidencia sintética.
No sustituye una configuración PostgreSQL de la distribución.

`runtime_batch_database_probe.py` crea un PF `QGPL/BATCHDB` con una fila inicial0,
guarda fuente C en `QGPL/BATCHSRC`, compila `QGPL/BATCHPG` mediante CRTPGM y envía:

```text
SBMJOB CMD(CALL PGM(QGPL/BATCHPG)) JOB(DBDEMO)
WRKACTJOB
WRKJOB JOB(<número devuelto>)
DSPJOBLOG JOB(<número devuelto>)
DSPPFM FILE(QGPL/BATCHDB)
```

El ejecutable requiere descriptor heredado y UID no-root, imprime su PID/UID,
ejecuta UPDATE, `SELECT pg_sleep(5)` y otro UPDATE mediante RUNSQL del servicio.
La sonda exige Running con PID real y UID del remitente en WRKACTJOB, Completed,
marcas nativas en joblog, valor42 visible desde otra sesión y desaparición de la
lista activa. Conserva la fila activa, historial, log y resultado en JSON.
La sonda captura además el panel real que abre WRKACTJOB en80×24/132×27 y
contrasta su PID con la fila activa. El panel reutiliza actualmente WRKUSRJOB para
su listado; la consulta WRKACTJOB del servicio conserva su filtro de jobs activos.
La pausa acotada hace observable el job; no hay shell sintética ni ejecutor fake.

Evidencia local: PostgreSQL18.6,44 comprobaciones del fixture completo aprobadas;
recorrido batch10.864s, UID1000, PID391914, sesión batch distinta, valor42.
El primer intento fue rechazado correctamente por colisión entre nombre de PF y
PGM; la sonda usa BATCHPG separado y preserva el fallo inicial.

Límites: SBMJOB sólo admite CMD(CALL PGM(...)), programas catalogados/autoridades
vigentes; CALL tiene máximo30s y las clases pueden reducirlo. No admite jobs de
duración libre, comandos arbitrarios de shell ni eliminación de los límites.
El builder copia l400-runtime, pero no lo arranca ni exporta L400_RUNTIME_SOCKET
en el perfil generado; la consola por defecto no conecta todavía ese servicio.
La ISO no incluye una base PostgreSQL preparada ni este programa de muestra
catalogado. Un ISO build exitoso no prueba esta integración dentro del guest.
La prueba de Sign On/menu TCG es independiente y debe tener resultado terminal.

## Estado de integración live opt-in (2026-10-10)

GRUB agrega demo PostgreSQL efímera seleccionable (hotkey d) y mantiene live
default. Fixture compartido sólo live/dev-degraded/QSECOFR UID0 en /run;
PostgreSQL de paquete como postgres, sin TCP, admin peer y roles job SCRAM del
runtime; sin credenciales operativas nuevas. Compiler config root-owned600 es
asset /opt/l400/live-demo-toolchain.json, no se relaja trusted() ni permisos de
/run. El C de demo exige worker nobody, grupos vacíos y no_new_privs; submitter
sigue QSECOFR. CALL y compile conservan30s. Nunca modificar runtime a root para
acomodar una expectativa de sonda.

CI fuente adf9d67/38010042737: Tests+smoke y live default Sign On/menú success;
demo failure antes de Sign On, initdb no puede abrir /dev/null como postgres.
La marca failed conserva primer log redacted y prohíbe inicialización/replay.
No SQL guest, ejecución C ni job activo aceptados. Fuente anterior e028/ef mostró
sólo errores secundarios por reinicialización; evidencia conservada, no ocultada.
Cambio propuesto para null0660→0666 sólo guest efímero exacto/guarded no aplicado;
requiere decisión del padre por restricción de seguridad. Modo0660 esperado de
mdev no fue stat observado. Resume describe patch,4tests mock y recuperación.
Instalación/reboot/full permanecen separados; las46 comprobaciones cloud y las
capturas80/132 anteriores no se transforman en evidencia guest.
