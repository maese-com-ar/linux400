# Desarrollo vigente y dependencias — 27/10/2026

Actualización29/10: [reconciliación completa del preliminar](preliminary-reconciliation-20261029.md)
incorpora incrementos Cloud, LLVM acotado y fix SEU; conserva este mapa como
evidencia fechada, sin convertir cierres de componentes en gates del sistema.

Reconciliado tras D05DL/D05DM y coordinación pura D05DN sobre
`a9a2f479d314cd980445dd30e382b1177c4976ad`; el SHA de publicación y recibos se
registran en el cierre. El [plan maestro R01–R15/F01–F13](implementation_plan.md)
sigue vigente. No se recorta un requisito por falta de entorno o permiso, ni se
hereda aceptación de los cierres históricos o sus contadores de tests.

## Conjunto independiente terminado

[D05DL](../architecture/D05DL-complete-cohort-prepublication.md) integra captura
catalogada autorizada, prepublicación pura compartida con el publisher real y
coordinación del conjunto externo batch observado con metadata/bytes exactos.
Una generación/selector del paquete existente compromete state/sessions/pools,
definiciones y archivos; consulta revalida sin acudir al origen. No modifica el
origen, grants, objetos instalados o jobs, ni elimina entradas desconocidas.
No es backup global de Linux/400, captura atómica de una instalación viva o SLS.
[Recibo actual](d05dl-cohort-evidence-20261027.json): componentes y CLI reales,
datos/objetos/jobs/sesiones/procesos y raíces de fixtures sintéticos explícitos.

## Mapa consolidado; código faltante separado de ejecución

| Circuito original | Desarrollo que existe | Código o contrato que todavía falta | Dependencia y aceptación separadas |
| --- | --- | --- | --- |
| R02/R05/F05: objetos batch, colas, scheduler | Registro17 y escritores de configuración compartidos, JOBD5/routing/consultas/controles calificados; captura→preflight→paquete completo de batch probado con autoridades existentes; D05DM comparte decisiones y recibos normales16/17 con Scheduler; D05DN prepara conjuntamente state/sessions/pools/catálogo con los reductores reales, probado en memoria. | **Backend durable y selección instalada17**, con sesiones/pools/logs/procesos coordinados. Decisiones/recibos y propuestas conjuntas ya existen en D05DM/D05DN; no equivalen al commit operativo del conjunto. El paquete frío no es ese backend. Publicación/restauración instalada de metadata conserva su frontera; guardar atributos no los aplica. | Camino crítico concreto: `Scheduler::open` rechaza17 antes de recuperación; Manager después abre stores y coordina bootstrap/launch/reap. No retirar el gate o crear un runtime paralelo. La conexión operacional y su protocolo de incertidumbre/journal/recovery están excluidos; no se ejecutan por esta orden. |
| R07/F06: Db2, PF/LF y SQL uniformes | Puertos/modelos D1,23 operaciones enumeradas y soporte PostgreSQL actual; acceso por registros y SQL caller-owned con tipos/NULL/locks/transacciones en perfiles nativos. | **Driver Db2 real**, dialecto/binding y23 hooks, integración del catálogo/PF/LF/SQL y garantías globales todavía no implementadas/calificadas para ese motor. No equivale a cambiar el nombre del adaptador PG. | [SDK/headers/API, hash y términos exactos](db2-driver-prerequisites-20261024.md), soporte x86 GNU frente a Alpine/musl/ARM y posterior autorización de preparación. No descargar, aceptar licencias, conectar o reintentar403. Ejecución sintética no acredita motor real. |
| R10/R11/F07: DDS y salidas | DSPF/PRTF, creadores, formatos/bindings, intercambio/paginación/totales y spool en subconjuntos; consumidores C/RPG/COBOL y destinos/routing finitos. | **Condiciones/opciones/indicadores/SFLCTL completos** y operación de destinos/retención fuera del perfil siguen parciales. No basta reconocer keywords o cambiar el nombre de parámetros del modelo. | Faltan reglas primarias completas de columnas/conectores/continuaciones, keywords condicionables y relación SFL/control/visibilidad/limpieza/página: [contrato y fuentes bloqueadas](../architecture/D07DG-dds-conditions-sflctl-spec.md). No inferirlas ni reintentarURLs denegadas. Impresión/terminal instalada no se prueba en memoria. |
| R03/R05/R06/R12/F04–F08: seguridad, mensajes y recursos | Tipos/ownership/autoridades, presupuestos/prioridad/aging, pools lógicos, mensajes/colas/DTAQ/data areas y vistas administrativas tienen implementaciones por componentes. | Lifecycle/precedencia AUTL y políticas operativas/retención/contabilidad completas siguen parciales; integración física de recursos todavía tiene partes ausentes. No declarar seguridad o administración integral por codecs/modelos. | Se conservan las políticas existentes y exclusiones AUTL/host. Ejecución multiUID, join/enforcement cgroups, servicios/sshd/host y apagado real están fuera. El fixture no concede permisos ni demuestra enforcement físico. |
| R13/R14/F09–F10: guardar/restaurar, JRN y PTF | Archivos y herramientas de componentes, inspección PTF y observación JRN; bundles del **código** restaurables en este Cloud. | **Consistencia/recuperación de nodo, journals operativos, PTF firmado/apply/remove y migraciones globales** siguen abiertos. Source bundles y el paquete batch no son esa implementación. | F09/ensayo denegado permanece fuera; evento original acción/target/reason no disponible, no reconstruido. PTF requiere envelope/algoritmo/trust/lifecycle estables; firma de objetos IBM no define un archive local. No claves, confianza, apply o replay por inferencia. |
| R01/R04/R08/R09/F04/F07: experiencia, lenguajes y aplicación | Consola SSH/TUI tipo5250, contratos CL, fuentes/PDM/SEU/build/debug, ABI local A3/E2, servicios y perfiles C/RPG/COBOL/SQL/DDS con productores/consumidores en proceso. | Contratos y cobertura fuera de los subconjuntos publicados siguen parciales: RPG fijo tradicional y semántica/operaciones generales no se inventan. La aplicación completa aún debe cerrar sus circuitos de datos/pantalla/batch en el runtime objetivo. | [Mínimos de producto y diferencias](implementation_plan.md), [Context2/GnuCOBOL/grafo](../architecture/D07FI-context2-resource-graph.md). Separar set de builds propios revisados/admisión en destino de código existente; no declarar compatibilidad IBM general ni aceptación instalada por fixtures. |
| R15/F10–F13: distribución y aceptación | Recetas/builds/bootstrap/gates y perfiles dev/degraded/full documentados; código de integración debe evaluarse por sus uniones reales. | Adaptación final del destino y cualquier unión pendiente del candidato no se considera escrita por tener un gate. No se publican releases mientras esos pendientes existan. | ISO/install→signon→compilar/aplicación→SQL/batch→persistencia/IPL, ARM64 y musl/full necesitan aceptación real. En esta tanda no se instalan/activan servicios, ejecuta Worker/CALL o se usa Oracle. Tests Rust/PG históricos y SignOn solo no certifican la ISO. |

