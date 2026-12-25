# D05BK — Dependencias MSGF de un checkpoint de mensajes

Continuación: [D05BL](D05BL-integrated-message-restore.md) añade la opción explícita
`restore --restore-msgf` para MSGF ausentes y mensajes mediante el journal. El
restore sin esa opción conserva el contrato estricto descrito aquí.

El backup de mensajes podía restaurar `.messages` aunque faltara el MSGF
referenciado por un mensaje vivo. El texto guardado seguía visible, pero un
reintento por definición ya no tenía su catálogo original. La falla se reprodujo
sobre d192d866: formato1 omitía MSGF y admitía restore tras retirarlo del fixture.

## Contrato y compatibilidad

`l400-message-backup capture` ahora produce formato2. Incluye los MSGF usados
por mensajes vivos, con atributos y payload exactos, identidad, permisos y hash
del carrier vacío. Conserva MSGF1/2/3 y whitespace; no migra esas fuentes. El
mismo decoder del runtime valida las definiciones y expande los argumentos:
tipo, texto y severidad deben coincidir con el mensaje retenido. Omisión,
duplicación, ID/tipo/cuerpo distintos o payload inválido rechazan el paquete.

Capture y restore requieren *ALL actual en QSYS, MSGQ, MSGF referenciados y sus
bibliotecas, además del dominio boot/NSS existente. El snapshot de cada MSGF
valida carrier, metadata, autoridades y estabilidad; el catálogo completo se
revalida antes de publicar. Verify es independiente del árbol fuente: verifica
el paquete y sus observaciones, límites, identidad y definición contra mensajes;
no certifica por sí solo la seguridad de un catálogo instalado.

Restore mantiene el contrato previo: `.messages` debe estar ausente y el catálogo
MSGQ/MSGF/bibliotecas debe haber sido restaurado independientemente, con los mismos
IDs, bytes, permisos y atributos. Falta o deriva bloquea antes de crear componente;
no recrea ni adopta objetos MSGF. El binding físico de esperas se ajusta sólo en
restore explícito; no repite mensajes ni aplicaciones. La restauración automática
del catálogo y su coordinación con DB/jobs/spool siguen pendientes en F09.

El resumen añade `archive_format`, `definition_files` y `definition_coverage`.
Formato2 informa `complete-live`; formato1 continúa legible/restaurable y declara
`legacy-untracked`. No se reescriben paquetes antiguos. Lectores anteriores que
sólo conocen formato1 no pueden consumir nuevos paquetes formato2.

El alcance son archivos MSGF completos referenciados por mensajes vivos. Recibos
retirados ya no conservan source/argumentos/texto; no se inventan sus dependencias.
Un MSGF sin uso vivo no se incluye. No es exportación global de MSGF ni backup de
sistema. Se conservan los límites48MiB paquete,1MiB atributos,128bibliotecas,
16384objetos de escaneo y4096referencias combinadas MSGQ+MSGF, sin truncamiento.

## Evidencia

PASS1197Rust/125Python/fmt/build/Clippy estricto/terminal. Tres unidades nuevas
cubren dependencia exacta/restore/retry, corrupción con digest recalculado y
compatibilidad explícita formato1. El fixture histórico raw8 ahora reconstruye
su MSGF2 con los bytes/ID históricos existentes; raw8 y su receipt permanecen
idénticos. El primer fallo de ese test se conserva: el rechazo a catálogo
incompleto era correcto, no se relajó el producto.

34checks nativos PASS: MSGF1/2/3,UTF8,C/CL reales,captura fría,paquetes omitidos/
duplicados/corruptos,plantilla/severidad/tipo/ID/carrier,hardlink,restauración con
MSGF ausente/cambiado,catálogo exacto,reintentos sin replay,asignador y reinicio.
191regresiones PASS:backup previo29,lifecycleMSGF61,políticaCMD57,severidad32,
retención/prompt12. RC local compuesto10.530sPASS,con doc tests Rust y funciones
RC restantes;1197/125core aceptados no se repitieron en RC. eBPF omitido por falta
de bpf-linker; QEMU/ISO no ejecutados. No equivale a aceptación instalada.

23artefactos restaurados en destino nuevo por SHA/modo desde incremento de
55249462bytes,SHA256
1648f26b13cd8525dd9fc192a5a0cb0e5305ff09df93157a2ce24686ef031353.
Requiere fullBH7886539d86ec29304ed0bb46a716049bf78b0df601015431f9f78afd3e780d3b.
Incluye la CLI message-backup. No hubo copia raw intermedia ni ahorro de payload
atribuido: los23archivos cambiaron. Fuente se cierra con fullbase ae4+delta nuevo,
clone/fsck/blobs/modos/SHA independientes y35tests del helper restaurado.

Antes de editar se recuperaron60989440bytes netos de workspace:36rmeta terceros
con regeneración offline,fuentes .crate verificadas,recuperación exacta y leases
exclusivos bajo lock Cargo. Archivo10350888bytes SHA
3bd7f52aa5a23055356b31bf280db8366ae65ded0df81237f00f340aa4d9a85a retenido.
44rawcopies BI/BJ redundantes retiradas recuperaron522170368bytes/tmp;ZIPs,fullBH,
proofs y cadenas preservados. Sus rutas raw son históricas.75nuevos staging
redundantes también retirados tras recovery;no contados otra vez como ganancia
neta. La preparación contó40en vez de36 y se detuvo antes de borrar;se corrigió
reutilizando el staging verificado. Presupuesto y reservas256/512MiB acreditados
antes de editar. Código,historia,d192,bases,cadenas y evidencia única preservados.

Metadata82,policy2.6,MSGF1..3,mensajes9/esperas1,CABI,parser,deps/lock intactos;
no migración de raíz instalada. [Inventario F05–F13](../plan/f05-f13-circuit-inventory-20261020.md)
sigue parcial. ARM64 protegido/RestrictSUIDSGID,fullLSM/ZFS/UIDs reales,PG actual,
ISO completa y Oracle sin aceptación. Todo en este Cloud;sin Andrex. GitHub401,
cuotas desconocidas,PR17draft/develop último verificado,PATCH pendiente/no intentado.
Sin publicación,credenciales/acceso nuevos,cambios de host/permisos o elusión de/proc.
