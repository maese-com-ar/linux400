# D05BC — Backup de mensajes y registro de esperas quiescentes

Actualización: [D05BK](D05BK-message-definition-backup.md) produce formato2 con
observaciones exactas de los MSGF referenciados por mensajes vivos y los exige al
restaurar. Formato1 queda soportado con cobertura `legacy-untracked`. El detalle
de formato1 y sus límites originales que sigue es histórico.

CLI `l400-message-backup capture/verify/restore` para el componente `.messages`,
sin checkpoint coordinado de PostgreSQL, jobs, spool, MSGF ni sistema. No migra
identidades, no repite aplicaciones/respuestas y no certifica instalación/full.
PostgreSQL continúa siendo la opción vigente; Db2 sólo futuro.

## Imagen y exclusión

Captura requiere Root y directorio privados del UID/GID operador actual, NSS
actual por UID real, QSYS y cada biblioteca/MSGQ referenciada con `*ALL`. No usa
perfil/Root de ambiente para conceder autoridad. Toma lease Root y luego lease
del componente mediante `.runtime.lock`; un runtime o Store independiente vivo
impide la captura. Un intent de catálogo pendiente falla sin recuperación.

Sólo `state.json`, `waits.json` opcional y lock existente. Archivos de datos
regulares privados0600, singlelink, NOfollow/NONBLOCK, inode/metadatos estables y
sin xattrs internos no soportados. Directorios0700 del operador; archivos extra,
symlinks/FIFO, permisos públicos y estado inconsistente fallan sin reparación.
La captura/verificación no abren Store: eso podría migrar snapshots o interrumpir
esperas. La exclusión es cooperativa, no una protección contra el propio UID
administrador que modifica archivos fuera del protocolo.

Formato1 JSON conserva los bytes UTF8 originales de mensajes/esperas como strings,
plataforma, observaciones boot/usernamespace/maps/NSS/grupos, perfiles y metadata/
ID/hash de MSGQ y bibliotecas.16MiB mensajes,4MiB esperas,48MiB paquete,1MiB atributos;
escaneo128 bibliotecas/16384 objetos y4096 sujetos/referencias. Límites fallan sin
truncar. Queue IDs ausentes/duplicados, wait-message refs incoherentes, tipo/ACL/
contenido/identidad o dominio cambiados se rechazan. MSGF independiente no se
incluye: el payload ya capturado permanece, reintento de definición sigue requiriendo
la MSGF autorizada actual. El resumen expone conteos/schema/hash, sin texto/keys.

Backup se publica sin clobber, con fsync de archivo/directorio y revalidación de
fuentes/catálogo/NSS. Verify exige SHA256 exacto revisado, formato, bounds y dominio
consistentes; el checksum no reemplaza una firma ni prueba integridad de todo el
sistema. Se rechaza JSON extra/no reconocido; whitespace JSON permitido no
constituye datos adicionales. No se ignora payload después de un objeto completo.

## Restore fresco y vínculo físico de esperas

Sólo `.messages` ausente en Root autorizado y catálogo idéntico restaurado aparte.
Se prepara un directorio privado, verifica bytes/dominio/catálogo, publica con
renameNOREPLACE anclado y fsync. No sobrescribe ni adopta historia. Error tras
publicación/sync incierto lo identifica y conserva el destino para inspección.

Mensajes conservan bytes, schema, IDs/next, severidad, reply/ACK/retirados y digests.
El registro de esperas guarda device/inode del directorio: restore explícito
actualiza sólo ese vínculo al nuevo directorio preparado. La rutina pura compartida
valida antes/después; todo otro campo/estado/counter queda idéntico. Normal open
sigue rechazando anchors viejos y marcando Waiting guardadas como Interrupted,
sin adoptar procesos ni reenviar aplicaciones. Ausencia de waits.json es ausencia
real: no se fabrica un registro vacío ni historial. La identidad lógica/NSS no se
remapea al actualizar ese vínculo físico.

## Validación

Nueve unidades nuevas: siete de componente (raw state/severity/dedup/allocator,
rebind, leases/no clobber, referencias/autoridad, corrupción/aliases y límites)
incluida preservación raw del snapshot8 nativo, y dos del validador de esperas (open estricto, rebind puro, interrupción posterior,
campos/duplicate/rango/capacidad). La Waiting de esas unidades es metadata
sintética; no se presenta como un proceso que sobrevivió a una caída.

`test_message_component_backup.py` prepara mensajes y un batch CL real con espera
finita, cierra runtime, captura/verifica/restaura en directorio nuevo y vuelve a
iniciar el servicio. Consulta autenticada, recibos retirados y siguiente número
comprueban no replay. También roots/Store locks, no clobber, metadatos/refs/hash/
permisos/intent pendientes y rebind sin alterar intentos. Resultado autoritativo,
conteos y hashes en evidence/message-component-backup-20261019/VALIDATION.json.
Core final1096Rust (690lib/75clc/9creador),90Python, formato/build/Clippy/terminal/RC
PASS;29checks nativos del componente y32de severidad, más chequeo real C/COBOL
glibc/herramientas de distribución PASS. El runtime y lib usados coinciden con
hashes finales; repetición por límites/legacy adicionales no suma cobertura.

Formato de mensajes9/esperas1/MSGF3, metadata74 y CABI/protocolo/deps/lock permanecen.
La nueva CLI se agrega al empaquetado y help check de toolchain; eso no equivale
a rootfs/ISO instalada. No contenedores/install/host/seguridad/credenciales/infra/
red/GitHub/uploads/main/tag/release en esta fase. PG actual, ISO completa, reinicio/
power-loss de sistema, ARM64 protegido/full/cgroups/otraUID/Oracle no aceptados.
F05/F09 completos y F06–F13 restantes siguen abiertos después del checkpoint.
