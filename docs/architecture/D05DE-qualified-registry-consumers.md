# D05DE — consumidores del registro calificado

27/10/2026. R02/R05, continuación de D05DB/DC/DD y desarrollo sobre
`4a0722b0b1b0e9d7bb1135041bd6f022acf89934`. Se corrige una brecha concreta:
las tablas/proyecciones ya admitían biblioteca/nombre, pero el handler de
subsistemas, su resolución de catálogo y el decoder de consola aún imponían QSYS.

## Código conectado

`canonical_name` interpreta una referencia antigua sin biblioteca exclusivamente
como `QSYS/nombre`. Una referencia explícita conserva biblioteca y spelling;
no hay LIBL, QTEMP, case folding nuevo ni adopción de reemplazos. `query_key`
convierte la consulta al namespace del snapshot: formato16 sólo QSYS y su
normalización de entrada histórica;17 mantiene la identidad calificada exacta.

Los helpers reales `batch::catalog_identity`/`Manager::authority` resuelven esa
biblioteca, conservan las autoridades existentes de biblioteca y objeto y exigen
su tipo e ID persistente válido. Rechazan aliases de biblioteca, symlinks de objeto
y enlaces múltiples con los controles ya existentes. No se sustituye un OBJID por
un inode. `verify_binding` mantiene además la identidad autenticada del caller.

`L400WRKSBS`/`L400DSPSBS` usan esos helpers y emiten nombres completos una sola vez.
APPA/WORK y APPB/WORK no se mezclan. Detalle exige el OBJID revisado cuando se
proporciona; listado omite asociaciones actualmente inaccesibles/reemplazadas.
Cancelación cooperativa rechaza la respuesta completa antes de publicar tablas.
El handler sigue siendo de sólo lectura y se integra en el despacho preexistente.

El decoder/renderizador `BatchRegistry` acepta identidades permanentes calificadas
y verifica selección, OBJID, count y asociación queue/subsystem usando el mismo
código puro del refresh real. Se preservan las acciones Enter/F5 y sus checks;
no se introduce canal, fallback local ni nuevo comando operativo.

## Definiciones inmutables

Las reglas de routing y referencias JOBD antiguas bare siguen significando QSYS.
Selección, captura y revalidación comparan ese nombre canónico junto al ID exacto.
Una nueva captura conserva la representación del binding; una política antigua
conserva la suya al revalidar. Spec/OBJID/digest de regla y clase, límites, prioridad
y datos de routing siguen fijados. No hay nueva selección al verificar, refresh de
políticas ni fallback a otra regla si la ganadora está excluida.

La unicidad de secuencias rechaza también la colisión `SBS`/`QSYS/SBS`, incluso si
los IDs difieren. Los scans conservadores de dependencias JOBD/routing comparan
bare/QSYS de forma coherente, preservando su comparación histórica de mayúsculas
y su protección por ID. No se reserializa ni cambia versión/digest de definiciones.

## Evidencia y límites

[Recibo de comandos](../plan/d05de-registry-evidence-20261027.json):24 pruebas core
seleccionadas y2 de consola PASS;9 nuevas. Se ejercitan codecs y handlers del
producto, catálogo/xattrs/autoridades reales sobre archivos propios sintéticos,
legacy16, homónimos, reemplazos, alias, cancelación, dependencias inmutables,
colisiones y revalidación de routing. La consola consume las respuestas efectivas
del handler en el mismo corte y renderiza en80x24/132x27 sin terminal ni sockets.
La copia de esas respuestas versionada permite repetir sus unidades solas.

No se abrió Scheduler operativo/worker/servidor ni se ejecutó main/entrada
instalada, F09, historial, journal/recovery, señales, engine real o migración.
Los IDs/archivos/grants de fixture no conceden acceso fuera de su raíz temporal.
No se acredita una carrera de mutación externa del filesystem, compatibilidad
IBM general, ISO/ARM64/musl/XML ni aceptación instalada con estas pruebas.

**Sigue faltando código** para activar operación17: escritores/selección de
configuración del scheduler, bootstrap no-QSYS, admisión/defaults y creadores
JOBD/routing calificados, y coordinación durable de todos sus sidecars. El runtime
normal continúa en16 y rechaza17; este cierre no cambia ese gate ni migra datos.
Los creadores actuales de JOBD siguen guardando su perfil bare versionado; no se
inventa una versión nueva para declarar el circuito completo.
