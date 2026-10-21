# D05BT — OUTQ y spool recuperables,21/10/2026

Brecha original F05/F09: el backup frío de D05AS/D05BS conserva los carriers de
las OUTQ referenciadas, pero exigía que otro mecanismo ya los hubiese repuesto.
`l400-spool-backup restore --restore-queues` y la API
`spool::backup::restore_with_queues` pueden recuperar esos carriers ausentes y el
estado quiescente del spool mediante el journal de catálogo existente.

La opción es explícita. El restore habitual sigue exigiendo todo el catálogo
independientemente restaurado. Las bibliotecas siempre deben existir y coincidir
en UID/GID,modo,todos los xattrs e identidad; las OUTQ existentes también deben
coincidir. No se adoptan ni sobrescriben objetos, enlaces o componentes existentes.
No es SAVLIB, recuperación de QSYS ni recuperación completa del root.

## Contrato

- Paquete JSON1/SHA256 revisado y acotado, dominio boot/namespace/plataforma y
  NSS/UID/GID/grantees idénticos. SHA256 identifica bytes; no es firma ni prueba
  de procedencia. Lease de raíz fría durante preflight,staging y publicación.
- Hasta128 OUTQ ausentes capturadas,carriers vacíos0600,UID/GID actuales,sólo
  xattrs `user.l400`,tipo/OBJATTR/owner/fechas/formato y autoridades canónicas.
  ID durable de32hex minúsculas,único entre los recuperados y ausente en el
  catálogo visible. La revisión compartida de identidad está acotada a8192entradas.
- Se revalidan bytes/generaciones,inventario exacto,nombres/FDs físicos,
  catálogo,NSS,pending y destinos antes de aceptar. El traslado del directorio
  staged cambia ctime; se permite sólo ese cambio,conservando inode,restantes
  stamps,ausencia de xattrs y bytes exactos. El lease excluye mutadores
  cooperantes; no promete aislamiento frente a un operador que lo ignore.
- Journal1 con acciones Move existentes: primero carriers de colas y al final
  `.spool`. Cada Move usa NOREPLACE e identidad física para reconocer un efecto
  ya aplicado. `RSTSPOOL` es la etiqueta de auditoría offline,con UID/NSS real y
  job nulo; no es comando nuevo ni sesión suplantada. CMD83/policy2.6/ABI C no
  cambian. Se inicializan sólo directorios de journal ausentes0700; los existentes
  inseguros se rechazan sin chmod,reparación,replay o limpieza automática.
- Una intención aceptada e interrumpida queda pendiente. El arranque normal
  recupera ese journal antes de abrir el spool. Una colisión preserva ambos
  materiales y exige revisión del operador: no reintentar adoptando el destino.
  El staging no aceptado se conserva fuera de la limpieza automática de huérfanos
  como `.spool-restore-uncommitted-ID`; el error informa su ruta. Un sync incierto
  conserva material publicado y debe investigarse antes de repetir.
- Se reanclan sólo device/inode del nuevo directorio spool. Sesiones históricas,
  recibos,dedup,contadores,estado Delivered/Held/Pending y writers Stopped se
  conservan. No se inicia writer ni se reproducen entregas.

## Verificación Cloud

Cinco unidades nuevas dentro del gate completo: recuperación explícita con
historial,negativas de bibliotecas/alias/pending/enlace y de metadatos/carrier,
interrupción después de una o dos colas con replay desde next=0 y colisión
preservada,y staging fallido con material único conservado tras recovery.
Las interrupciones son inyecciones sintéticas de frontera,no powerloss físico.

PASS1231Rust/125Python/fmt/build/Clippy estricto/terminal. La fixture nativa de
27checks omite sólo su propio carrier vacío de OUTQ clonado,verifica el rechazo
del default,reconstruye metadata/ID exactos y auditoría ordenada,abre el runtime
autenticado con UID real,mantiene writers detenidos,despacha sólo pendientes por
petición explícita y reinicia sin replay. La variante anterior de24checks sigue
siendo regresión; los27checks repetidos con binarios recuperados independientemente
validan el respaldo y no se suman como casos funcionales distintos.

Las bibliotecas de esta fixture son clones sintéticos: no certifican recuperación
instalada de catálogo. El endpoint de salida es sintético y privado. La evidencia
externa al repositorio `evidence/spool-queue-restore-20261021` registra logs,gates,
capacidad y restauraciones independientes. No equivale a ISO/ARM64/full/UID ajeno,
impresora real,reboot físico,PG/Oracle ni aceptación coordinada de F05–F13.

La siguiente recuperación integral aún requiere coordinar mensajes,scheduler,
jobs/logs,datos/PG,catálogo completo y efectos externos. Continúan pendientes
operación/retención de writers y destinos reales. No se incorpora alcance v2.
