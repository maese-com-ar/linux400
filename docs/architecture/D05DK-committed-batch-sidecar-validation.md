# D05DK — validación pura del componente batch comprometido

27/10/2026. R02/R05/F05 sobre `55c62fac8f82f765ff5797f1b555ab88a4a80887`.
Separa una parte implementable del lector existente: header y páginas **referenciadas**
validados en memoria. No crea otro formato de archivo, archive, writer, dispatcher
o recuperación. No se modifican los cinco archivos F09.

## Código conectado

`batch/log/committed.rs::header/assemble` comparte el control de identidad,
versión/capacidad y ensamblado con `batch/log.rs::read`. Este último ahora llama
esas funciones antes de su inspección de entradas de directorio. El I/O de
lectura sigue detrás del loader del lector, con sus controles existentes de
propietario/tipo/aliases/modo/límite. La extracción no elimina esos controles.
`pages::decode` es el mismo decoder/pin/identidad que usa `pages::read`, separado
del acceso a filesystem. `History::validate` sigue comprobando secuencias,
intent/result, comandos/depth/codes/references sobre el conjunto ensamblado.

`Candidate::validate_committed_batch_log(number, header, pages)` es el consumidor
calificado17 de esa lógica. Revalida el cohort completo (incluido catálogo cuando
lo tiene), obtiene la asociación durable por número de job y sesión exacta,
y llama al inspector de bytes puro. No recibe una identidad autenticada, no busca
otra sesión y no adopta un número sin binding. Los cambios de queue/contexto/
directorio o catálogo incoherente fallan antes de aceptar el componente.

El inspector exige exactamente las páginas declaradas en el header y sus digests,
job/session, ordinal y tamaño. Los límites existentes se conservan: header/página
256KiB, páginas referenciadas hasta15, 1024 eventos por página y hasta16384 eventos
ensamblados. No se omiten páginas faltantes ni se aceptan páginas extra como si
estuvieran comprometidas. Un header ausente no se fabrica vacío en la API pura.
La compatibilidad de archivo ausente del lector instalado conserva su rama previa.

El resultado sólo informa número, ID de sesión suministrado/coherente, cantidad
de eventos/peticiones pendientes/páginas y hashes. No retorna instrucciones para
ejecutar, completa peticiones pendientes, escribe resultados o promete efecto
exactamente una vez. Pendientes son datos observados, sin replay o compensación.
No es una captura consistente de directorio vivo, prueba de autoridad/procedencia
o un nuevo Approval. Un informe sobre un snapshot viejo no acredita frescura de
la selección o permisos actuales del runtime.

## Frontera preservada

`pages::publish`, `verify_entry`, `log::append/write`, cuotas/reservas/retención,
la inspección de páginas no referenciadas y `Scheduler::open` no se modifican ni
se ejecutan en este corte. La extracción de funciones puras no levanta una
negativa anterior ni reproduce ensayos de caída, señal, reinicio o recuperación.
La conexión del lector operativo se compila/revisa, sin abrirlo sobre archivos.
Las pruebas nuevas sólo usan vectores propios finitos en memoria y los codecs del
cohort; no usan el fixture operativo de Manager/Worker/JobSession.

Sigue faltando conservación/coordinación durable del **conjunto externo completo**
de archivos y sus metadata bajo la selección, incluida una política explícita para
entradas no referenciadas. Este validador de componente comprometido no debe
usarse para ignorarlas, purgarlas o presentarlas como migradas. No cambia
Candidate1/2, manifiesto1/2, selector o formatos de log1/2/página1; el paquete D05DJ
no incorpora bytes de logs por este cambio.

También restan extracción/publicación instalada de objetos con sus autoridades/
metadata y consumidor/mutaciones Scheduler/Manager17. Esas uniones de código no se
confunden con la aceptación instalada: ejecutar el lector completo, publicación,
instalación, journal/recovery/F09 y runtime permanece fuera del ensayo autorizado.
No existe una denegación nueva de este corte ni se reconstruyó el evento F09.
La siguiente coordinación debe diseñarse sin invocar esas operaciones excluidas;
no basta habilitar el gate o crear un scheduler alternativo.

## Evidencia

[Recibo](../plan/d05dk-sidecars-evidence-20261027.json): 65 pruebas Rust PASS
(63 core/2 TUI, 4 nuevas puras), Clippy estricto core/TUI y formato focalizado PASS.
Pruebas puras para header
legacy, página1024+eventos activos, pendiente sin replay, identidad y set exactos,
digest/ordinal/capacidad, corrupción entre páginas y todos los bindings del cohort.
Incluyen rechazo de número no asociado, sesión/queue/contexto/directory alterados
y catálogo incompleto, sin conceder identidad real a los valores sintéticos.

No writer/read filesystem de logs, publicación parcial, fallos inducidos de I/O,
reapertura, main/serve_connection/Worker/CALL, motor real/Db2, espera humana,
permisos/host/cgroups o servicios. No SDK, licencias, credenciales, claves o trust
PTF. ISO/ARM64/musl/XML y aceptación instalada no se acreditan. El criterio de
biblioteca/objeto y sesión se conserva del código/contratos existentes, sin nuevas
suposiciones IBM, DDS o futuros TN5250/Code for IBM i.
