# D05AD — Job nativo con DB y vista activa fiel

Avanza R05/F05: observabilidad de jobs/procesos y recorrido crear job → conexión
DB propia → ejecutar proceso → WRKACTJOB. Conserva R06/F06 y demás maestro; WIP,
no G05/full ni distribución aceptados.

## Problema y resultado

El servicio ya filtraba estados activos, pero el panel alcanzado mediante
WRKACTJOB consultaba WRKUSRJOB USER(*ALL). Mostraba jobs terminados/pendientes en
una vista llamada activa. La TUI ahora captura el comando de origen: menú y
WRKACTJOB consultan WRKACTJOB en refresh/auto-refresh; WRKUSRJOB conserva su
historial y USER(*CURRENT|*ALL). Tras SBMJOB se abre historial del usuario actual
para que el job aún queued siga visible. Compatibilidad with_session anterior
se mantiene para llamadas explícitas de herramientas/tests de gestión histórica.

Parametros no soportados/posicionales/USER arbitrario se rechazan sin consulta
alternativa. Respuesta terminal en lista activa es inválida: se purga, no se
finge un filtro correcto en cliente. Detalle/control siguen usando número
capturado y permisos previos; el número nunca se trata como PID.
Referencia funcional:
[IBM WRKACTJOB](https://www.ibm.com/docs/en/i/7.4.0?topic=jobs-displaying-active-using-wrkactjob-command),
extracto oficial indexado: lista activa. No se infieren todas sus opciones ni
cobertura de todos los jobs del host; aquí sólo managed batch durable del runtime.

## Observaciones reales del proceso

WRKACTJOB/WRKUSRJOB/WRKJOB añaden PROCESS_OBSERVATION,PROCESS_STATE,CPU_MS,
RSS_KIB,VIRTUAL_KIB. ProcessSample lee stat/boot del kernel y confirma exactamente
PID+boot_id+start_ticks persistidos antes de asignar datos al job. PID reutilizado
no recibe métricas del nuevo proceso. No señal ni alteración de límites.

[Documentación primaria Linux proc](https://raw.githubusercontent.com/torvalds/linux/master/Documentation/filesystems/proc.rst)
sustenta CPU de proceso en ticks, tiempo inicial, tamaño virtual en bytes y RSS
en páginas. Se convierten con unidades sysconf a CPU acumulada ms y memoriaKiB;
RSS se etiqueta estimate porque el kernel la declara aproximada. Comm puede
contener espacios/paréntesis; parsea tras el último cierre. Rechaza campos
incompletos/negativos/overflow/unidades inválidas. No porcentaje de CPU, medida
instantánea perfecta ni suma de threads/descendientes/DB externa prometidos.

CURRENT significa identidad coincidente al muestrear, no vida continua ni que
el Linux state sea R: S/T/Z son observaciones distintas del estado durable.
NOT_CURRENT/UNAVAILABLE no fabrican ceros. Terminal o sin proceso activo:
NOT_APPLICABLE y valoresNULL; PID histórico puede seguir en fila anterior.
Mediciones son efímeras de consulta, no nueva persistencia/schema scheduler.
Visibilidad mantiene filtros/autoridades existentes; no consulta PIDs de filas
no autorizadas. No se usan observaciones para enforcement/admisión/señalización.

JobView decodifica extensión completa o respuesta legacy sin extensión; formas
parciales/desconocidas o métricasCURRENT sin estado/PID activo fallan cerradas.
F11 del listado y WRKJOB detalle muestran estado Linux, CPU de proceso y memoria
observada; no confundir con presupuestosAS declarados ni cgroups efectivos.
Metadata50 marca extensión de resultados; protocolo1 conserva versión.

## Observaciones en WRKJOB

Desde **Detail**, F12 abre **Lifecycle** y F11 vuelve al detalle.
Las flechas y las teclas de página recorren las 15 observaciones. F5
vuelve a consultar el servicio con el mismo número de trabajo. Si la
autoridad se revocó, cambia el número o el contenido es inválido, la
pantalla descarta las observaciones anteriores.

El cliente admite una tabla de trabajos sola y, para un único trabajo,
la tabla adicional de dos columnas `FACT` y `OBSERVATION`. Se rechazan
hechos desconocidos, duplicados, incompletos y estados no reconocidos.
La observación de una espera o de un cierre local no confirma el resultado
de una transacción SQL. La pantalla mantiene esa distinción y no libera
recursos ni reintenta la entrega.

## Recorrido DB real cloud

Imagen PostgreSQL fijada ya estaba en cache; se inspeccionó sin pull. La sonda
existente --batch se amplía sobre DB nueva temporal, Unix socket privado,
SCRAM efectivo, listen_addresses vacío y contenedor sin red. No Oracle, bases,
usuarios o credenciales reales. Runtime recibe config administrativa0600 y
cada sesión batch abre conexión/job PostgreSQL propio, sin credenciales elegidas
por el programa. Este bloque no crea comando nuevo de conexión.

Fuente C guardada/catada, CRTPGM y SBMJOB CALL reales: UPDATE0→41, pg_sleep(5),
UPDATE→42, descriptor autenticado, workerUID no-root. La sonda observa Running
con PID real y mediciones, panel WRKACTJOB80×24/132×27 y detalle F11; al finalizar
exige Completed, valor42, joblog nativo, ausencia de panel activo y presencia
WRKUSRJOB. No mide CPU del servidor PostgreSQL como CPU del PGM.

Resultados concretos y evidencia en resume.md y
output/validation/cloud-f05-active-db-jobs-20261011. Se revalidan regressiones
SQL/records/transacciones/roles/QTEMP con la misma sonda; no gates completos.

## Límites restantes

Registry de jobs interactivos y totalidad de procesos de host, CPU porcentual/
intervalos/estadísticas retenidas, recursos agregados y enforcement cgroups full,
program queues/ABI/backends completos, recuperación instalada/power-loss y QA
independiente siguen abiertos. CALL sigue30s y clases sólo reducen: jobs largos
no están resueltos ni se elimina ese contrato. No demo ISO aceptada por prueba
cloud, ni DB administrada/distribución/Oracle. No push/Actions ni host permissions.
