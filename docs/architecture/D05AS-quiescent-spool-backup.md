# D05AS: backup quiescente del componente spool/writers

`l400-spool-backup capture|verify|restore` permite conservar el snapshot lógico
de OUTQ/spools/writers y restaurarlo explícitamente en un `.spool` nuevo. El smoke
frío previo sólo copiaba PF/LF/DTAQ: no certificaba este componente. Una copia
directa de `state.json` sigue fallando por anclas físicas de directorio distintas.

Captura exige root privado propio, runtime detenido y leases exclusivos de root
y spool. Lee/valida el snapshot sin reconciliar ni escribirlo. Todo writer debe
estar `Stopped`, sin claim; `Writing`/`Interrupted` bloquean el respaldo hasta una
reconciliación explícita. Se preservan `Ready`, `Held`, `Delivered`, `Cancelled`,
colas retenidas, counters, dedup, payloads, recibos lógicos y actores históricos.
Ni captura ni restore adquieren/adoptan las sesiones o jobs de esos actores.

El paquete es un archivo privado regular de un enlace, formato1 con JSON estricto,
snapshot<=16MiB y paquete<=24MiB. Las pruebas del catálogo incluyen IDs/tipos,
UID/GID/modo, contenido de OUTQ y todos sus xattrs y los de las bibliotecas,
incluidas autoridades/ACL. Hasta1MiB de atributos; ninguna ruta de paquete se
utiliza antes de cotejarla con el inventario tipado. Se captura el dominio de
identidad conservador de D04C: boot/namespace/mapas UID/GID y observaciones NSS
de usuarios/grupos, proyecciones UID/GID de autoridades y sujetos numéricos de
ACL POSIX v2. También se liga cada perfil nombrado a su cuenta NSS actual o a
su ausencia: crear/reasignar ese nombre después de capturar bloquea restore.
Formatos ACL desconocidos fallan. Una diferencia bloquea verify/restore, sin remapping. El
operador debe preservar también el SHA256 devuelto: es checksum, no firma.

Restore exige SHA256 explícito y catálogo ya restaurado independientemente e
idéntico; no lo crea ni sobreescribe. `.spool` debe estar ausente, incluso si el
existente está vacío o es symlink. El runtime no puede estar activo. Sólo este
camino explícito reancla device/inode en un staging privado: todos los campos
lógicos permanecen iguales. La publicación usa `renameat2(RENAME_NOREPLACE)`,
fsync del archivo/directorio/parent. No hay fallback que reemplace el destino.
Si falla el sync posterior a publicar, se informa resultado incierto y se
conserva el destino para inspección; no reintentar sobre él automáticamente.
Los locks son cooperativos: el operador debe detener también accesos directos
legados y modificaciones administrativas fuera del runtime.

```sh
# Todos los paths son locales/privados y pertenecen al operador.
l400-spool-backup capture --root /private/source --output /private/backup/spool.json
# Conservar el sha256 impreso por capture mediante un canal confiable.
l400-spool-backup verify --input /private/backup/spool.json --sha256 "$REVIEWED_SHA256"
l400-spool-backup restore --root /private/target \
  --input /private/backup/spool.json --sha256 "$REVIEWED_SHA256"
```

No se archivan efectos externos ni archivos de `synthetic-output`: el ledger
físico de origen debe conservarse aparte y el historial lógico de entregas se
retiene en el paquete. No se inicia ningún writer al abrir: una ejecución nueva
requiere autorización/identidad actuales y sólo puede reclamar pendientes; los
entregados no vuelven a imprimirse. Un claim incierto nunca se convierte a Ready
para facilitar el backup. Drivers/destinos reales permanecen pendientes.

Aceptación local acotada: siete unidades de núcleo (round trip, claims/leases,
hash/schema/identidad/catálogo, permisos/enlaces, ancla ordinaria y carrera de
publicación e inventario de sujetos de autoridades/ACL/NSS), más recorrido nativo actual UID con writer sintético autenticado,
captura/verificación, catálogo independiente, restore, dedup/origen/recibos,
dispatch explícito sólo Ready/Held conservado y reinicio sin replay. Los cambios
de distribución incluyen binario/rootfs/preflight; no equivalen a ISO instalada.

No backup del root completo ni coordinación con PostgreSQL, mensajes, scheduler,
job logs o autoridades operacionales; no migración entre hosts/boots/identidades,
power-loss, recuperación integral, printer físico o mantenimiento firmado. F05
y F06–F13 siguen abiertos. Sin schema operativo/metadata/ABI/deps nuevos.
