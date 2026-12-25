# D05BI — Copia e integridad de MSGF existente

Incremento local20/10/2026 desde `275c344d736e79730481f5463581ccc7e318901c`,
tree `0783d557845b3c5f966e3da8338276950171f19a`,702archivos limpio. Completa otra
porción de R02/R06/F05: ciclo de vida de objetos y definiciones de mensajes ya
existentes. El baseline creó/consultó MSGF correctamente pero CPYOBJ rechazó su
tipo y CHKOBJINT declaró contenido no verificable. No es una variante v2 ni un
nuevo tipo de objeto, comando o formato.

## Contrato

`CPYOBJ OBJ(QGPL/MENSAJES) OBJTYPE(*MSGF) TOOBJ(QGPL/COPIA)` publica una nueva
identidad privada con el payload y texto exactos del original. Conserva formato
1/2/3, orden de definiciones, variables, severidad y whitespace válido; no vuelve
a codificar ni migra/adopta el origen. Un ADDMSGD posterior sobre la copia sigue
las reglas existentes, sin modificar el original. DATA(*NO) sigue limitado a DB.

El destino usa currentowner, *PUBLIC EXCLUDE y carrier vacío0600; no hereda
identidad, grants privados, atributos de programa ni toolchain manifest. Requiere
USE del origen y biblioteca, CHANGE del destino, una selección exacta y OBJID
vigente si fue suministrado. Conserva colisiones, aliases, QTEMP y el journal de
publicación CPYOBJ: replay antes/después de Move mantiene payload/ID sin duplicar.
No se cambian autoridades/seguridad del host ni se prueba un UID ajeno positivo.

`CHKOBJINT` usa el mismo snapshot de definición y devuelve METADATA/AUTHORITIES/
CONTENT en la tabla existente, sin mostrar texto de mensajes ni reparar. Fija un
FD O_NOFOLLOW/NONBLOCK; exige carrier regular vacío de un link y tipo/atributo,
identidad, owner, timestamps, tamaño/data-version y proyecciones de autoridad
válidos. Lee payload por ese FD, valida los formatos existentes (máximo2000bytes,
16definiciones) y comprueba estabilidad inode/estado/namespace antes de aceptar.
Rechaza ausencia, JSON inválido/duplicado, descriptores/severidad/variables
inválidos, entradas inseguras o cambios observados. No certifica enforcement
frente a modificaciones directas del propietario Linux ni snapshot de datos vivos.

Metadata82, política2.6, tipos/CABI, Cargo.lock/dependencias, MSGF1..3, mensajes9,
FIFO1/keyed2 y manifest1 de los backups de componente siguen sin cambios. La
copia no es backup coordinado ni remapeo de referencias históricas de mensajes.

## Validación local

- PASS1188Rust (cinco unidades nuevas) y125Python. Build/fmt/Clippy estricto/terminal.
  Nuevas unidades cubren formatos/whitespace,2000bytes/16definiciones, corrupción
  y replay en ambos límites de publicación para cada versión.
- PASS61checks nuevos: formato1/2/3, severidad/expansión enviadas desde la copia,
  independencia/grants/ID, corrupción y carrier inseguro, OBJID/no-repair,
  permisos sintéticos, QTEMP, CLI real, CL/C compilados, auditoría y reinicio.
- PASS140regresiones: áreas de datos79, severidad32, backup de mensajes29.
- RC local46.360sPASS, con QEMU install y BPF no disponibles registrados como skips.
  No se ejecutaron ISO completa/ARM64 protegido/root0/foreignUID/PG actual/Oracle.
- 22artefactos tienen SHA/modo iguales antes/después de RC y restore independiente
  de su incremento. El cierre de fuentes requiere fullbase inmutable, bundle
  incremental nuevo, fsck y comprobación de cada blob/modo/SHA.

La primera compilación fue detenida por el guard al superar su asignación224MiB;
no cuenta como PASS. La reserva quedó intacta. Se eliminó del presupuesto la
copia raw intermedia mediante `artifact_checkpoint.py create --files-from`: lista
JSON de rutas exactas, también verificada contra traversal/duplicados/links.
Esto reasigna256MiB al build sin borrar cachés ni retirar respaldos.35tests de
esa herramienta, incluidos cuatro nuevos, están dentro de125Python. El incremento
actual de22archivos ocupa53744524bytes y requiere el full D05BH retenido,
SHA `7886539d86ec29304ed0bb46a716049bf78b0df601015431f9f78afd3e780d3b`.
Todos cambiaron:0reutilizados; no se atribuye ahorro de payload. Se evitó una copia
raw de261019950bytes y se acreditó el restore completo desde archivo/base.

Dos correcciones de fixtures quedan documentadas: el baseline debía usar `{1}`
en vez de `&1`; la severidad se consulta por DSPMSG usando NUMBER del recibo,
no como columna del recibo SNDPGMMSG. No se repite el envío por esa consulta.
Los logs iniciales se conservan; no hubo fallos finales suprimidos.

Presupuesto workspace64MiB (56binario+4fuentes+4aux),buffer16MiB previo a fuentes;
reservas256MiBworkspace/512MiBtmp. Budgettmp revisado:448build+260restore+
192source-restore+32fixtures MiB, sin raw staging. Sin limpieza nueva. Se preservan
275c/5aaf/86cef/bd451, todas las bases/deltas/evidencias, otras copias/índices/refs,
18outputs congelados y sets previos.54commits históricos originales no disponibles
siguen no disponibles. Evidencia: `evidence/message-file-lifecycle-20261020` del
workspace Cloud y su checkpoint de fuentes independiente.

F05–F13 siguen parciales: recursos/cgroups/registry/políticas, retención/writers,
quotas globales/perfil/físicas, ABI/tipos/locks/transacciones/migración/backups
coordinados, lenguajes/RPG/SQL/ILE/SRVPGM/DSPF/PRTF/admin/mantenimiento firmado y
aceptación instalada. Sin v2. GitHub/API/cuotas/auth/fetch/push/PR/CI siguen
suspendidos por401; cuotas desconocidas y PATCH PR17 pendiente/no intentado.
Último PR17 draft/develop verificado; sin main/merge/force/tag/release/deploy.
Todo relevamiento/desarrollo/pruebas en este mismo Codex Cloud, sin Andrex.
