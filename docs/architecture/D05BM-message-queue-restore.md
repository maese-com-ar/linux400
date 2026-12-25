# D05BM — Recuperar MSGQ referenciadas junto con mensajes y MSGF

Continuación: [D05BN](D05BN-message-library-restore.md) permite recuperar de forma
optativa envoltorios privados de bibliotecas referenciadas. Con sólo las opciones
MSGQ/MSGF de D05BM sigue requiriéndose su restauración independiente. QSYS permanece
independiente en todos los recorridos.

El inventario F05/F09 dejaba pendiente restaurar MSGQ antes del componente de
mensajes. El paquete formato2 ya conserva sus IDs, metadata y hash del carrier.
Este incremento permite recuperar las MSGQ ausentes cuyo carrier vacío puede
acreditarse, sin agregar formato ni inventar bytes no capturados.

## Uso y límites

`l400-message-backup restore --restore-msgq` recupera sólo las MSGQ referenciadas
faltantes. Se combina con `--restore-msgf` cuando también faltan definiciones.
Ninguna opción implica la otra. El restore sin opciones sigue siendo estricto;
formato1 mantiene su soporte anterior y no admite recuperación optativa de catálogo.
QSYS y las bibliotecas deben estar restaurados independientemente y coincidir.
Se incluyen referencias de mensajes vivos, recibos retirados, retención y esperas,
no todas las colas de un sistema. Las definiciones siguen limitadas a mensajes vivos.

Para crear una MSGQ faltante exige hash SHA256 del carrier vacío y tamaño lógico0.
El paquete guarda un hash, no bytes de carrier: si no es vacío, se rechaza sin
publicación final. Una cola existente exacta, incluso con carrier no vacío, no se
recrea. Se preservan IDs lógicos, atributos, autoridades y fechas capturados; sólo
los objetos ausentes adquieren inode nuevo. Catálogo incompleto o divergente,
destino ocupado, symlink/hardlink o ID encontrado en otra ruta/tipo no se adoptan.

Se exige raíz fría privada, mismo boot/NSS y UID/GID físicos actuales, modo0600 y
atributos user.l400. Antes de publicar valida tipo/atributo MSGQ, ID, owner, tamaño,
versión de datos, fechas, texto y proyecciones de autoridad; exige *ALL actual y
revalida con FDs retenidos. Metadata antigua incompleta o autoridades no soportadas
requieren restauración independiente; no se reparan ni se adopta otra identidad.
No chown/chmod, bits SUID/SGID, ACL, capabilities o labels de seguridad importados.

## Journal y recuperación

Reutiliza el staging privado y el journal versión1 de D05BL. Un intento RSTMSGQ
si hay colas faltantes mueve los carriers necesarios y finalmente .messages.
Si no falta ninguna MSGQ conserva el intento RSTMSGF previo. Las esperas conservan
su binding al inode del directorio movido. Arranque normal recupera intents antes
de abrir mensajes; pending conserva staging y exige recuperación. DSPAUD muestra
UID/perfil OS reales y job offline de32ceros. No cambia el esquema de journal,
metadata82, policy2.6, tipos/parser/C ABI, MSGF1..3, mensajes9 ni esperas1.

Es roll-forward cooperativo del catálogo. Las reconstrucciones del journal en
fixtures ejercitan el daemon real, no cortes físicos ni atomicidad multirename
frente a observadores del host. No cierra SAVSYS, bibliotecas, otros objetos,
coordinación con DB/jobs/spool, migración entre hosts ni aceptación instalada.

## Evidencia y cierre

PASS1204Rust/125Python/fmt/build/Clippy estricto/terminal;17tests del módulo backup.
Tres unidades nuevas cubren combinaciones MSGQ/MSGF ausentes y existentes,
carrier/metadata/tipos no admitidos y replay en cada Move con Service::bind real.
El fixture de MSGQ no incluía texto: se completó como CRTMSGQ, sin relajar guards.
La nueva prueba nativa omitía MSGTYPE en mensajes inline: se corrigió el fixture;
runtime intacto. Logs de fallos iniciales y fmt previo quedan preservados.

62checks nativos PASS: CLI/C/CL/MSGF1..3/UTF8/espera batch finita, catálogo mixto,
flags independientes, IDs reubicados/incluso otro tipo, conflictos/metadata
insegura o incompleta, biblioteca divergente/pending, datos/autoridades/fechas
exactos, inode nuevo sólo para ausentes, espera rebind, retry/allocator/DSPAUD y
reinicio. Incluye MSGQ referenciada sólo por recibo retirado y cinco reconstrucciones
sintéticas de journal con replay real e idempotencia. No son cortes físicos.
161regresiones:44D05BL/34backupMSGF/29backupmensajes/23CRTMSGQ/31audit.
RC local compuesto9.774sPASS:core actual aprobado reutilizado con entradas
verificadas, Rust doc tests y funciones RC restantes. eBPF sin bpf-linker y
QEMU/instalación no ejecutados.

Se preservan código, historia, fuentes anteriores, evidencias únicas, bases y
todas las cadenas. Antes de editar se acreditaron80MiB de presupuesto workspace
y880MiB tmp además de reservas256/512MiB. La limpieza acotada retiró132rmeta de
31paquetes de un target antiguo tras regeneración offline, fuentes .crate por
SHA, recuperación exacta y leases readonly bajo lock Cargo. Archivo conservado
9016884bytes SHA3f91cff0f4124b4c3eea816fb1d22c0aaff786a14d9d665ada7f0ae57110c79b.
Se recuperaron55087104bytes netos workspace antes de editar. Se retiraron44copias
raw D07AF/D05BK verificadas,524750848bytes tmp, conservando fulltar/ZIP/fullBH,
manifests y pruebas de recuperación.267copias nuevas de staging recuperables se
retiraron después; sus139206656bytes no se cuentan dos veces como ahorro neto.
El panic inicial de Cargo al seleccionar dos dependencias de macros quedó
preservado: se excluyeron esos candidatos y el subconjunto restante pasó offline.

23artefactos propios congelados y restaurados por bytes/modos/SHA; incremento
nativo55436580bytes SHA222b3d5073e30816066a9269d358e1a82e477349d53b7868e7ac8f4230086a48,
requiere fullBH7886539d86ec29304ed0bb46a716049bf78b0df601015431f9f78afd3e780d3b.
No se creó snapshot raw intermedio.23archivos modificados/0reusados: no se
atribuye ahorro de payload inexistente. El checkpoint de fuente usa fullbase ae4
más delta de Git; el registro de cierre externo conserva clone/fsck/blobs/modos/
SHA y35tests del helper desde el checkout restaurado. Conservar ambas bases,
los incrementos y pruebas originales; los raw retirados son rutas históricas.

F05–F13 siguen parciales según inventario. No se ejecutaron ARM64 protegido,
RestrictSUIDSGID real, full/eBPF/LSM/ZFS/cgroups, UIDs ajenos, PostgreSQL actual,
Oracle, QEMU/ISO/instalación/persistencia/reinicio físico ni LLVM opcional.
GitHub/API/cuotas/auth/fetch/push/PR/CI siguen suspendidos por401: cuotas desconocidas,
PR17 draft/develop último verificado, actualización pendiente no intentada.
Todo en este Cloud; sin Andrex, main, merge, force push, tags, release, despliegue,
credenciales nuevas ni cambios de seguridad del host.54originales ausentes siguen
sin recuperarse. No alcancev2.
