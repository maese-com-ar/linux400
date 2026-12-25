# D05AR — Eliminación revisada de MSGQ sin referencias

F05/R06 original, base064e2002eee129d13eb8ca9a4614a21e2bec751d.
`DLTMSGQ MSGQ(...) OBJID(...) CONFIRM(*YES)` elimina sólo una cola persistente
sin referencias. DLTOBJ/RNMOBJ genéricos ya rechazaban MSGQ; esta extensión no
corrige ni afirma un bypass previo. No FORCE/PURGE, borrado de historial ni
asignación de derechos para hacer elegible una cola.

El servicio mantiene el lock exclusivo de catálogo y revisa KernelGuard/recovery.
NSS/grupos/perfil actuales, *ALL de la cola y *CHANGE de su biblioteca persistente
se evalúan otra vez; queueID exacto obligatorio, sin QTEMP/symlink/hardlink. Locks
store→waits→deliveries se mantienen hasta terminar. Mensajes vivos o atendidos,
tombstones, lotes de retención, waits activos/terminales y entregas vivas bloquean
el borrado. Una cola con payload vacío y dedup histórico permanece referenciada.

Preflight relee snapshots privados, regulares, una referencia, dueño del servicio,
no-follow, acotados16MiB/4MiB y con schemas estrictos. Compara estado semántico con
memoria abierta; no confunde whitespace con cambio. Ausencia de waits.json sólo
se permite cuando no hubo intentos. Un error/divergencia/inseguridad activa la
barrera de persistencia existente: posteriores lecturas/escrituras del store
fallan hasta reopen explícito, aun si sus bytes vuelven a ser los anteriores.
Waits invalida además sus live bits. No reparación/reapertura automática ni
sobrescritura posterior desde memoria anterior sobre historia desconocida.

La cola elegible se retira mediante journal de namespace, sin modificar mensajes
ni waits. Resultado incluye ID eliminado. Retry informa ausencia; recreación
explícita obtiene ID nuevo y un review anterior no puede eliminarla. Metadata67
agrega CLI/prompt/F4 y CL C autenticado; LLVM rechaza la ruta no implementada.
Schemas/ABI/protocolo/tipos no cambian. No rename de cola registrada ni retiro de
las referencias que impiden eliminarla; no olvido de claves.

PASS Cloud:990 Rust distintos (616 lib,59 clc),89 Python,25 checks nativos,
formato/Clippy/build, terminal80x24, seis negativos UID y RC/DDS67/smokes/backup
frío/upgrade. Seis unidades nuevas cubren referencias, readback corrupto/cambiado/
unsafe/ausente/symlink/poison, barrera hasta reapertura, waits históricos y
*ALL+*CHANGE/ID/confirmación. Wait sólo referenciado se ensaya como fixture explícito
del core, sin inventar una sesión batch real. Recovery de MSGQ antes/después de
remove ya está probado en D05AQ; no se declara power-loss.

Nativo UID real: creación/borrado de cola virgen por CLI/CL, negativa genérica,
ID anterior/recreación, envíos vivos/atendidos/retirados/lote, dos snapshots
sintéticos adulterados con bloqueo posterior y reopen, carrera send/delete y
restart conservando historia/dedup. También se comprueban ambos órdenes seriales:
mensaje admitido impide borrar; envío posterior a borrado falla sin crear huérfano.
No toque de host: sólo snapshots privados del fixture se restauran explícitamente.

Evidencia externa: `evidence/message-queue-deletion-20261019/VALIDATION.json`.
Contrato previo y adenda de barrera preservados. El primer fallo fue del helper
de test granular aplicado a una biblioteca; se corrigió con grant de biblioteca
legacy y se mantuvo evaluación granular de la cola, sin relajar producción.
Las corridas previas22/24 checks se conservan y no se suman al total25.

Siguen pendientes administración/rename con referencias, retención temporal/
automática, recursos/cgroups, políticas/logs operacionales y demás plan original.
No ARM64/BPF/ZFS/full, UID ajena positiva, ISO instalada/PG/install/disco/reboot,
cuotas ni publicación remota. Sin instalaciones, credenciales, contenedores ni
seguridad del host; develop futuro/PR17 draft intactos, sin main/tag/release.
Continuar desarrollo independiente después del checkpoint.
