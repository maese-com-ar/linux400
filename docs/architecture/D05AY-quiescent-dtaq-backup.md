# D05AY — Respaldo físico quiescente de una DTAQ

Requisito original F05/F09. Basee04b5384d00961616b8c015d0c87645eb5df8c88,
árbol748b786d769ce7b8196f5b07f2f326d2adbdde52,594 entradas. Contrato y enmiendas
antes de implementación en evidence/dtaq-component-backup-20261019.

## Operación

`l400-dtaq-backup capture --root ROOT --queue QGPL/MICOLA --output ARCHIVO`
produce un componente sin firma; `verify --input ARCHIVO --sha256 SHA` valida
integridad y contenido en una copia privada; `restore --root DESTINO --input
ARCHIVO --sha256 SHA` publica una cola completa en un destino ausente. Directorios
root/input/output deben ser privados del operador. El runtime debe estar detenido.
No se reemplaza una cola existente ni se reconstruye el catálogo de su biblioteca:
esta debe estar restaurada independientemente con atributos/autoridades iguales.

Soporta el backend explícito sled0.34.7 con configuración default sin compresión,
FIFO versión1 y keyed versión2. Preserva db/conf/blobs/snapshots y el contador
físico: exportar/reinsertar mensajes perdería el contador al vaciar una cola.
Las secuencias son monótonas, con huecos normales de recuperación; no son contiguas.
Cada copia de validación asigna un ID de prueba y exige que supere toda secuencia
retenida, sin asignarlo ni reparar el origen. Restore valida y recupera sólo su
staging privado antes de publicarlo; no envía/consume/reproduce mensajes.

Mantiene la lease del root y flock exclusivo no bloqueante del mismo db que usa
sled. Un guard de salud excluye handles vivos/en construcción y reconoce aliases
canónicos; flush/evict sólo de colas saludables. Persistencia incierta conocida
impide el backup y no se limpia. Es el registro de salud del proceso; no se
atribuye un ledger de poison entre procesos ni resolución de efectos con ACK
incierto al respaldo físico. El cierre explícito previo de recuperación
permanece separado. No se detienen procesos ajenos ni se cambia seguridad del host.
El protocolo usa locks cooperativos: mutaciones arbitrarias del operador por fuera
quedan fuera de su garantía.

## Formato y límites

Magic fijo, longitud de manifiesto JSON typed/canónico y payload físico streaming
ordenado, con SHA256 por archivo y SHA256 exterior revisado explícito. Rechaza
campos extra, paths/orden/duplicados inválidos, bytes extra/truncados, corrupción,
symlinks/hardlinks/FIFO/device, atributos internos desconocidos, modo especial,
propiedad ajena y cambios de archivo/inventario durante captura. Nunca extrae tar
ni ejecuta helpers de un paquete. Un checksum recalculado no autentica contenido.

Límites explícitos: manifiesto/atributos1MiB,128 entradas físicas/64MiB,4096 mensajes,
8MiB de claves+payload y1MiB por valor FIFO; keyed conserva1..64512 bytes y clave
1..256. Rechaza entradas mayores sin truncar ni consumir. Sólo configuración
sled default524288/sin compresión/version0.34+CRC; no conversión/reconfiguración.
Mismo OS/arquitectura/ancho/endian, boot, user namespace/maps, NSS/grupos/perfiles y
catálogo/ACL/propietarios. No remapeo entre hosts/boots ni chown; archivos físicos
pertenecen al eUID/eGID actual. La observación NSS/autoridades se comparte con
spool sin cambiar su formato serializado ni comportamiento.

Restore escribe archivos nuevos exclusivos, valida inventario/contenido/contador,
sincroniza archivos/directorios, vuelve a comparar biblioteca/identidad y publica
la cola entera con renameat2 NOREPLACE anclado al descriptor de biblioteca.
Sincronización posterior incierta informa destino publicado a inspeccionar y lo
preserva: no se borra estado único ni se reintenta automáticamente.

## Evidencia

47 checks nativos same UID con servicio/socket privados, tres colas FIFO/keyed/vacía,
CLI capture/verify/restore, holder nativo sled independiente, catálogos copiados
independientemente, hashes/dominio/NSS/formato/path/capacidades negativos y no clobber.
Las seis comparaciones keyed/peek, C con header real seleccionado desde SRC y
CL locales consumen los bytes restaurados. ID previo4000000 en cola vaciada e ID
posterior8000000; reiniciar no resucita lo consumido. Spool conserva22 checks.
Unidades cubren salud incierta tras drop/alias, locks, binarios/contadores vacíos,
inconsistencia de contador, blob físico y límites sin modificar origen. PASS final del core:1059 Rust (657lib/74clc/9creador),90 Python; los ocho
tests nuevos están dentro del total. RC local y47 checks nativos/22 spool finales pasan después de ambas correcciones;
hashes finales coinciden y no hubo nuevas compilaciones. Gates/hashes en VALIDATION.json.

FAILs conservados del fixture: KEYLEN sin SEQ(*KEYED), luego header C no declarado.
Se corrigen con contrato existente de includes seleccionados, sin habilitar paths
ambientales. Clippy encontró helper después del módulo tests: reubicado, sin
cambio de comportamiento. RC posterior detectó carrera real: un descriptor sled
seguía retenido brevemente tras drop en la copia validada. Se desactiva flusher
periódico sólo allí, flush explícito y espera acotada2s/soloWouldBlock para cerrar
esa copia antes de fsync/publish/cleanup. El lock del origen sigue inmediato.
Veinte repeticiones enfocadas del roundtrip después de corregir pasan; no se
suman como veinte pruebas distintas. FAIL/log/enmienda se conservan, sin atribuir
el error a cuota ni permiso del host. La negativa nativa de CRC autoconsistente
luego descubrió que sled sólo advierte ante CRC incorrecto de configuración.
El lector ahora exige también CRC esperado de su única configuración admitida
antes de abrir la copia; checksum exterior y por archivo coincidentes no lo
omiten. Fuente corrupta permanece intacta. Se conserva FAIL de23 checks previos y
la corrección expresa de la suposición inicial. No se suman reruns a los totales.

## Límites del resultado

Componente de una cola, no respaldo coordinado del root/PG/jobs/mensajes/spool ni
migración lógica/general a otra versión. PostgreSQL vigente, Db2 sólo futuro.
Sin corrupción de IO real/power loss, reinicio físico, UID ajena, ARM64 protegido,
LSM/full/cgroups/Oracle/ISO. No contenedores/instalación/host/seguridad/credenciales/
infra/red/GitHub/uploads/main/tag/release. F05/F06–F13 siguen abiertos y obligatorios.

[D05BP](D05BP-dtaq-library-restore.md) añade después `restore --restore-library`
para una biblioteca privada capturada ausente y sólo esa DTAQ, con publicación
del subárbol completo. El modo default y bibliotecas existentes conservan la
coincidencia exacta independiente. QSYS/QTEMP,objetos no capturados y backup
coordinado siguen fuera de ese parcial. Capture/restore rechazan journal pendiente.
