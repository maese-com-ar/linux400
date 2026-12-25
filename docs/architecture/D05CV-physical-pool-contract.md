# D05CV — contrato físico de pools y lectura sin valores inventados

## Corte de alcance original R05/F05 y R12/F08

| Parte | Existía antes | Desarrollo de esta tanda | Pendiente |
| --- | --- | --- | --- |
| Límites por programa | `service/call.rs` configura RLIMIT_CPU/AS y otros límites en el programa nativo; `compile.rs` tiene caps del compilador. | Sin cambios o ejecuciones de esos caminos. | Aceptación instalada; no son cuota CPU/RSS agregada del árbol de jobs. |
| Presupuesto de admisión | Scheduler suma caps AS declarados de clase por JOBQ/SBS/perfil; D05CU opera JOBQ desde consola. | Sin cambios. | No equivale a consumo físico ni reserva de páginas. |
| cgroups/pools base | `cgroup.rs` contiene prototipos QINTER/QBATCH y setters/getter; `limits.rs` ofrece política acotada e inspector readonly cgroup2. | Contrato tipado de parámetros/readback, validación previa y decoder integrado en el getter existente. | Provisión/autoridad/lifecycle integrado al runtime autenticado, membresía de jobs y observación efectiva. |
| Memoria física/pools completos | No hay gestor completo integrado de capacidad, topología, asignación por subsistema/job ni ajuste dinámico. | Se completa el contrato de configuración finita del subconjunto existente, no un asignador nuevo. | Diseño de capacidad/gestión y enforcement real, reclamación/estado de presión, jerarquía y aceptación de todos esos efectos. |

No se crean pools ni se activan servicios, controladores o permisos. El ensayo
de historial F09 excluido y sus cinco archivos siguen intactos; no se implementa
persistencia/recuperación equivalente.

## Defecto y corrección funcional

El getter anterior hacía `parse().unwrap_or(...)` sobre pesos y PIDs. Un peso de
IO distinto de100 podía aparecer como100 porque el atributo no es un entero
simple. También convertía datos inválidos en límites por defecto. El cambio
elimina esos fallbacks; no consulta otra fuente si falla un atributo.

La [documentación oficial cgroup v2](https://docs.kernel.org/admin-guide/cgroup-v2.html)
define `io.weight` con fila `default` y overrides por dispositivo. `cpu.max`
incluye cuota y período; `max` expresa ausencia de límite. `memory.high` es un
umbral de presión y `memory.max` un cap; no son páginas reservadas. Las restricciones
de ancestros siguen aplicándose. CPU idle puede observarse con peso0.

`pools::PoolReadback::decode(Attributes)` recibe seis buffers nombrados, sin paths:
peso/cuota CPU, pesos IO, high/max de memoria y cap PIDs. Conserva `max`,0 donde
corresponde en observación y mapa de overrides. Rechaza filas duplicadas,
incompletas, no canónicas, overflow, campos extra/ausentes y atributos>4096bytes.
El lector de archivos existente limita cada entrada a4096bytes y preserva errores
de lectura/UTF8. Una lectura de seis atributos no es un snapshot atómico.

`get_workload_pool_readback` conecta ese decoder al camino existente QINTER/QBATCH.
`get_workload_params` conserva su firma pero delega: el tipo legado no representa
overrides por dispositivo o PIDs ilimitados y ahora retorna error explícito en
esos casos, en vez de perderlos. CPU/memoria ilimitadas conservan `max`.
Consumidores legacy que imprimen modo no disponible ante error mantienen ese
comportamiento; no se ejecutan aquí ni se altera WRKSYSSTS autenticado/host NULL.

## Política acotada conectada al prototipo existente

`PoolPolicy` reúne `Limits` ya existente, pesos CPU/IO y memory.high. Reutiliza
sin ampliar los límites previos: período100000µs, cuota1000..6400000µs,
memory.max16MiB..1TiB y pids2..65536. El subconjunto añade pesos1..10000 y
0<high<=max como reglas explícitas Linux/400, no como todos los valores que el
kernel puede observar/admitir. No admite CPU idle ni caps ilimitados al provisionar.
El decoder de observación no reescribe esas configuraciones externas para
hacerlas coincidir con la política deseada.

Conversión/validación de `CgroupParams` ocurre antes de crear/escribir el slice;
los dos perfiles completos se validan antes del primer directorio. Setters CPU
y memoria validan antes del acceso al host. Los defaults previos se conservan.
`matches_readback` compara todos los parámetros y requiere ausencia de overrides
no declarados. Un match sólo significa valores locales coincidentes; no demuestra
delegación, filesystem real, asociación de procesos, uso, capacidad o enforcement.
Los prototipos de escritura siguen sin contrato transaccional/recuperación ante
error intermedio y no se presentan como administración instalada lista.

## Evidencia y frontera

Las pruebas sólo usan buffers y archivos privados ordinarios: formato IO real,
overrides, `max`/idle/PIDs0, perfiles previos, límites de política, rechazo sin
fallback, diferencias de todos los campos y lector acotado/UTF8/missing. El
inspector real previo rechaza esos fixtures como filesystem cgroup2; no se hacen
pasar por kernel. No se invocan getter/setters/provisión sobre `/sys`, acceso a
`/proc`, señales, workers, CALL, terminal/servicio instalado o permisos nuevos.
**PASS15 pruebas Rust distintas,9 nuevas**; Clippy estricto, rustfmt y check
de binarios TUI/SBMJOB. No se repiten tests runtime no afectados. No se califican
las funciones de escritura del prototipo mediante ejecución en el host.

Queda funcional el decoder/contrato y su integración de código en las APIs
existentes. La política deseada sigue siendo un modelo de configuración hasta
provisión/lectura/membresía verificadas en laboratorio autorizado. No se certifica
pool físico operativo, host real, `full`, ISO/ARM64 o aceptación instalada.
Db2 conserva su [lista única pendiente](../plan/db2-driver-prerequisites-20261024.md),
sin SDK/términos/conexiones/reintentos403; D1 cerrado. SLS/TIMI excluidos,
Code for IBM i/TN5250 futuros; sólo Cloud, sin Andrex/Space/merge/tags/Actions.
