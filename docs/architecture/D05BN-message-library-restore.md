# D05BN — Restore de bibliotecas referenciadas y mensajes

La brecha F05/F09 elegida en el inventario impedía recuperar mensajes si faltaba
la biblioteca de una MSGQ/MSGF capturada. El paquete formato2 ya contiene sus
atributos, pero D05BM exigía restaurarla por otra vía. `restore --restore-libraries`
permite reconstruir bibliotecas privadas referenciadas y los objetos de mensajes
seleccionados. QSYS debe estar restaurado independientemente y coincidir.

## Contrato selectivo

`--restore-libraries`, `--restore-msgq` y `--restore-msgf` son opciones independientes.
Una biblioteca ausente requiere además las opciones correspondientes a cada objeto
referenciado que contiene; no se infieren. El restore sin opciones y los formatos
anteriores conservan su contrato. La recuperación optativa requiere formato2,
raíz fría privada y mismo dominio boot/NSS. Sólo admite UID/GID actuales, bibliotecas
0700, carriers vacíos0600 y atributos user.l400; no chown/chmod, ACL, SUID/SGID,
capabilities ni labels importados. Valida IDs, tipo/atributo, propietario, versión
de datos, fechas/texto y proyección de autoridades; exige *ALL actual.

Se crean **envoltorios de biblioteca con sólo los objetos referenciados capturados**.
No es SAVLIB. Otros objetos, fuentes o programas no incluidos en el paquete no se
inventan ni se copian. La prueba nativa conserva una fuente no capturada en la
biblioteca original apartada por el fixture y verifica que no aparece en la
reconstruida. Las bibliotecas ya presentes y objetos ajenos no se modifican.
Carriers MSGQ sin bytes capturados/no vacíos continúan fuera de esta recuperación.
IDs encontrados en otra biblioteca/ruta/tipo, destinos ocupados o metadata divergente
se rechazan sin adopción ni reparación. QSYS ausente bloquea, nunca se reconstruye.

## Publicación y recuperación

Prepara los envoltorios de biblioteca bajo staging privado y los carriers necesarios
dentro de ellos; faltantes en bibliotecas existentes se preparan aparte. Retiene FDs
e identidades físicas, revalida el paquete/catálogo/dominio y después el inventario
exacto de cada biblioteca staged, atributos y *ALL. Un hijo no capturado inyectado
por el fixture después del callback se rechaza antes de publicar.

Un intento versión1 `RSTMSGLIB` mueve cada subárbol preparado, luego los carriers
para bibliotecas existentes y finalmente .messages. Conserva el binding de esperas
al inode del directorio movido. Audit usa UID/perfil OS reales y job offline32ceros;
DSPAUD lo admite. Pending conserva el árbol completo de staging y exige recovery.
El arranque normal completa intents antes de abrir mensajes. Sin bibliotecas nuevas
conserva los intents RSTMSGQ/RSTMSGF previos. No cambia el motor/schema del journal,
metadata82/policy2.6/tipos/parser/C ABI/MSGF1..3/mensajes9/esperas1 ni Cargo.lock.

Es roll-forward cooperativo, no atomicidad multirename frente al host ni prueba de
powerloss. No coordina DB/jobs/spool, otras bibliotecas/objetos ni sistema instalado.

## Evidencia local

PASS1208Rust/125Python/fmt/build/Clippy estricto/terminal.21tests del módulo backup,
cuatro nuevos: cierre selectivo/objetos existentes y ajenos; metadata/ID/QSYS;
replay con biblioteca y carrier de otra biblioteca en cada límite; inventario
staged y conservación del árbol con pending. No fallos de gates de producto.
52checks nativos CLI/C/CL/MSGF1..3/UTF8/espera batch finita, flags, conflictos,
metadata, fuente no capturada, IDs/bytes/fechas/autoridades, esperas, reintentos,
contador, DSPAUD y reinicio; cuatro cortes sintéticos con daemon real e idempotencia.
223regresiones:62D05BM/44D05BL/34backupMSGF/29backupmensajes/23CRTMSGQ/31audit.
RC local compuesto9.770sPASS: core aceptado sin cambios reutilizado, Rustdocs y
funciones RC restantes. eBPF omitido por bpf-linker ausente; QEMU/ISO no ejecutados.

23artefactos nativos restaurados por bytes/modos/SHA, ZIP55442726bytes SHA
502e01b55cbc1cf6aa1ff9a0a74d379411b92c498e64a8173df28f1084c9f3cd,
requiere fullBH7886539d86ec29304ed0bb46a716049bf78b0df601015431f9f78afd3e780d3b.
Sin raw intermedio;23modificados/0reusados, sin ahorro de payload atribuido.
Fuente: procedimiento de cierre sobre fullbase ae4+delta Git; el registro externo
conserva clone/fsck/blobs/modos/SHA y35tests del helper desde el checkout restaurado.

## Presupuesto y preservación

Antes del código se acreditaron79MiB workspace(56nativos/4fuente/3aux/16buffer) y
880MiB tmp, además de reservas256/512MiB. Se recuperaron52662272bytes netos workspace:
363rmeta de98paquetes/versiones del target antiguo, regenerados offline y fuentes
.crate verificadas; exact recovery por SHA/modo y leases readonly/lockCargo antes
de retirar. Archivo9563056bytes SHA
7f6b100516d033185a121b43a97d4b85356e529ddd3ccb8d57dbf7883bb71c0a conservado en
/tmp/linux400-message-library-retained-cache-1dclo853/; es recuperación opcional de
caché derivada, no base de recuperación del producto. Las114bases/archivos anteriores
permanecen en workspace.85raw duplicados D07AG/D05BL/D07AD/D07AE verificados retirados,
1031417856bytes tmp, conservando archivos/bases/manifests/pruebas.729copias nuevas
de staging retiradas tras recovery; sus119484416bytes no se cuentan doble.
El primer check aislado se detuvo por guard256MiB; se liberaron41copias adicionales
y se reanudó el mismo target hasta PASS. Se corrigieron antes de borrar los conteos
20/21 y el nombre libmd5 del paquete md-5, reutilizando359copias comprobadas y
agregando sólo4. Logs/pruebas preservados; sin /proc, permisos o señales ajenos.

F05–F13 siguen parciales según inventario, sin alcancev2. No aceptación protegida
ARM64/RestrictSUIDSGID/full/LSM/ZFS/cgroups/UID ajeno/PG actual/Oracle/LLVM/QEMU/ISO/
install/persist/reboot físico/soak/powerloss.54originales faltantes siguen faltantes.
GitHub REST/publicación WIP funcionaron el20/10; revalidación de cuota/API/remoto
antes de publicar esta tanda. No billing403, capacidad paga ni CI manual. Sólo
WIP existente/PR17draft/develop; sin main/merge/force/tags/release/deploy/Andrex,
credenciales nuevas ni cambios de seguridad del host.