## Frontera esencial actual del recorrido preliminar

El conjunto offline D05DL no necesita otro conversor para los archivos que cubre.
El núcleo de decisiones/recibos normales de ese camino se implementó en
[D05DM](../architecture/D05DM-pure-operational-state.md) sin I/O ni recuperación.
La coordinación pura sobre los cuatro documentos se cerró en
[D05DN](../architecture/D05DN-joint-operational-proposals.md), incluidos bind/
membresías y preimagen. El backend/runtime17 durable y su selección instalada siguen pendientes de
código: ni el paquete ni esas funciones puras son ese backend. Necesita resolver
la coordinación de **estados activos/inciertos y efectos** con el runtime existente;
no se elimina la condición fría para simularlo.

La acción excluida se identifica como abrir/activar esa integración de
`Scheduler::open`/Manager, sus writers y recuperación/journal/historial, sobre una
instalación. El riesgo es adoptar sesiones/procesos inciertos o duplicar efectos.
La autorización actual cubre código/pureza/fixtures, no esa operación, y no hay
evidencia nueva que permita reintentar el evento F09 original. No se solicita una
aprobación genérica para «continuar todo»: el alcance y los riesgos deben quedar
concretos antes de cualquier ensayo instalado.

Esto no convierte toda función pura futura en prohibida ni declara agotado el
roadmap. Las partes que tienen contratos y están dentro del conjunto solicitado
se implementaron y probaron juntas; los insumos esenciales y prohibiciones de la
tabla no se resuelven inventando reglas, mocks de motor o dispatchers alternativos.
No se divide ese cierre en nuevas variantes periféricas de metadatos.

SLS/LIC/TIMI y objetos/direcciones persistentes originales siguen en análisis,
no una nueva implementación autorizada. TN5250 y Code for IBM i permanecen
features futuros diferidos, sin reducir la intención futura del100%. Ninguno es
criterio de cierre de la versión actual. No merge/tags/deploy/CI ni cambios de
credenciales, licencias o seguridad del host; reservas y cadenas protegidas.
