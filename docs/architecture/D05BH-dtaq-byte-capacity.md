# D05BH — Presupuesto de bytes vivos por DTAQ

Incremento local del20/10/2026 sobre `f8587bbbda5f3fc1eb2a535605af8ee54951df5a`,
tree `9e7a75b2cebd6195187386653548bc2ad83b8ee7`,697archivos. Criterio original:
[plan F05](../plan/implementation_plan.md), completar límites de DTAQ, y backlog
R06/F05, cuotas. D05BF limitaba cada entrada y D05BG su cantidad; el baseline
nuevo rechazó MAXBYTES y aceptó seis bytes vivos bajo MAXLEN4/MAXENTRIES3, tanto
FIFO como keyed. Se conserva ese baseline único, sin repetir los de BF/BG.
F11 exige validar concurrencia/autoridad/persistencia/corrupción del circuito.

## Contrato implementado

`CRTDTAQ DTAQ(QGPL/Q) MAXENTRIES(3) MAXBYTES(5)` configura un presupuesto de
hasta cinco bytes de payload vivos compartidos entre todas las claves/productores
de esa DTAQ sled FIFO1/keyed2. Rango1..8388608, con MAXENTRIES explícito1..4096:
la observación queda acotada a capacidad+1, hasta4097, incluso con mensajes FIFO
vacíos. No se adopta un default. MAXLEN sigue limitando cada payload de forma
independiente. Un vacío usa un lugar y cero bytes; keyed conserva payload no vacío.

La cuota lógica excluye claves, secuencias y overhead del engine/filesystem. No
constituye una cuota física/global/perfil ni equivalencia SIZE IBM. Los límites
separados del backup siguen en8MiB lógicos incluyendo claves y64MiB físicos; no
se garantiza que cualquier combinación admitida por MAXBYTES quepa en ese backup.
Tampoco aumentan los límites del protocolo, recepción binaria o vista existentes.
La prueba de payload8MiB corresponde a la API Rust directa, no al transporte C/CL.

`user.l400.dtaq.maxbytes` es opcional, decimal canónico, capturado al abrir y
revalidado bajo el guard de salud existente. Se valida su vínculo con MAXENTRIES.
Ausencia conserva legado/MAXLEN-only/count-only sin añadir atributo ni migrar.
Inmutabilidad del contrato API: no acredita protección frente al propietario Linux
que modifica xattrs directamente ni migración revisada de cambios manuales.
No hay CHGDTAQ/resize, tipo/backend/variante de cola nuevo. APIs Rust previas
conservan firmas; `crtdtaq_with_byte_capacity` es la entrada nueva explícita.

Se derivan cantidad y bytes de las entradas bajo el mismo lock que serializa
envío/recepción; no hay contador persistente de bytes que pueda desfasarse. Se
rechaza almacenamiento observado sobrelleno o con overflow sin reparar/drenar.
Si el payload nuevo excede lo disponible, el envío falla antes de asignar ID,
insertar o flush, sin poison, evicción ni espera del emisor. Peek, buffer
insuficiente, identidad o autoridad inválidas no liberan bytes; sólo consumo
real lo hace. El contrato de efecto incierto/poison y ausencia de replay continúa.

## Catálogo, TUI y backup

