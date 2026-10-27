# D05DJ — definiciones exactas en el cohort existente

27/10/2026. R02/R05/F05 sobre `2cc6b82189c74163fc48cf3092644689d748b128`.
Extiende el paquete D05DI; no crea otro instalador, archive genérico o dispatcher.
El siguiente recorrido ahora incluye datos de definición además de sus referencias:
input → validadores existentes → generación inmutable → selector único →
lectura conjunta revalidada/Registry/CLI. No activa el scheduler17.

## Contrato y alcance

El envelope existente permite `catalog`, string JSON con una lista de
`{kind, reference:{spec,id,digest}, payload}`. `kind` sólo admite *JOBD, *CLS y
*RTGE. Cada payload es un string con sus bytes UTF-8 originales: no se reserializa,
reescribe su nombre, retargetea su cola o altera su digest. El orden exterior se
canoniza por nombre exacto. Se preservan los formatos de definición existentes,
incluidos JOBD1–4 bare/QSYS, JOBD5 calificado, class1–4 y routing1–2. No formatos
IBM ni compatibilidad general por esta extensión local.

Se reutilizan `shape`, `Class::validate`, el decoder/rule de routing y
`routing::capture` para comparación de datos. No se ejecuta selección nueva de
routing ni callback de autorización ficticio. La comprobación requiere:

- Referencias exactas, tipo/ID/digest y contenido; sin nombres o IDs ambiguos.
- Límites de payload32KiB y catálogo16MiB/4096 definiciones. El límite total de
  stdin de la herramienta anterior se conserva; no se amplían cuotas del runtime.
- Default de cola JOBD en el namespace del registro y pin cuando lo tiene el
  formato original. JOBD1 no adquiere un pin inexistente ni sirve como admisión.
- Clase de cada JOBD, clase exacta/limits del routing y pin de subsistema.
- Ancestros `previous` del mismo tipo con referencia exacta; se rechazan faltantes
  y ciclos, sin recursión no acotada ni fabricación de revisiones anteriores.
- Políticas capturadas de **todos** los jobs y plantillas de cursores: clase,
  límites, aging y routing contra las definiciones suministradas. El default JOBD
  no se confunde con un override de cola ya admitido. No se impone igualdad de
  prioridad o library list actuales que el contrato existente no garantice.

El conjunto suministrado es un cierre de dependencias, no prueba de que se haya
capturado el catálogo vivo completo o una instalación quiescente. Los tipos,
identidades y digests siguen siendo datos del owner offline: no acreditan origen,
autoridad, xattrs, grants, Approval nativa o trust PTF. La futura extracción y
publicación instalada debe mantener los checks de biblioteca/objeto existentes.
No se instala la metadata de catálogo ni se hace una admisión real en este bloque.

## Persistencia y compatibilidad

Sin `catalog` se conserva candidato/manifiesto1 y exactamente el alcance anterior
de tres documentos. Un catálogo explícitamente vacío no equivale a omitirlo:
se rechaza si existen políticas que necesitan definiciones. Con catálogo se usa
candidato/manifiesto2 en **el mismo paquete/selector**; añade `catalog.json` y
sus hashes de entrada/salida. ABI2/resource3 y formato de registro17 no cambian.

El protocolo de D05DI sincroniza los cinco archivos de la generación, valida el
conjunto y sólo entonces reemplaza el selector. La lectura exige exactamente los
archivos declarados, revalida los payloads y sus dependencias y no devuelve un
conjunto parcial. Puede reemplazar una selección1 por una2; no permite omitir
silenciosamente el catálogo de una selección2. Generaciones anteriores se
conservan. Un error de lectura/confirmación bloquea la instancia; no hay replay,
rollback, reparación o reapertura tras error en las pruebas. Sigue sin afirmarse
poison persistente entre procesos, durabilidad tras pérdida eléctrica o defensa
contra un adversario que controla el mismo UID/árbol privado.

La CLI existente `--cold-candidate`, `--package-new`, `--package-replace` e
`--package-inspect` usa este mismo código, sin otro comando de activación.

## Sidecars externos y frontera exacta

Sessions y pools ya forman parte del cohort desde D05DD/D05DI. En cambio los logs
externos de batch se leen en `service/batch/log.rs::read`, que combina header,
páginas, validación de eventos y comprobación de páginas publicadas parcialmente.
Su writer `append/write` forma parte del circuito de historial. No se incorpora
ese circuito al paquete, ni se ejecutan sus ensayos o se copian opacamente sus bytes
como si estuvieran validados ni se sustituye con otro formato bajo un nuevo nombre.
`history` y otros campos no declarados siguen rechazados por el envelope.

Pendiente: contrato completo de conservación/coordinación de esos sidecars y
metadata/autoridades instaladas, consumidor/mutadores de Scheduler/Manager.
`Scheduler::open` conserva el gate17 y su recuperación no se ejecutó. La prueba
instalada de ese camino requiere separar explícitamente su alcance del historial/
recovery/F09 excluido; esta orden no lo levanta ni reconstruye la denegación cuyo
evento original no está disponible. Es una frontera no ejecutada, no una nueva
denegación del servicio ni motivo para afirmar todo el desarrollo bloqueado.

Referencia funcional disponible: nombres biblioteca/objeto y pins del contrato
[D05DB](D05DB-qualified-job-registry.md), los lectores/productores reales de
[D05DG](D05DG-qualified-jobd-producer.md), y el paquete de
[D05DI](D05DI-cohort-candidate-provision.md). No se necesitaron fuentes nuevas ni
se reintentaron URLs denegadas; las representaciones anteriores se conservan.

## Evidencia

[Recibo del corte](../plan/d05dj-catalog-evidence-20261027.json): 61 Rust PASS
(59 core/2 TUI, 7 nuevas), 35 controles CLI (10 nuevos/25 de regresión), build,
Clippy estricto core/TUI y formato focalizado PASS. No se repite la suite global.
Las fixtures propias
incluyen clase base distinta de clase de routing, todos los jobs y un cursor,
ancestros e identidades homónimas. Se ejecutan Rust/CLI y persistencia de artefactos
reales; catálogo, jobs, sesiones, procesos y pools son datos sintéticos. No se
invocan commands/PIDs guardados, servicios, Worker/CALL, motor real, historial,
journal/recovery/F09, hostsecurity o instalación. No calificación ISO/ARM64/musl/XML
ni Db2 por estos resultados. Sin claves/credenciales/licencias, CI, merge o deploy.
