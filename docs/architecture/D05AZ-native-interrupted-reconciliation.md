# D05AZ — RCVJOB positivo tras caída real del runtime propio

Base197459f38e94b03be29cd805f179fe130afe3b87,
árbolc78668da9aba237fa5b33ad69391ec34c46600ad,600 entradas. Contrato congelado y
corrección de fixture en evidence/rcvjob-positive-local-20261019.

PASS acotado:20 verificaciones nativas same UID. C compilado desde SRC deja un
efecto DTAQ keyed durable y permanece activo; MAXACT1 mantiene otro job pendiente.
Se verifica PID/UID/boot/start ticks reales, se termina sólo el runtime Popen del
fixture con SIGKILL y el kernel termina su C mediante PDEATHSIG existente. El
harness adopta/recoge ese hijo preciso; PR_SET_CHILD_SUBREAPER es temporal sólo
en el proceso de prueba, sin host/security/identidad/namespaces/acceso persistente.
Flag antes/durante/después0/1/0. PIDs/status9/-SIGKILL, reap y cleanup exactos en recibo.
No se señalan procesos ajenos ni se fabrica estado de scheduler.

Al reiniciar, el intento conserva número, proceso/bindings e historial como
Interrupted, sin inferir salida. La incertidumbre bloquea el otro job. Se inspecciona
por peek el efecto original, confirmaciones ausente/*NO no mutan, y RCVJOB con
*YES cambia sólo resultado a InterruptedAcknowledged sin reencolar. Después el
pendiente ejecuta C una vez. Repetir ACK falla sin cambio; otro restart conserva
resultados y conteos, sin replay. No exactly-once de aplicación ni efectos remotos.

FAIL separado y pendiente F05: stdout de un C activo está en temporal CALL y no
aparece aún en DSPJOBLOG; ante caída abrupta permanece fuera del log durable.
La primera corrida falló antes del crash por asumir stdout live ya implementado.
No se suaviza ni se declara resuelto ese requisito: la corrida corregida usa el
historial durable CALL/SNDDTAQ para RCVJOB y registra explícitamente FAIL de stdout.
Captura el texto/hash del fd1 del C propio antes de limpiar sólo su directorio
CALL cerrado/identificado. El cleanup inicial antes del crash fue corregido para
distinguir reap normal por runtime de reap adoptado del harness. Originales intactos.

No cambios de implementación productiva ni binarios;1059 Rust/90Python, core/RC
anteriores se heredan con fuentes/lock/hashes iguales y no se repiten. La nueva
prueba/compilación C no acepta ISO/full/PG actual/ARM64/cgroups/otra UID/powerloss/
reboot/Oracle. PostgreSQL vigente; Db2 futuro. Reserva256MiB, bases y48 archivos/
44checkpoints preservados. Sin contenedores/install/host/security/credenciales/
infra/red/GitHub/uploads/main/tag/release.

Continuación inmediata: implementar salida batch durable antes de perderla por
caída, manteniendo límites, binding y rechazo seguro; no trasladar a v2. Resto
original F05–F13 obligatorio; este resultado no acepta G05 ni es punto de parada.
