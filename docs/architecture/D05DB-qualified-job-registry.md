# D05DB — registro calificado y conversión fría del estado de jobs

24/10/2026. R02/R05/F05. Incremento técnico autorizado: biblioteca/nombre+OBJID,
lectura compatible del formato anterior como QSYS, candidato de conversión
explícito en frío sólo sobre fixtures. No cambia autoridades ni opera una
instalación. No cierra R05 ni la migración integral del scheduler.

## Flujo funcional y frontera

`scheduler::registry::Registry::read(bytes)` lee el documento completo de estado
16 o17. El16 se valida primero con sus reglas originales y se proyecta como
QSYS/nombre en memoria. No abre Scheduler, no cambia estados de jobs, no hace
recovery, claim, replay, llamadas de producto ni I/O. Formatos1–15 necesitan su
contrato de upgrade existente: este conversor los rechaza, no los adivina.

`encode_cold()` produce el candidato17 sólo por una llamada explícita. Rechaza
Starting, Running, RunningHeld, Ending e Interrupted sin reconocimiento. Los
resultados históricos Completed/Failed/Ended/Cancelled y los intentos ya
reconocidos se conservan. No lee PIDs ni prueba que un runtime esté apagado:
la ausencia de claims es una condición necesaria, no evidencia física de frío.
Quien use el componente debe aportar un snapshot offline coherente; aquí se
ejecuta exclusivamente con fixtures propios, sin servicio vivo.

El runtime instalado continúa escribiendo16. `Scheduler::open` rechaza17 antes
de abrir sesiones o ejecutar la recuperación existente. No existe comando,
worker o fallback nuevo que active el candidato. Cambiar a mano state.json no
es una migración soportada.

## Representación y conservación

17 mantiene el esquema tipado Snapshot y cambia exclusivamente las referencias
de namespace del registro:

- Claves de subsystems, queues y sus asociaciones/catálogos.
- QueueBinding de catálogo, cada job y cada cursor.
- queue de los jobs y de la plantilla de admisión de cursores.
- subsystem capturado en routing de jobs y plantillas.
- Claves de presupuestos de colas y subsistemas.

Las referencias son exactas biblioteca/nombre; ID se conserva separado y fijado
en el catálogo/binding. `QualifiedName` reutiliza validación de componentes del
repositorio, rechaza QTEMP y selectores/rutas; no pliega mayúsculas, busca LIBL o
adopta un OBJID nuevo. No se proclaman reglas generales de nombres IBM.

Números y next_number, command literal, contexto y perfiles, definición JOBD/CLS
y sus digest/IDs, políticas/límites/prioridad/aging, proceso capturado y resultado,
series/ordinales, calendario/TZif/cursor y sus posiciones permanecen. Las claves
de presupuestos por perfil y sus límites tampoco cambian. Configuraciones16
sin pin permanecen sin pin: no se inventan identidades ni autoridades.

El validador existente de Snapshot, recurrencias, cursores, routing, recursos e
IDs sigue comprobando el documento entero. Namespace homogéneo:16 sólo nombres
sin calificar;17 sólo calificados, incluyendo referencias anidadas. La lectura
rechaza miembros JSON duplicados, incluso escapes equivalentes, y claves
numéricas no canónicas (`1`/`01`) antes de que un mapa pueda perder historial.
Campos desconocidos, asociaciones inconsistentes, versiones no soportadas,
identidades repetidas y trailing JSON se rechazan. Entrada y salida tienen el
límite existente de16MiB; no se aumenta una cuota del runtime.

## Registro y consumidor

`Reference::new("APPA/WORK", "queue-id")` fija nombre+ID.
`register_subsystem` y `register_queue` comparten las decisiones de inserción del
core16; no son wrappers de resultados simulados. Crean subsistemas inactivos y
colas retenidas; asociación/IDs/límites se validan en un candidato completo antes
de sustituir el estado en memoria. Un fallo deja todos los campos anteriores.
El componente de confianza no autentica al caller ni concede derechos.

`queue(&reference)` consulta nombre e ID exactos; no resuelve otro objeto del mismo
nombre ni acepta reemplazo. APPA/WORK y APPB/WORK pueden coexistir con settings,
asociaciones e IDs distintos. La prueba registra ambos mediante estos métodos,
serializa un archivo de fixture, vuelve a leer y consulta el contenido real.

```rust,ignore
let mut candidate = Registry::read(&offline_fixture_bytes)?; //16 -> QSYS view
candidate.register_subsystem(&Reference::new("APPA/SBS", "sid-a")?, 2)?;
candidate.register_queue(
    &Reference::new("APPA/WORK", "qid-a")?,
    &Reference::new("APPA/SBS", "sid-a")?, 2,
)?;
let converted_fixture_bytes = candidate.encode_cold()?; // no installed write
```

## Evidencia y lo todavía ausente

Pruebas de componente usan documento16 sintético completo con seis jobs, cursores,
recurrencia, routing, presupuestos y recibos de proceso sintéticos. No ejecutan
esos PIDs/commands ni observan /proc. Verifican conservación, roundtrip17,
colisiones entre bibliotecas, sustitución/IDs, estado activo/incierto, corrupción
JSON, tamaños y el rechazo de17 por el scheduler normal. Las regresiones de
registro16/routing preservan su comportamiento; sus claims lógicos sintéticos
no lanzan procesos ni implican aceptación de un executor.

Faltan integración de servicios/comandos/TUI con claves calificadas y una
migración coordinada de sessions.json, metadata de pools, referencias de JOBD y
reglas catalogadas, logs/sidecars externos y sus bindings de directorio. Este
conversor **sólo** cubre el componente state.json en bytes. No mueve archivos,
recataloga objetos, reescribe historial externo ni convierte datos instalados.
La activación instalada sigue excluida donde cruza F09, sin dispatcher alternativo.

F09 y sus cinco archivos intactos. Sin cambios AUTL, recibos/caducidad, cuotas,
host/cgroups/seguridad, Db2, servicios, bibliotecas instaladas o mantenimiento
PTF. No ISO/full/ARM64/musl/reinicio calificados por estos fixtures GNU. Code for
IBM i/TN5250 siguen futuros; SLS/TIMI/LIC no se implementan por este trabajo.

Resultado focalizado:17 pruebas únicas PASS (5 nuevas y12 regresiones), Clippy
estricto core/tests, rustfmt y check TUI PASS. No se repite la suite completa ni
se traslada esa evidencia a aceptación instalada.
