# Recorrido batch nativo con PostgreSQL sintético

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
