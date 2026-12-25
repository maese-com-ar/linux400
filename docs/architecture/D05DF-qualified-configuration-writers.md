# D05DF — escritores de configuración compartidos

27/10/2026. R02/R05/F05, sobre `eae51011168e93f5d5cfec34dd949c730f50b115`.
Se cierra otra brecha de código: aunque el codec17 conservaba presupuestos y
configuración calificada, sus escritores todavía validaban esos targets como
nombres bare16. No se activa una instalación ni se añade una ruta de dispatch.

## Integración

Las funciones existentes `Scheduler::configure_subsystem`, `configure_queue` y
`change_reviewed_queue` llaman ahora los mismos primitivos de mutación que el
componente `Registry`. No se duplica la lógica de settings ni se crea un scheduler
alternativo. `resources::set` usa el namespace del documento para cola/subsistema;
los perfiles conservan su nombre bare y el contrato separado de perfil/UID.

`validate_key` conserva16 bare y17 biblioteca/nombre exacto, y rechaza versiones
incompatibles antes de aplicar estas ediciones. Se preservan las reglas existentes
contra mover una asociación fijada, mover una cola con intentos reclamados y
cambiar el OBJID revisado. No se amplía la semántica de permisos ni límites físicos.

En `Registry` las operaciones de configuración requieren el `Reference` exacto
(nombre+ID) para subsistema/cola. Permiten actualizar settings, hold/max y presupuestos
AS declarados por los mismos contratos tipados; esto no es aprobación ni autoridad.
No se accede a RSS/cgroups o procesos y no se instala un presupuesto por perfil a
través de una referencia de cola.

Como las mutaciones de registro existentes, clonan el candidato completo, editan,
validan y serializan antes de sustituirlo en memoria. Un error conserva todos los
campos previos. El gate frío se evalúa antes: un intento activo o incierto no
reconocido bloquea cada edición; no se modifica ese intento para dejarla pasar.
Ningún fallo implica replay, reconocimiento automático o compensación de efectos.

## Recorrido comprobado

La fixture conjunta D05DD pasa por los codecs reales de state/sessions/pools.
Se configura subsistema y cola, hold/max y presupuestos, y se consultan las tablas
reales `JobQueueView`/`JobQueueBudgetView`. La salida vuelve a validar conjuntamente
los tres documentos. Sessions y pools se conservan byte a byte en su formato
canónico; jobs, cursores, IDs, contexto y políticas también permanecen.
Además, configuración→handler autenticado de catálogo→decoder/renderizador de
consola usa los valores nuevos ACTIVE3/RELEASED4, en80/132 columnas sin sockets.
APPA/WORK y APPB/WORK tienen settings y presupuestos independientes. Límites inválidos,
ID obsoleto, asociación distinta, mezcla de namespace o intento incierto dejan el
candidato íntegro. Se prueba también el mismo camino de mutación en Snapshot16.

[Recibo](../plan/d05df-configuration-evidence-20261027.json):35 pruebas core y2 de
consola en la regresión seleccionada;5 nuevas. Código y consumidores reales,
pero documentos/IDs/grants siguen siendo sintéticos. El resultado no acredita
operación de jobs ni persistencia física del scheduler en17.

## Pendiente delimitado

El writer durable instalado `Scheduler::change` se conserva y se compila, sin
invocarlo en estos ensayos. `Scheduler::open` **sigue rechazando17** antes de
sesiones/recovery. No se ejecuta una apertura alternativa ni se convierte un store.
Siguen faltando selección/bootstrap17, defaults/admisión y productores versionados
de definiciones JOBD/routing calificadas, así como coordinación/activación durable
de todos los sidecars. Esto es código pendiente, distinto de aceptación instalada.

No se ejecutan Worker/CALL, main/servidor, JobSession instalada, espera humana,
F09/historial/journal/recovery/señales, motor real, Db2/SDK o controles del host.
No ISO/full/ARM64/musl/XML por estas pruebas ni compatibilidad IBM general. No nueva
CLI de control, confianza, credencial, política o característica futura.
