# D10 — Persistencia del catálogo xattr

Estado: implementación parcial del catálogo de usuario. No acredita recuperación de la distribución instalada.

## Operaciones disponibles

| Operación | Contrato del servicio |
| --- | --- |
| CRTLIB | Publica una biblioteca preparada en un área privada. Requiere `*ALL` sobre QSYS. La propiedad corresponde al perfil autenticado. |
| CHKOBJINT | Verifica metadata y autoridades de bibliotecas y programas/comandos. Para contenido regular exige manifest de toolchain y coteja tamaño y checksum; no modifica el objeto. |
| CPYOBJ | Copia archivos regulares `*PGM`, `*SRVPGM` y `*CMD`, verifica el manifest de toolchain cuando existe y publica un destino privado con identidad nueva. |
| CHGOBJD | Cambia el texto y la fecha de modificación mediante una operación recuperable. |
| GRTOBJAUT, RVKOBJAUT | Actualizan autoridad plana, versión y manifest. Se admiten usuarios y grupos NSS, y `*PUBLIC`; RVKOBJAUT requiere `AUT(*ALL)`. |
| DSPOBJAUT, CHKOBJAUT | Consultan autoridades y verifican el acceso de un perfil. |
| RNMOBJ, DLTOBJ | Operan sobre `*PGM`, `*SRVPGM`, `*CMD` y `*DTAQ` autocontenidos. Exigen autoridad de objeto y biblioteca, identidad vigente y ausencia de operaciones activas. |

Las pantallas de bibliotecas, detalle y autoridades utilizan estas operaciones. Los nombres reservados y las colisiones con archivos PostgreSQL se rechazan. La creación de una biblioteca no concede acceso administrativo sobre otras bibliotecas.

El evaluador de precedencia se comparte con PostgreSQL: propietario con `*ALL`, entrada privada, mayor autoridad de los grupos y autoridad pública. La pertenencia a grupos y el perfil de sesión proceden del sistema operativo. Las entradas privadas se identifican por perfil y proyección UID. Los grupos son entradas separadas, vinculadas a GID; una concesión a un usuario nunca se interpreta como concesión a un grupo homónimo.

## Grupos y formato de autoridades

```text
GRTOBJAUT OBJ(QGPL/ENTRADAS) OBJTYPE(*DTAQ) GROUP(OPERACIONES) AUT(*CHANGE)
RVKOBJAUT OBJ(QGPL/ENTRADAS) OBJTYPE(*DTAQ) GROUP(*GID:1001) AUT(*ALL)
```

USER y GROUP son selectores excluyentes. GRTOBJAUT resuelve un grupo NSS existente y almacena su GID y nombre de presentación. RVKOBJAUT admite el nombre o `*GID:número`; el identificador permite retirar una concesión aunque la cuenta de grupo haya cambiado. La pantalla de autoridades muestra tipo e ID y revoca grupos por su GID. Su entrada de concesión admite `USER:nombre autoridad` y `GROUP:nombre autoridad`.

Los objetos sin grupos conservan el formato de autoridades 2. La primera concesión de grupo introduce el formato 3 y `user.l400.auth.groups`, un documento JSON versionado. La representación plana añade entradas GID distintas de UID. Ambos formatos, el manifest y la metadata tipada se actualizan dentro de la misma operación recuperable. Al retirar el último grupo se conserva la versión 3 con una lista vacía. Se admiten hasta 32 concesiones de grupo por objeto.

Las entradas históricas sin tipo de grupo se interpretan como usuarios. Una antigua concesión que dependía de un nombre de grupo debe registrarse explícitamente con GROUP. CHKOBJINT comprueba la concordancia de la metadata tipada con sus proyecciones; los GID repetidos, versiones desconocidas y documentos incoherentes se rechazan.

Cada job conserva los GID obtenidos al abrir la sesión. Las concesiones y revocaciones de objetos se evalúan en cada operación; un cambio de pertenencia en NSS requiere una sesión nueva. La política eBPF v2 aplica UID/GID en apertura y ejecución; sus pruebas en VM y límites constan en [Política kernel](kernel-policy.md). La integración del servicio y el perfil `full` siguen pendientes.

## Confirmación y recuperación

El servicio guarda una intención durable antes de modificar metadata o nombres. La intención identifica objeto, actor, job y operación; incluye las imágenes anterior y posterior de los atributos modificados. Cada paso se sincroniza y se marca antes de continuar. Al finalizar, el registro se conserva en el área privada de auditoría.

Al arrancar, el servicio completa las intenciones pendientes antes de aceptar comandos. Una escritura incompleta impide nuevas operaciones hasta recuperar el catálogo. Las colisiones de destino, identidades distintas, enlaces simbólicos y registros dañados detienen la recuperación. No se sobrescriben destinos ajenos.

Los nuevos objetos catalogados reciben una identidad persistente en `user.l400.id`. Los objetos anteriores usan provisionalmente dispositivo e inode; la primera modificación conserva esa identidad en el xattr. Renombrar mantiene la identidad; recrear el nombre genera otra. La confirmación desde la TUI incluye `OBJID`.

## Coordinación

La instancia del servicio coordina consultas, operaciones por registro y cambios de catálogo. Un receptor de DTAQ conserva su uso del objeto durante la espera. Los emisores pueden continuar; rename, eliminación y cambios de autoridad devuelven objeto en uso mientras haya operaciones activas. El backend PostgreSQL conserva sus propios locks y cancelación de conexiones.

La copia prepara y sincroniza el contenido antes de registrar su publicación. Conserva descripción, atributo, bits ordinarios de acceso y metadata del toolchain; retira bits setuid/setgid y no transfiere las concesiones del origen. `DATA(*NO)` sólo se admite para PF/LF PostgreSQL.

La raíz, las intenciones, el área de preparación y la auditoría son privadas del servicio. Antes de replay, cada intención abierta exige archivo regular, dueño UID del servicio, enlace único y ausencia de permisos de grupo/otros. La apertura usa NOFOLLOW/NONBLOCK y el descriptor se comprueba antes de leer: una sustitución por FIFO no debe bloquear recovery. El límite existente de1MiB se comprueba también sobre la lectura (máximo límite+1) antes de parsear; no se acepta crecimiento posterior a fstat. Un rechazo conserva intención y catálogo sin reparar permisos ni realizar sus acciones. No cambia el schema ni adopta/reintenta jobs. Las rutas directas anteriores no utilizan este protocolo y no acreditan su contrato.

## Verificación y límites

La suite Rust verifica recuperación de atributos incompletos, rename antes del checkpoint, eliminación interrumpida, conflictos de identidad, enlaces simbólicos y limpieza de preparación. La prueba de proceso verifica el rechazo de operaciones con una intención pendiente y su recuperación tras reiniciar el daemon. Las pruebas multiusuario comprueban propiedad, concesión, exclusión y revocación mediante credenciales Unix reales.

Quedan pendientes el ciclo de vida de bibliotecas no vacías, PF/LF heredados y tipos con dependencias específicas; operaciones sobre puntos de montaje; protección kernel de metadata y accesos retenidos; unificación de identidad y autoridad de bibliotecas con SQL; retención de auditoría, backup y restauración del catálogo. Las pruebas realizadas no equivalen a un corte de energía ni a la calificación ZFS/eBPF en VM.
