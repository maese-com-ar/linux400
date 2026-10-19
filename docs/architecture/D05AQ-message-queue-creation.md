# D05AQ — Creación autenticada de colas de mensajes

F05/R06 original, base90cba42803ef51eae19e5b89bbd64cc063b78517. La sonda previa
confirmó CRTMSGQ ausente por servicio. Ahora `CRTMSGQ MSGQ(...) TEXT(...)` crea
una cola persistente privada mediante el journal de catálogo existente.

MSGQ acepta nombre en biblioteca actual, LIB/OBJ o *CURLIB/OBJ explícito. Creación
rechaza QTEMP, búsqueda *LIBL/wildcards y traversal. TEXT admite0..256 bytes UTF-8,
sin NUL; no AUT/OWNER/force ni identidad del wire. NSS/grupos/perfil actuales del
peer se refrescan y comparan con la sesión antes de evaluar *CHANGE sobre una
biblioteca *LIB persistente, sin symlinks. Colisiones de cualquier tipo fallan
sin overwrite ni adopción de un objeto previo. Con PostgreSQL configurado también
se consulta colisión de PF, sin cambiar ni suponer una transacción SQL conjunta.

El lock exclusivo y KernelGuard/recovery existentes protegen publicación. Staging
0600, tipo *MSGQ/atributo MSGQ, ID32hex nuevo, owner lógico UID/perfil del peer y
público *EXCLUDE se publican en una operación recuperable. La creación no cambia
messages/state ni registra/enfila mensajes. Tabla LIBRARY/NAME/TYPE/ID identifica
el nuevo objeto. El helper genérico ahora informa colisión de objeto de catálogo,
sin denominarla siempre OUTQ. Metadata66 añade comando/ayuda; CL C lo ejecuta por
servicio autenticado, LLVM rechaza esa ruta no implementada. Tipos existentes,
ABI, protocolo y schema de mensajes no cambian.

PASS Cloud:984 tests Rust distintos (610 lib,59 clc),89 Python,23 checks nativos,
build/formato/Clippy, terminal80x24, seis negativos UID y RC/DDS67/smokes/backup
frío/upgrade. Tres unidades nuevas verifican identidad/owner/público/modo,
resolución, revocación, perfil adulterado, texto, colisiones/symlinks y destinos
no admitidos. Recovery de namespace ahora cubre MSGQ y JOBQ/SBSD antes/después
de mover/eliminar, reabriendo dos veces sin nuevo ID ni registro/efecto batch.
Es fixture explícito de journal, no power-loss ni eliminación administrada de
MSGQ con historial. El nativo usa UID real: dos colas nuevas aíslan la misma KEY;
creación CL con UTF-8; clientes concurrentes producen una publicación y un
rechazo por catálogo ocupado; send/reply/ACK/retención y restart conservan IDs y
historia, sin resurrección de payload. QSYSOPR de bootstrap no cambia.

Evidencia externa: `evidence/message-queue-creation-20261019/VALIDATION.json`.
Primeros fallos conservados: resolver genérico no admitía *CURLIB/OBJ explícito,
resuelto localmente en CRTMSGQ; fixture DSPOBJAUT requería OBJTYPE(*MSGQ).
Sin nueva instalación, credencial, contenedor, acceso, upload o cambio del host.
Rama PostgreSQL de colisión no ejecutada con instancia nueva; no se suple con
mock. No ARM64/BPF/ZFS/full, otra UID positiva, ISO/install/PG/disco/reboot ni
cuotas/publicación remota actuales. PR17 draft y develop futuro intactos.

No se declara F05 cerrado: administración/namespace de colas con referencias,
recursos/cgroups, política temporal de retención, logs completos y todo el resto
del plan original siguen abiertos. Continuar después del checkpoint.
