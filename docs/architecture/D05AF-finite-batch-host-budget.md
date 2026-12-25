# D05AF — ejecución batch durable con presupuesto finito del host

2026-10-12. Continúa D05AE, resuelve el bloque acotado de separación entre espera
del cliente y ejecución batch. No establece límites IBM ni acepta full/G05.

## Adaptación Linux explícita

`l400-runtime --batch-execution-seconds N` es configuración de arranque del host,
no parámetro SBMJOB/CALL/CLS ni input del cliente. Rango finito1..120s, default30s
sin cambios.120s es techo conservador de este prototipo de integración, no máximo
operacional OS/400. El test opta45s en fixture descartable; ningún despliegue cambia.
No hay *NOMAX, duración cero/infinita, cambio de deadline interactivo ni timeoutSQL.
CALL interactivo conserva30s, cliente lectura40s/escritura5s, inactividadserver300s;
cada operación PostgreSQL conserva sus propios timeouts/cancelación de conexión.

Admisión captura `host_execution_seconds` en job, serie y template de cursor. Estado
scheduler11 migra1..10 con30s cuando falta campo; esquema antiguo con valor distinto
se rechaza sin escritura/adopción. Futuras ocurrencias conservan el valor admitido;
validators rechazan drift entre miembros/origen/template. Cambio de host no amplía
jobs ya admitidos. Si nuevo techo es menor que el capturado, dispatch termina con
LaunchError antes de crear sesión DB o lanzar el programa; no modifica silenciosamente
su contrato. Subsistemas/colas/autoridades/definiciones e identidades se revalidan.

El worker carga presupuesto capturado. Con *CLS explícita, plazo efectivo es mínimo
entre host y TIMEOUT existente1..30. No se altera digest/policy de clase/routing ni
se reinterpretan CPUSEC/MEMMB como parámetros IBM. Por tanto el camino >30s de este
bloque usa jobs sin JOBD/CLS explícita; colas con presupuesto lógico AS que requieren
clase siguen limitadas por el contrato de clase actual. Es un límite del alcance.

Deadline monotónico se crea en CALL nativo, después de admisión de imagen y antes
del spawn. Incluye hold, llamadas anidadas y operaciones DB dentro del CALL; nested
CALL conserva Session/job/pila y no amplía deadline padre. No incluye preparación
de Session/DB antes del CALL ni constituye presupuesto CPU acumulado del job.
Límites existentes por proceso CPU20s/AS2048MiB (o clase inferior), salida8MiB,
descriptores128, requests10000, profundidad16, identidad no-root, imagen sellada,
no_new_privs, grupo propio y reaping permanecen. Las observaciones CPU/RSS sólo miden
proceso nativo, no PostgreSQL ni árbol agregado; se rotulan como tales.

## Cancelación inmediata y recuperación

Control del worker tiene flag de cancelación propio, sumado al de parada del daemon
y al deadline padre; el flag del remitente no se hereda. ENDJOB *IMMED confirma
primero intención Ending durable, activa flag propio y señaliza el grupo bajo lock
del Child aún no reaped. Esperas runtime/SQL observan flag y cancelan la operación
real sin replay. Se clasifica Ended sólo tras resultado nativo; efectos DB previamente
confirmados no se deshacen. *CNTRLD mantiene comportamiento de señalización acotado
vigente; este bloque no implementa ni equipara DELAY de IBM.

Parada del runtime sigue clasificando activos como Interrupted para reconciliar.
Reapertura no reanuda ni reejecuta activos; conserva pendientes y presupuestos.
Terminales mantienen filas/logs y métricas no actuales. No se certifica limpieza
completa de árboles ante SIGKILL arbitrario al daemon ni recursos agregados sin
cgroups/full; siguen pendientes de su gate propio.

WRKACTJOB/WRKUSRJOB/WRKJOB añaden HOST_EXECUTION_SECONDS y
EFFECTIVE_EXECUTION_SECONDS (metadata51, protocolo1). Decoder acepta legacy sin
ambos campos, rechaza extensión parcial, cero/infinito/host>120/efectivo>host. F11
indica presupuesto Linux capturado; WRKJOB también. Control sigue número durable,
nunca interpreta PID como job. Visibilidad/autorización preceden la proyección.

## Referencia y evidencia

La evidencia remitida por el padre distingue CALL/SBMJOB de espera de recurso
DFTWAIT y gracia ENDJOB DELAY; CALL anidado conserva job/pila y tras IPL no hay replay
automático de activos. Sus páginas Docs devolvieron403 aquí, conservados sin retry.
[IBM Support nas8N1011183](https://www.ibm.com/support/pages/managing-jobs-maximum-cpu-time-and-maximumtemporary-storage)
se leyó directamente: CPUTIME mide CPU en milisegundos; MAXTMPSTG mide almacenamiento
auxiliar temporal, no RSS/RAM. El cambio de terminar a retener por exceso pertenece
a IBM i7.1/PTF SI42845/APAR SE45779; no se atribuye a todo OS/400 histórico ni se
implementa retención automática de CPU en este bloque. Fuentes/provenance en JSON.

Unit tests verifican presupuestos finitos, clase inferior, argumentos CLI/default,
migración/no smuggling, captura/propagación/anti-drift, techo menor sin spawn,
proyección typed y cancelación conjunta con restauración. Suites generales conservan
controles/cancelación/recuperación existentes. Logs iniciales Clippy con errores de
fixture (campo omitido, Response sin Clone) y formato conservados; se corrigieron
fixtures/newline, sin suppressions ni cambio de traits del producto para las pruebas.

Sonda nativa usa host45s: programa C confirma DB51, duerme33s y confirma52; tras
cerrar remitente se reconsulta Running/CURRENT después de30.5s del primer commit,
y termina Completed; esa reconsulta se hace directamente en WRKACTJOB y cada
terminal desaparece de esa vista. Otro duerme31s y espera SQL5s bajo los límites SQL intactos;
ENDJOB *IMMED durante la consulta debe interrumpir la ejecución en menos
de 2,5 s, cancelar la consulta y conservar 51 sin ejecutar 53. La falta de
entrega confirmada durante la llamada deja una interrupción pendiente de
revisión. [D05E](D05E-batch-postgresql-probe.md) distingue el caso del
proceso suspendido antes de la terminación.
La parada ordenada de otro activo debe dejar Interrupted y el
reinicio conserva presupuesto45, terminales y logs sin replay. Estos son criterios
concretos; resultados medidos finales y límites en resume/evidencia del bloque.