Metadata81→82 añade MAXBYTES INT opcional sin default y documenta MAXENTRIES
obligatorio al usarlo. Se mantiene el guard de CMD vigente/*USE para configuración
y la autoridad independiente de biblioteca/objeto. Diecisiete fixtures ajustan
la versión vigente sin suprimir aserciones ni controles negativos. No se actualiza
ningún catálogo real existente ni se declara uniforme todo el dispatch CMD legado.

DSPDTAQ añade MAX_BYTES al final sólo si está configurado, después de MAX_ENTRIES.
COUNT sigue siendo filas seleccionadas, no utilización global. TUI exige extensión
completa/canónica, vínculo con cantidad y suma de payload seleccionado dentro del
presupuesto. En80/132 columnas muestra límites de entrada/cantidad/bytes por
separado. El probe existente recibe una expectativa opcional adicional; se
conserva el conjunto de22artefactos, sin nuevo ejecutable de producto.

Manifest1 conserva el atributo en el catálogo existente. Captura, verificación y
restore validan pareja/canonicalidad y suma real de payload, incluso si se
recalcula el checksum externo. Restore fresco conserva ID/bytes/allocator/límites
sólo en el mismo boot/dominio NSS/plataforma; legado sigue sin atributo. No se
promete validación por herramientas antiguas, migración entre hosts, backup
coordinado o power-loss. FIFO1/keyed2/manifest1, política2.6, tipos, CABI,
Cargo.lock y dependencias no cambian.

## Evidencia y presupuesto

`evidence/dtaq-byte-capacity-20261020/VALIDATION.json` registra el cierre local.

- PASS1183Rust/90Python/fmt/build offline/Clippy estricto/terminal: seis unidades
  nuevas core y una TUI, junto al árbol actual. Incluye8MiB exactos, byte extra
  rechazado, vacío/count, claves, corrupción, captura de definición y concurrencia.
- PASS75checks nuevos: runtime/CLI/alias/C/CL/GnuCOBOL, UTF8/binarios, key256
  excluida del presupuesto, permisos/OBJID/CMD, corrupción y conteo ausente,
  TUI80/132, reinicio, backup/verificación/restore. Ocho peers×20envíos compiten
  por10bytes con mensajes de2bytes:5aceptados/155rechazos sin gaps de IDs;
  consumir2bytes permite exactamente ese refill. C confirma resultado invalidado
  tras error y receipt cacheado con canary tras una única recepción.
- PASS216regresiones: FIFO35/wait40/keyed43/proyecciónCL51/backup47. No se
  repitieron los nativeBF69/BG73 ni sus baselines.
- PASS RC local46.059s;22artefactos freeze/postRC y comprimido/extracción fresca, commit y
  restore independiente fullbase+delta/fsck/blobs/modos/SHA constan en el cierre.
  Tar53745208bytes,SHA256 `7886539d86ec29304ed0bb46a716049bf78b0df601015431f9f78afd3e780d3b`.
  No hubo gates finales fallidos; no se suprimieron controles.

Antes de editar se acreditaron62MiB: tar binario<=54MiB,delta<=4MiB y todos los
auxiliares workspace<=4MiB, con74,9MiB de margen sobre reserva. El peor caso
conservaba12,9MiB y el buffer16MiB exigido antes del archivo de fuentes. Se
controla tamaño del tar y auxiliares antes de persistirlo; el delta tiene su
propio límite. Reservas256MiBworkspace/512MiBtmp se mantienen. Sin limpieza nueva.

Se preservan f858/42e99/86cef/7afd/bd451,82archivos de historia/78checkpoints
previos,101copias físicas,sets19/20/21recuperados con mapa,21FIRST/21sourcepolicy/
21DTAARA/22BF/22BG,18congeladas,otroscheckouts/índices/refs y rescate parcial BG.
Los54commits históricos originales faltantes siguen faltantes.

Quedan cuotas físicas/globales/perfil, recursos/cgroups/registry/políticas,
recuperación operacional, mensajes/retención/writers, tipos/ABI/locks/transacciones/
backup coordinado/migración y resto F05–F13 original, lenguajes/ILE/SRVPGM/RPG/SQL/
DSPF/PRTF/aplicación/admin/mantenimiento firmado. Sin v2 ni datos reales migrados.
No ejecutado ARM64 protegido/root0/UID ajeno real/BPF/LSM/ZFS/cgroups/full,PG
actual,ISO auth/C/jobs/PG/install/persist/reboot,Oracle,LLVM opcional. GitHub/API/
auth/cuotas/fetch/push/PR/CI siguen suspendidos tras GET PR17 HTTP401 anterior;
cuotas desconocidas,PATCHdescripción pendiente/no intentado,último draft/develop.
Sin credenciales/compra/acceso/instalación/contenedores/host/seguridad/Andrex/main/
merge/force/tag/release/deploy/Oracle dispatch. Todo desarrollo de esta tanda local.
