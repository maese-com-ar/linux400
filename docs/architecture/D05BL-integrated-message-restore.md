# D05BL — Recuperación conjunta de MSGF y mensajes

Continuación: [D05BM](D05BM-message-queue-restore.md) añade `--restore-msgq`
para carriers vacíos acreditados y faltantes. El requisito de MSGQ independientes
que sigue describe el alcance original de D05BL; las bibliotecas siguen siendo
independientes en ambos recorridos.

D05BK guarda los MSGF usados por mensajes vivos, pero exigía restaurarlos por
otra vía antes de `.messages`. Ahora `l400-message-backup restore --restore-msgf`
permite recuperar los MSGF referenciados ausentes y el componente de mensajes en
un intento del journal existente. Cierra ese parcial F05/F09 del inventario.

## Alcance explícito

La opción requiere paquete formato2, mismo dominio boot/NSS y raíz fría privada.
El restore sin opción conserva su contrato estricto. MSGQ y bibliotecas todavía
deben estar restaurados independientemente, con metadata/ID/contenido exactos;
los MSGF ya presentes deben coincidir y no se modifican. Un ID encontrado en otra
ruta no se adopta. Un destino ocupado o una biblioteca distinta bloquean antes
de publicar. Formato1 no permite inferir/recrear definiciones faltantes.

Para MSGF ausentes admite sólo UID/GID actuales, carrier0600 y atributos
`user.l400.*`. No hace chown/chmod ni importa bits SUID/SGID, ACL, capabilities o
labels de seguridad. Esos casos requieren otro procedimiento revisado; no se
reparan. El propietario físico nuevo y las autoridades lógicas capturadas se
validan con el snapshot MSGF existente, que exige además *ALL al operador. Se
conservan ID lógico, atributos y payload exactos de MSGF1/2/3; la copia física es
nueva. QSYS, bibliotecas y objetos existentes mantienen control *ALL y su identidad.

## Publicación y recuperación

Prepara archivos privados bajo `.catalog-stage/<id>` y sincroniza contenido,
atributos y directorios. Mantiene FD e identidad física de los MSGF y revalida
el catálogo restante, dominio y paquete antes del intento. Mueve el directorio
privado de mensajes sin cambiar su inode: el binding de esperas calculado en
staging sigue apuntando al directorio restaurado.

Un registro versión1 `RSTMSGF` publica primero los MSGF faltantes y `.messages`
al final. El audit usa UID/perfil OS reales y job00000000000000000000000000000000
como marcador offline, sin inventar una sesión autenticada. DSPAUD lo proyecta.
Si queda pending conserva staging; el error exige recuperación, sin éxito falso
ni reintento que sobrescriba. El arranque normal ya completa estos intents antes
de abrir mensajes; después limpia staging sin intent. No se cambió el esquema
ni el motor general del journal. Es roll-forward cooperativo, no atomicidad de
varios renames frente a observadores externos ni calificación de power-loss/kernel.

## Evidencia

PASS1201Rust/125Python/fmt/build/Clippy estricto/terminal. Cuatro unidades nuevas
cubren cero/algunos/todos los MSGF faltantes, conflictos/metadata/legacy, replay en
cada límite Move mediante Service::bind real e idempotencia, y conservación del
staging cuando aparece pending antes de commit. El fixture previo no inicializaba
el journal: se completó con arranque real, sin relajar permisos ni guards. Se
conservan los logs de ese fallo y del mut innecesario del test corregido.

44checks nativos PASS: CLI/C/CL, MSGF1/2/3, UTF8, espera batch finita, catálogo mixto,
rechazo de ID reubicado/destino ocupado/metadata SUID o de seguridad/proyección de
autoridad/legacy/biblioteca divergente/pending, datos/IDs/esperas exactos, auditoría,
reintentos sin replay, contador y reinicio. Cuatro reconstrucciones sintéticas del
journal usan el daemon real para ejecutar la recuperación y un segundo arranque;
no se presentan como cortes físicos.244regresiones:34backupMSGF,29backupmensajes,
61lifecycleMSGF,57CMD,32severidad,31auditoría. RC compuesto local9.521sPASS incluye
doc tests Rust y funciones RC restantes;core aprobado no repetido allí. eBPF sin
bpf-linker yQEMU/ISO no ejecutados;no aceptación instalada.

23artefactos restaurados por SHA/modo desde incremento55387129bytes,SHA256
f5b7a085e8b50a6edfabda14da7730377a482fd9c31bafe0be26b57a6c2c155e.
Requiere fullBH7886539d86ec29304ed0bb46a716049bf78b0df601015431f9f78afd3e780d3b;
sin raw intermedio,23modificados/0reusados. Fuente:fullbase ae4+delta nuevo,
clone/fsck/blobs/modos/SHA independientes y35tests del helper restaurado.

Antes de editar se recuperaron55988224bytes netos workspace mediante55rmeta
terceros regenerados offline,con fuentes verificadas contra.crate,recuperación
exacta y leasesreadonly bajo lock Cargo. Archivo9328816bytes SHA
3674882f5c0fd7194b0809713234c684e2c63d269ed29f16015b22675ff10076 retenido.
43rawcopies BE/D07AH redundantes retiradas recuperaron518066176bytes/tmp;
fulltar,ZIP,baseBH,manifests yproofs preservados.113copias nuevas de staging también
retiradas tras recovery,no contadas doble como neto. Reservas256/512MiB y presupuesto
acreditados antes de editar.1bff/código/historia/bases/cadenas/evidencia preservados.

[Inventario F05–F13](../plan/f05-f13-circuit-inventory-20261020.md) sigue parcial:
restauración automática de MSGQ/bibliotecas y coordinación DB/jobs/spool/sistema
siguen pendientes. Metadata82/policy2.6/MSGF1..3/mensajes9/esperas1/CABI/tipos/parser/
lock/deps intactos. ARM64 protegido/RestrictSUIDSGID real,full/foreignUID,PG actual,
ISO yOracle sin aceptación. Todo este Cloud,sin Andrex. GitHub401,cuotas desconocidas,
PR17draft/develop último verificado,PATCH pendiente/no intentado. Sin publicación,
credenciales/acceso nuevos,cambios de host/seguridad ni elusión de/proc.
