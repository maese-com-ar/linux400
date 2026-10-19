# D13B — Integridad del staging PTF sin efectos

Continuación original R14/F09 sobre D13A. Base:
`33a471a0e41c86c104609316edf65f6fcbf88295`.

`l400-ptf-create --verify-staging ARCHIVE` inspecciona de forma readonly el
subconjunto canónico emitido por el creador D13A. Devuelve exit0 ante integridad
válida,1 ante fallo y2 ante uso ambiguo. El resultado informa ID/versión, cantidad,
bytes y SHA256 del archive exacto. Siempre indica `signature=UNVERIFIED` y
`application=NOT_AUTHORIZED`: no decide confianza ni habilita mantenimiento.

El lector comparte la validación de argumentos y el render canónico del manifest
con el creador. Exige campos/orden/quoting exactos, UTF8 válido, fechas explícitas
válidas o desconocidas vacías, versiones/ID/basename y destinos normalizados,
únicos y ordenados. No intenta aceptar TOML o tar generales. El basename de128
bytes y los basenames que comienzan por `--` conservan compatibilidad con D13A.

Comprueba manifest y todos los payloads contra el inventario SHA256 completo,
sin omisiones, duplicados ni entradas ajenas. Lee payload por bloques64KiB,
sin extraer, abrir destinos ni ejecutar procesos/scripts. Valida headers GNU
canónicos, modos0..0777, owner/group/mtime0, padding/end exactos y GNU LongName
sólo en la posición y para el nombre seguro esperado. Rechaza links, sparse,
dispositivos, directorios, FIFO, PAX, rutas ajenas y scripts. Exige gzip mínimo
D13A antes de permitir el parser, evitando nombres/comentarios opcionales sin
límite; verifica CRC, truncamientos y ausencia de bytes/streams concatenados.

Input regular single-link abierto NOFOLLOW/NONBLOCK; límite comprimido513MiB,
1..128 payloads,256MiB por payload y512MiB total, manifest1MiB/checksum64KiB y
presupuesto descomprimido acotado. Headers fuera de límite fallan antes de leer
o reservar su contenido. Verifica bytes leídos y dev/inode/tamaño/mtime/ctime,
owner/grupo/modo/nlink del descriptor tras completar el stream. Sólo lectura
de contenido/metadata; no promete conservar atime. No dependencias ni lock nuevo.

Las pruebas usan el creador y lector nativos con un oráculo Python de TOML,
bytes, modos y hashes. Mutaciones cubren corrupción, inventario, paths, tipos,
headers, tamaños, padding/end, gzip, GNU LongName,128 archivos, inputs inseguros,
uso y concurrencia readonly. También demuestran el límite de autenticidad:
un atacante puede cambiar payload y recalcular el checksum, o alterar un modo
permitido. El inspector acepta esa integridad autoconsistente como **sin firma y
sin autorización**. La firma futura debe vincular también modos/autoridades.

Se preservan el primer error de compilación (borrow de slice/import), el fallo
del regex del fixture que omitía dígitos de archive_sha256 y el checksum tar de
mutación no canónico. Se corrigieron los fixtures, sin relajar el lector. La
revisión encontró además basename `--`: se prefija el source sintético al usar
el validador compartido, con un check nativo dedicado. Reruns no se suman.

Este incremento no cambia los consumidores PTF runtime/server heredados ni los
declara seguros. Firma/trust/revocación, verificación operacional antes de todo
efecto, apply/rollback/recovery, inventario, versiones/dependencias y destinos
autorizados siguen pendientes originales. No se aplicó contenido al host ni se
ejecutaron scripts de paquete o servidor, ni se generaron claves/credenciales.
Los siete tests PTF heredados incluyen llamadas con Result ignorado que retornan
ante ausencia de l400-upgrade-check; no acreditan apply/rollback exitoso.
La auditoría fuente de ese consumidor queda en LEGACY-CONSUMER-AUDIT.json.
Sin nuevo
contenedor/instalación/host/seguridad/red/remotos/publicación. Corrección Cloud
previa vigente; PG actual/ISO/ARM64 protegido/full/cgroups/otra UID real/reboot/
Oracle y cuotas actuales permanecen sin calificar.
