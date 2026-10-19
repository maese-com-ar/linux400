# D05 — Decisiones durables del scheduler

Continuación2026-10-19: [D05AN](D05AN-runtime-priority.md) incorpora RUNPTY
optativo capturado de clase/routing y nice0..19 del hijo sin boost. No cambia
JOBPTY ni completa aging/recursos agregados; las secciones históricas siguientes
conservan su alcance anterior.

Estado: persistencia y ejecutor batch autenticado implementados parcialmente. F05 y G05 permanecen abiertos. Este documento no acepta D05/G02 ni certifica un scheduler operacional.

## Frontera y adopción

`libl400::scheduler` es el núcleo de decisiones para un único dueño de almacenamiento. El daemon abre un único store en `.scheduler` y serializa handlers y despachos con el mismo mutex. Cada envío obtiene UID/GID/perfil/grupos del peer autenticado; no se admite USER desde el protocolo. El ejecutor crea sesión/QTEMP independientes, restaura biblioteca actual y library list y revalida identidad y autoridades al despachar. La cola y el subsistema requieren *USE; su administración requiere *ALL.

La primera ruta de servicio acepta `SBMJOB CMD(CALL PGM(...)) JOB(...) JOBQ(QBATCH) JOBPTY(1..99)`. Verifica el programa durante admisión y nuevamente al ejecutarlo. QTEMP del submitter no es una referencia durable y se rechaza. Otros CMD o parámetros se rechazan explícitamente. Un programa CL nativo puede invocar los comandos que ya soporta el runtime mediante el canal privado de capacidades. La desconexión del submitter no cancela el job batch.

El runner conserva la política de CALL existente: imagen sellada, grupos OS limpiados cuando el daemon tiene privilegios, `no_new_privs`, límites y canal privado de runtime. Para el perfil lógico UID 0 el programa nativo ejecuta como nobody; el broker conserva la identidad autorizada. El deadline actual es 30 segundos, incluido tiempo retenido: este bloque no establece una política operacional de jobs largos ni cgroups/job descriptions/classes.

La ruta de directorio se proporciona explícitamente; no se toma de variables del usuario. Se exige un directorio privado del UID del servicio y un lock exclusivo durante toda la instancia. El archivo JSON versionado se reemplaza usando `persistence::atomic_write`, con sincronización de archivo y directorio. Se rechazan archivos públicos, symlinks, hardlinks, versiones desconocidas, estados incoherentes y snapshots mayores de 16 MiB. La pérdida de exclusión o una escritura de resultado incierto impide continuar; se debe cerrar, reabrir y recuperar. No se cambia el modo ni dueño de directorios existentes.

El esquema es nuevo y separado del registry PID histórico: no se lo migra ni se lo sobrescribe. En esta primera base se conserva un snapshot completo por cambio. El límite explícito impide crecimiento ilimitado; retención, migraciones futuras, escala y backup consistente se deben diseñar antes de adopción operacional.

La lectura del snapshot y del ledger de sesiones aplica el límite también al
stream después de fstat: consume como máximo límite+1 y rechaza ese byte extra
antes de parsear. Crecimiento concurrente o error de lectura no devuelve un
snapshot parcial ni lo reescribe. TZif mantiene su límite1MiB con la misma
comprobación sobre los bytes leídos; no cambia reglas de zona ni migraciones.
Esto evita que un tamaño inicialmente válido implique lectura ilimitada.

## Identidad, orden y cupos

Cada job recibe un número persistente monótono que nunca depende de su PID. Conserva nombre, cola, comando, contexto (UID/GID, grupos, perfil, biblioteca actual y library list), prioridad, estado y resultado. No hay reintentos ni resubmission implícitos. El número se asigna únicamente después de validar y persistir el cambio.

Cada cola referencia un subsistema existente, tiene hold y límite positivo; cada subsistema tiene estado de despacho y límite positivo. Las colas retenidas admiten envíos pendientes pero no despachan. Menor prioridad numérica se selecciona antes (1–99); empate por número de job. Los jobs retenidos no participan. Los cupos se comparten entre las colas del mismo subsistema. Bajar un límite no termina trabajos; bloquea nuevos despachos hasta disponer de cupo. No se puede mover una cola con jobs reclamados a otro subsistema.

`claim_next` persiste `Starting` antes de entregar el job al ejecutor; ese estado ya consume cupo de cola y subsistema. La API mutable y el lock exclusivo serializan los reclamos. Para usarla desde múltiples handlers del servicio hace falta un único mutex dueño; no se deben abrir stores por sesión.

## Transiciones y ejecución incierta

| Transición | Condición |
| --- | --- |
| Envío → Queued | Cola/contexto/prioridad válidos y escritura confirmada. |
| Queued ↔ Held | Sólo trabajos pendientes. |
| Queued/Held → Cancelled | Cancelación pendiente, sin PID. |
| Queued → Starting | Cola y subsistema habilitados; cupos reservados durables. |
| Starting → Running | El ejecutor comunica identidad completa del proceso. |
| Starting → Failed | Error de lanzamiento confirmado. |
| Running ↔ RunningHeld | Señal al grupo propiedad del ejecutor; STOP observado antes de persistir hold. |
| Running/RunningHeld → Ending | Intención durable antes de TERM/KILL. |
| Running/RunningHeld → Completed/Failed | Resultado real del ejecutor: exit o signal. |
| Ending → Ended | Resultado real observado; no basta enviar una señal. |
| Starting/Running/RunningHeld/Ending → Interrupted | Reapertura tras pérdida del dueño del scheduler. |

La identidad de proceso incluye PID, boot ID y start ticks de `/proc/PID/stat`; el nombre `comm` puede contener espacios y paréntesis. Comparar sólo PID no permite adoptar ni señalizar un proceso. El núcleo permite comprobar identidad vigente, pero no interpreta un PID ausente como éxito.

Al reabrir se persisten los intentos inciertos como `Interrupted`, conservando la identidad cuando se conoce. **Se bloquea todo nuevo despacho mientras haya intentos pendientes de reconciliación**: un proceso huérfano podría seguir consumiendo recursos, o un lanzamiento no registrado podría haber producido efectos. No se relanza, no se mata por PID ni se reconstruye una ejecución a partir de su ausencia.

`acknowledge_interrupted` se expone mediante `RCVJOB JOB(numero) CONFIRM(*YES)` y requiere *ALL sobre la cola y revisión explícita del operador. Conserva el estado interrumpido y marca sólo su reconocimiento, sin repetir el trabajo. Rechaza el reconocimiento cuando la identidad conocida continúa presente. Si `Starting` no registró proceso, el operador debe reconciliar logs/efectos y posibles procesos desconocidos antes de invocar esta API; esta responsabilidad no puede reemplazarse por una llamada automática. Error de persistencia también detiene todo uso del store: `atomic_write` puede fallar después del rename y la memoria anterior ya no sería confiable.

El servicio implementa HLDJOB/RLSJOB/ENDJOB por número durable. El dueño conserva los Child y bloquea reaping mientras controla sus grupos, verifica identidad completa y nunca señaliza un PID ya liberado. Antes de reaping elimina descendientes del grupo con el líder todavía reservado. STOP se observa en /proc; CONT confirma aceptación de la señal. Un control fallido intenta restaurar el estado previo; si no puede, marca Interrupted y bloquea despacho. Un worker panic detiene el servicio para recuperación conservadora.

HLDJOBQ/RLSJOBQ/CHGJOBQ cambian decisiones durables de cola; STRSBS/ENDSBS/CHGSBSD cambian despacho y cupos. ENDSBS impide nuevos jobs y conserva los existentes; no implementa todas las políticas IBM de fin de subsistema. QBATCH/QBATCHSBS se crean en el store si faltan, asociados a objetos reales de bootstrap. WRKACTJOB muestra intentos Starting/Running/RunningHeld/Ending autorizados. WRKUSRJOB conserva resultados y por defecto filtra el UID autenticado; USER(*ALL) amplía sólo a los jobs autorizados, sin otorgar autoridad. Otros valores USER fallan explícitamente; WRKJOB y DSPJOBLOG consultan un número, con visibilidad de propietario o *ALL en cola. Los logs privados contienen la respuesta observada del CALL y tienen límite de lectura explícito. Esto no completa el job log operacional.

El esquema v2 migra snapshots v1 validados, conserva números y pendientes y recupera estados inciertos antes de despachar. El registry PID histórico y los comandos directos sin configuración conservan su ruta separada. TUI configurada consulta WRKUSRJOB USER(*ALL), WRKJOB y DSPJOBLOG y controla HLDJOB/RLSJOB/ENDJOB mediante la sesión compartida. FFI configurada remite los wrappers de jobs al servicio; la vinculación permanece durante la vida del proceso, incluidos errores terminales. No se deben confundir sus registros/cgroups con esta ruta de servicio. La lista de grupos anidados no es durable: después de crash la reconciliación debe revisar también descendientes/efectos y procesos no registrados. Nunca se reintenta automáticamente.

## Evidencia y trabajo siguiente

Las pruebas cubren hold/release pendiente, cola retenida tras reinicio, prioridad/FIFO, cupos compartidos y reclamos concurrentes, límites reducidos, exclusión de instancia, secuencia durable, contexto, errores de escritura, datos corruptos y protección de archivos. Se usan procesos Linux reales para obtener identidad y resultado; una ejecución que escribió un efecto antes de perder su checkpoint no vuelve a seleccionarse. Estas sondas invocan el executor explícitamente desde el test; no prueban un daemon de producción ni identidad multiusuario.

Siguiente implementación: ampliar admisión y comandos de colas/subsistemas/job descriptions/classes; políticas de recursos y ejecución larga; completar rutas CL/FFI y vistas restantes; journal/logs/spool por número de job; reconciliación operacional. Permanecen pendientes scheduling periódico, zonas horarias, omisiones, mensajes inquiry y respuesta, data areas, spool autenticado, writers y los recorridos A05–A07. No se certifican PostgreSQL, corte de energía, kernel/ZFS, perfil full ni distribución instalada desde estas pruebas dev.

Las pruebas nuevas del ejecutor usan procesos reales para resultados, hold/release/end, QTEMP, logs, permisos y recuperación. La integración descartable de identidad verifica UID 1001/0, límite de privilegios, desconexión del submitter y reinicio con cola retenida antes de ejecución. Los resultados exactos y la revisión validada se registran en `docs/plan/resume.md`; no se acepta ningún gate operacional.

## Contrato de vistas autenticadas

La tabla conserva las primeras ocho columnas y añade SUBSYSTEM, COMMAND y STATE (enum durable). STATUS es presentación: Held y RunningHeld muestran HELD pero requieren controles diferentes. JobView valida esquema, números únicos positivos, UID, estado/PID y coherencia antes de exponer filas. Un CPF, tabla incompleta o identidad incorrecta falla explícitamente, sin convertirlo en lista vacía exitosa. El número siempre se conserva como u64 y nunca se interpreta como PID.

La consola revalida identidad antes de controles y confirma ENDJOB; el acuse es intención aceptada, no prueba de salida del proceso. WRKJOB consulta log por servicio y borra metadata/log previos ante error. Rendering usa la respuesta ya obtenida, sin RPC por frame. La pestaña spool autenticada indica que falta implementación y no recorre rutas locales.

## Correlación durable con sesión ejecutora (WIP)

Antes del CALL, el worker persiste una asociación inmutable número de job → SessionId, cola y contexto íntegro autenticado. SessionId tipa el token aleatorio existente de 128 bits, representado por 32 dígitos hexadecimales minúsculos; no cambia el protocolo ni lo denomina UUID RFC. `.scheduler/sessions.json` tiene esquema propio v1, ownership del servicio, modo 0600 y binding dev/inode del directorio privado. Se comparte la lease del scheduler; no se modifica el esquema v2 de state.json. Ausencia de registro permanece desconocida y no reconstruye vínculos históricos. Parser rechaza duplicados de números/sesiones, contexto/cola inconsistente, versiones/campos desconocidos, aliases, permisos inseguros y traslado a otro catálogo.

El vínculo se confirma sólo sobre un claim Starting durable, bajo read lock de catálogo y revalidación NSS/peer, contexto, *USE de biblioteca, JOBQ y subsistema, guard kernel y ausencia de journal/cancelación. Un retry idéntico no escribe; cambiar sesión o reutilizarla para otro job falla. Escritura incierta bloquea consultas, controles y despacho del store completo hasta cerrar/reabrir; la reapertura valida vínculos antes de clasificar intentos como Interrupted. Una caída entre claim y asociación deja un intento desconocido/interrumpido; entre asociación y CALL conserva el vínculo pero no prueba ejecución. Ninguna ventana provoca retry/adopción de proceso o respuesta. El test de fallo después de reemplazo durable no acredita power-loss.

Las tablas WRKJOB/WRKUSRJOB/WRKACTJOB añaden SESSION_ID opcional conservando las columnas existentes. Para exponerla deben cumplirse visibilidad original del job, identidad NSS aún igual y *USE actual de biblioteca/JOBQ/subsistema; una revocación devuelve NULL, sin borrar/revocar retroactivamente el vínculo almacenado. NULL significa ausente o no visible; no prueba que nunca se ejecutó. El token histórico no es credencial ni canal para actuar como ese job, consultar su espera privada o leer/responder MSGQ. El servicio de mensajes conserva sus propios derechos. Jobs completados/interrumpidos conservan historia, sin relanzamiento.

Ocho unit tests nuevos prueban persistencia/recovery, aislamiento de contextos/sesiones, corrupción, bindings de catálogo, permisos/aliases, fallo incierto, worker real y rechazo de contexto/catálogo ocupado; assertions existentes de revocación y aislamiento se amplían. La sonda `--job-sessions` ejecuta batch CL real con UID 1001: FROM_JOB del mensaje coincide con SESSION_ID, otro UID con permiso MSGQ no obtiene job ajeno, revocación válida de JOBQ oculta correlación sin rebinding, reply completa el batch y un daemon nuevo conserva su asociación. Sondas repetidas no se cuentan como checks adicionales. La correlación por sí sola no demuestra espera actual ni concede autoridad de mensajes. El registro de espera efectiva y la consulta/pestaña Wait de WRKJOB se documentan en [D05B](D05B-inquiries.md); conservan recuperación conservadora y permisos separados. Evidencia exacta en [resume](../plan/resume.md).

## JOBD y clases acotadas Linux/400 (WIP)

`L400CRTCLS CLS(LIB/OBJ) CPUSEC(1..20) MEMMB(64..2048) TIMEOUT(1..30)` publica
un *CLS privado e inmutable mediante staging/fsync/journal, owner del peer y public
*EXCLUDE. Los defaults 20 CPU-segundos, 2048 MiB de espacio virtual y 30 segundos
elapsed conservan la política máxima del runner; sólo se admiten límites menores.
`L400DSPCLS` exige *USE actual de biblioteca/objeto y valida payload v1, identidad,
archivo regular privado service-owned sin symlink/hardlink y hasta 32 KiB.
No USER/owner, rutas, bibliotecas implícitas, reemplazo ni editor de payload.

`L400CRTJOBD JOBD(LIB/OBJ) CLS(LIB/CLS) JOBQ(QBATCH) JOBPTY(1..99)
CURLIB(LIB) INLLIBL(LIB1 LIB2)` publica *JOBD con la misma disciplina. Conserva
referencia de clase por nombre/ID/SHA, cola por contrato QSYS existente, prioridad
y bibliotecas persistentes accesibles únicas; rechaza QTEMP. `L400DSPJOBD` valida
sus referencias vigentes. Creación exige *CHANGE de biblioteca destino y *USE de
cada dependencia. No copia/adopta UID/GID/grupos/perfil de ninguna definición.

SBMJOB JOBD(LIB/OBJ) captura defaults y política en la misma decisión durable del
job; JOBQ/JOBPTY explícitos prevalecen. El submitter siempre es el peer autenticado;
la resolución/admisión de PGM usa las bibliotecas efectivas. QTEMP inicial se
recrea para el worker, sin capturar el directorio del submitter. Esquema scheduler
v3 añade policy opcional; v1/v2 válidos sin policy se conservan y convierten a v3.
Policy en schema legado, valores fuera de rango, referencias/versión desconocidas
se rechazan. Migración sólo verificada en fixtures; ningún catálogo real operado.
Registry PID histórico y esquema separado sessions.json no se migran.

Tras claim Starting y antes de binding/CALL se revalidan NSS, autoridad, IDs y SHA
de JOBD/CLS y el contexto inicial; cada CALL posterior vuelve a validar política.
Revocación/sustitución/corrupción antes de lanzar produce LaunchError/Failed, sin
adopción/retry; recuperación de intentos iniciados sigue Interrupted y bloqueo de
nuevo despacho. Defaults históricos siguen capturados, no se refrescan de un objeto
recreado. Cambiar sólo descripción textual no cambia el payload/política.

El hijo recibe RLIMIT_CPU y RLIMIT_AS antes de ejecutar; el deadline de CALL incluye
sus llamadas anidadas y tiempo retenido. Son límites por proceso nativo y deadline
de CALL, no contabilidad CPU agregada del árbol ni memoria residente/temporal de
job. CPU excedida termina según Linux; no implementa IBM hold de clase. La
biblioteca/contexto del job sigue mutable mediante comandos autorizados después
de inicializarse. No eleva límites del daemon ni modifica permisos del host.

Los parámetros son extensiones explícitas L400: IBM define CPUTIME en milisegundos
con semántica distinta y configura clases mediante entradas de subsistema;
[CRTCLS IBM](https://www.ibm.com/docs/en/i/7.4.0?topic=c-create-class),
[CRTJOBD IBM](https://www.ibm.com/docs/en/i/7.4.0?topic=c-create-job-description).
Routing entries, RUNPTY/timeslice, límites agregados/cgroups, TMPSTG, clases por
subsistema, jobs largos, edición/deletion coordinada y reconciliación operacional
siguen pendientes del alcance maestro. El allowlist compartido añade *JOBD/*CLS al
final, conservando índices existentes; no califica LSM/full desde tests dev.


## Asociaciones JOBQ/SBSD por identidad, esquema v4 (2026-10-09)

El registry conserva IDs persistentes del catálogo separados de held/max_active y
active/max_active. La cola vincula su ID, nombre de subsistema y su ID; el job
captura ese vínculo en la misma decisión durable que asigna número, contexto y
política. Una referencia registrada no se reemplaza ni se mueve por nombre,
aunque no haya procesos activos o el historial sea terminal. Defaults bootstrap
se registran una vez cuando los objetos reales existen; un catálogo incompleto
puede abrir el servicio, pero no admitir batch sin una asociación comprobable.
Reapertura no refresca IDs registrados desde el namespace vigente.

SBMJOB, controles de cola/subsistema, binding del worker y cada CALL requieren ID,
tipo, objeto regular sin hardlink/symlink, biblioteca sin alias, xattr de ID
persistente, NSS y autoridades actuales. No se adopta fallback de inode. Mantienen
read lock de catálogo y orden catálogo → mutex scheduler. La sustitución de JOBQ
o SBSD después de admisión produce LaunchError/Failed antes del proceso/binding.
Revocación impide acciones; no confiere derechos por un objeto recreado. No
termina inmediatamente un CALL ya iniciado: vuelve a comprobar antes del siguiente
CALL. Owner conserva consulta histórica; correlation/wait se ocultan cuando falla
el vínculo, y *ALL de un objeto sustituto no concede administración del job viejo.

v1/v2 válidos sin policy y v3 válidos con policy opcional se convierten a v4 sin
perder números/contexto/estados ni inventar IDs para jobs históricos. Bindings en
schema legado se rechazan. Los jobs viejos sin binding nunca se relanzan usando
objetos actuales: pendientes fallan antes de ejecutar; intentos inciertos conservan
Interrupted y bloqueo de despacho. No existe aún procedimiento operacional para
reconciliar una referencia histórica cuya identidad no fue capturada. RCVJOB no
elude esa ausencia ni acepta autoridad de un objeto nuevo. Es límite explícito,
no migración operacional aceptada; sólo fixtures fueron migrados.

Seis unit tests adicionales cubren persistencia/recovery incierta, registro atómico
sin overwrite, migración sin adopción, sustitución antes de proceso tras restart,
autoridad de reemplazo y CALL denegados, revocación/NSS/alias/ID ausente y legado
retenido. La sonda `--batch-identities` usa peers reales y objetos sintéticos;
release-batch-offline sólo modifica held de su fixture con daemon detenido para
observar el rechazo de dispatch. No cambia decisiones ni IDs de un catálogo real.

Falta el lifecycle coordinado de namespace/registro (crear, asociar y borrar con
refs activas e históricas, journal y recovery entre stores), bibliotecas distintas
de QSYS, historial/retención y reconciliación operacional. DLTOBJ/RNMOBJ genéricos
siguen rechazando JOBQ/SBSD. Configuración por nombre heredada del núcleo trusted
sin bindings no constituye autorización del servicio. Recursos agregados/routing,
cgroups, planificación periódica y todo F05–F13 siguen pendientes. Policy kernel
continúa v2.4: este bloque no cambia allowlist ni califica attachment/full/gates.


## Lifecycle explícito de catálogo y registro, 2026-10-09

Extensiones L400, limitadas actualmente a QSYS y objetos regulares privados:

| Fase | Comandos | Efecto confirmado |
| --- | --- | --- |
| Crear catálogo | L400CRTSBSD SBS(QSYS/OBJ), L400CRTJOBQ JOBQ(QSYS/OBJ) | Staging/fsync/journal, owner del peer, public *EXCLUDE, ID nuevo; sin registro ni despacho. |
| Registrar | L400ADDSBSD SBS(...) OBJID(...) MAXACT(1..64), L400ADDJOBQE JOBQ(...) OBJID(...) SBS(...) SBSID(...) MAXACT(1..64) | Una decisión durable configura subsistema detenido o cola retenida con IDs revisados. |
| Retirar registro | L400RMVJOBQE JOBQ(...) OBJID(...), L400RMVSBSD SBS(...) OBJID(...) | Cola retenida sin jobs/historial/JOBD dependientes; subsistema detenido sin colas o referencias. Namespace e ID permanecen. |
| Borrar catálogo | L400DLTJOBQ JOBQ(...) OBJID(...) CONFIRM(*YES), L400DLTSBSD SBS(...) OBJID(...) CONFIRM(*YES) | Sólo objetos ya desprendidos, sin refs de registro/jobs/JOBD; borrado journaled. |

Crear y registrar son operaciones distintas, al igual que retirar y borrar. No se
promete una transacción conjunta entre archivos de catálogo y snapshot scheduler.
Una caída entre fases conserva el objeto sin registro; reabrir no importa objetos
nuevos ni registra colas desprendidas. La continuación requiere repetir la fase
explícita con ID revisado, autoridades actuales y estado consultado. Una respuesta
incierta no autoriza retry ciego. Las respuestas identifican OBJECT_ID y PHASE;
no implican ejecución. Los objetos bootstrap QBATCH/QBATCHSBS no se retiran ni
recrean por estas extensiones.

Todas las fases usan write lock de catálogo → mutex scheduler, NSS completo,
guard y ausencia de journal/cancelación. Requieren *USE/*CHANGE de biblioteca;
registro/retiro/borrado, *ALL de objeto y de subsistema asociado cuando corresponde.
No USER/owner/path override, overwrite, purga o adopción de PID. IDs duplicados en
registry se rechazan sin cambio parcial. Límites positivos y holds/start se
conservan al reabrir y reservan cupos durables antes de ejecutar.

Cualquier job referenciado, incluso Completed/Failed/Cancelled/Interrupted,
impide retirar la cola. El scan de JOBD considera sus nombres legacy de cola
conservadoramente en todas las bibliotecas del catálogo, aun sin job admitido:
retiene la referencia y nunca revela payload privado. Archivo/schema inseguro,
alias, hardlink o payload inválido impide demostrar ausencia de dependencias;
la operación falla sin mutar. No implementa retención/borrado de JOBD ni libera
referencias históricas mediante un parámetro oculto.

F4 metadata v21 describe IDs/confirmación/fases. CRTJOBQ/DLTJOBQ de la ABI C local
siguen siendo rutas históricas trusted cuando no hay runtime; con transporte
configurado se remiten a éste, incluidos errores, y nunca hacen fallback local.
Los nombres estándar antiguos no se reinterpretan como las extensiones L400 de
fases explícitas: si el servicio no los implementa, devuelve error. La sonda C
comprueba CPF9898 con socket ausente y que el namespace local permanezca intacto.

Ocho unit tests nuevos cubren fases, autoridad/revisión/exclusión de catálogo,
JOBD/historial, límites efectivos de despacho, IDs duplicados, recovery de journal
y errores sin payload. Sondas sintéticas con peers reales comprueban un job nativo
por cola/subsistema nuevos sólo tras release/start, restart antes/después de cada
fase y rechazo de deletion tras historial. No catálogos reales operados, no perfil
full/gates/ISO final aceptados. Continúan bibliotecas distintas de QSYS, edición y
retención de definiciones, identidad de dependencia JOBD por ID en vez de nombre,
reconciliación operacional de legacy, routing, recursos agregados/cgroups,
periodicidad y resto F05–F13.

## Registro autenticado de consulta — metadata v22, 2026-10-09

L400WRKSBS lista sólo subsistemas registrados por ID cuya biblioteca, objeto,
tipo/alias/hardlink/ID y *USE actuales verifican. L400DSPSBS SBS(QSYS/OBJ)
[OBJID(id-revisado)] devuelve ese subsistema y las colas registradas cuya pareja
JOBQ/SBSD y derechos vigentes verifican; OBJID captura la selección para rechazar
sustitución antes de consultar. NAME/ID/STATE/MAXACT y VISIBLE_JOBQ describen
settings durables y colas visibles al actor, no procesos/cupos ocupados ni una
certificación operacional. No expone cuerpos/contextos/historial de jobs.

Listados omiten objetos no autorizados, ausentes, inseguros o sustituidos sin
revelar sus nombres/IDs; detalle explícito falla sin tablas si SBS no verifica.
Una cola excluida no se cuenta. Configuración legacy sin pin no se importa ni se
repara. Todas las consultas bajo catálogo read → scheduler mutex/NSS actual,
snapshot validado; no writes de catálogo/store ni permisos ni recuperación.

TUI L400WRKSBS/L400DSPSBS usa sólo la conexión autenticada compartida. Enter consulta
el ID capturado; F5 conserva destino por nombre+ID o elimina selección/datos
cacheados ante cambio/denegación/schema inválido; detalle valida relación de tablas.
F12 vuelve a lista o sale, F3 sale, F1 explica consulta y límites. Sin acciones
mutantes ni fallback local. MAXACT/estado son configuración, no uso efectivo.
Ocho unit tests nuevos y sondas con peers reales/capturas de ambas anchuras comprueban
contrato, filtros, IDs, persistencia/restart, no import legacy y bytes sin mutación.
La reconciliación operacional legacy y lifecycle JOBD/CLS siguen pendientes.

## Reconciliación legacy explícita — metadata v23, 2026-10-09

RCVJOB conserva su contrato de *ALL JOBQ y binding histórico verificable. No se
reinterpreta ni permite recuperar autoridad desde objetos sustitutos. Para jobs
sin binding histórico, L400DSPLEG JOB(n) y L400RCVLEG constituyen una extensión
separada: **UID/perfil del propietario original + *ALL actual de QSYS**. La
biblioteca debe ser regular *LIB, sin alias y con ID persistente; NSS/guard,
recovery y cancelación se comprueban bajo catálogo read → scheduler mutex.
Ni root de otro propietario ni *ALL de una cola/subsistema/QSYS permiten actuar
sobre un legacy ajeno. Jobs que sí tienen binding deben usar la ruta existente.

La consulta privada devuelve LIBID y REVIEW (SHA-256 con dominio específico sobre
el registro completo y el ID actual de QSYS), estado, si hay proceso registrado
actual/ya no actual/no registrado y si queda incertidumbre. No modifica ni adopta
identidades. **NOT_CURRENT/UNRECORDED no prueban ausencia de descendientes,
lanzamientos desconocidos o efectos**; REVIEW_SCOPE exige su revisión manual.
No firma una garantía de recuperación automática ni sustituye calificación instalada.

L400RCVLEG JOB(n) LIBID(id) REVIEW(hash) CONFIRM(*YES) exige revisión exacta, rol y
propietario actuales, Interrupted/Interrupted pendientes y ausencia del proceso
registrado conocido. Reutiliza la decisión durable de acknowledge_interrupted:
sólo cambia resultado a InterruptedAcknowledged; conserva estado, contexto,
comando, policy, cola, proceso e identidad ausente. No señaliza, mata, reencola,
repite trabajo, borra historia o inventa IDs. Lib/registro cambiados, rol revocado,
confirmación ausente, proceso vigente o replay del token fallan sin efectos.
Si la respuesta es incierta, revisar el store recuperado; no repetir por suposición.
El reconocimiento permite evaluar **nuevos jobs válidos**; no vuelve ejecutables los
legacy que quedaron sin identidad. Hay cinco unit tests y prueba nativa con stores
v3 sintéticos bajo lease exclusiva, peers reales, denegaciones, cambio único,
restart sin replay y nuevo job con binding efectivo. No migración de catálogo real.

### Reviewed JOBD/CLS removal (cloud, 2026-10-09)

`L400DSPDEF OBJ(LIB/OBJECT) OBJTYPE(*JOBD|*CLS)` returns the authorized current
persistent OBJID and SHA256 payload DIGEST. Definition reads require their
persistent catalog ID; an inode is never substituted for a missing identity.
`L400DLTJOBD JOBD(...)` and `L400DLTCLS CLS(...)` require exact OBJID/DIGEST,
CONFIRM(*YES), current object *ALL and library *CHANGE, authenticated NSS identity,
healthy service guard and available scheduler history. Definitions remain immutable.

Under catalog write lock then scheduler mutex, any matching name or ID in **all**
durable execution policies blocks deletion, including terminal and acknowledged
legacy jobs. CLS removal additionally scans every catalog JOBD, without exposing
private payloads. Malformed/unsafe dependencies prevent proving absence. Removal
uses the existing catalog Move/Remove journal and recovery; scheduler bytes remain
unchanged. Recreated definitions receive fresh IDs and cannot accept old reviews.
No force override, retention purge, replacement adoption or joint catalog/scheduler
transaction is introduced. Current unused JOBD/CLS deletion supersedes the earlier
statement that all definition retention operations are pending. JOBD v1 queue
references remain conservative by name; typed queue dependencies, versioned edits,
routing, aggregated resources/cgroups and periodic scheduling remain pending.

### JOBD default queue identity, payload v2 (cloud, 2026-10-09)

New `L400CRTJOBD` payloads are v2 with a required `queue_id` captured from the
regular QSYS *JOBQ persistent ID after current *USE authorization. Missing,
malformed, aliased or substituted queue identities fail closed. Inspecting or
admitting v2 revalidates that default dependency even when SBMJOB supplies a
JOBQ override; the effective queue/subsystem still requires its own current
registered QueueBinding and authorities. No queue payload digest is pinned:
held/released state and authorized settings can change independently of identity.

V1 has no queue_id and is preserved byte-for-byte, without automatic migration.
Read-only inspection and reviewed unused deletion remain available. **New
submissions using v1 are rejected**, including submissions made inside a batch
session; create a distinct reviewed v2 definition instead of overwriting history.
Existing admitted v1 jobs can execute only if their immutable policy/digest and
original durable QueueBinding prove the default queue name and exact current
queue/subsystem identities. A legacy override pointing to another queue does
not prove the default dependency and fails before CALL; absent/substituted
bindings also fail. No identity is synthesized from current names or PIDs.

Dependency removal scans retain a JOBQ if any v2 JOBD matches its name **or** ID;
v1 names remain conservative references. Full history retention is unchanged.
Scheduler schema stays v4 and command metadata v24; no real stores are migrated.
This supersedes the earlier pending JOBD→JOBQ identity statement for new v2
payloads. Versioned edits, other-library queue routing, cgroups/aggregate resources,
periodic scheduling and the remaining F05–F13 scope remain pending.

### Immutable definition revisions (cloud, 2026-10-09)

L400REVCLS FROMCLS(source) CLS(new) OBJID(source-id) DIGEST(source-hash)
CONFIRM(*YES) creates a distinct *CLS payload v2, with optional CPUSEC/MEMMB/
TIMEOUT changes within the existing bounds. L400REVJOBD FROMJOBD(source) JOBD(new)
uses the same review and creates *JOBD v3; optional JOBPTY/CURLIB/INLLIBL edits
preserve omitted defaults. Source must be readable with current *USE; destination
requires library *CHANGE. New objects get fresh IDs, current creator ownership
and private default grants through the catalog journal. Existing targets and
same-name edits are rejected, including aliases; no source ACL or owner is copied.
Source payload, all admitted execution policies and scheduler bytes are unchanged.

Payload `previous` holds the reviewed same-kind source DefinitionRef (qualified
name, persistent ID and exact payload digest). Repeated revisions point to the
immediate ancestor. The link is **provenance, not an executable dependency**:
new object authorization and active class/queue/library dependencies are checked
independently; access to an ancestor is not inherited or required for executing
an already valid child. Namespace deletion still retains every ancestor while a
same-kind descendant exists, by name or ID. Complete private payload scans reject
malformed/unsafe revisions without leaking data. Remove unused descendants first;
job history and cross-kind dependencies continue to prevent deletion/purge.

Inherited queue IDs and class ID/hash are never refreshed implicitly. Changing
JOBQ requires explicit JOBQ/QUEUEID matching the currently authorized persistent
QSYS queue. Replacing CLS requires CLS/CLSID/CLSDIGEST reviewed exactly. A v1
JOBD revision requires explicit JOBQ/QUEUEID; source v1 stays unchanged and remains
inadmissible for new jobs. A new revision does not register/adopt a substituted
queue or subsystem: its independent scheduler QueueBinding must still validate.
Unknown/stray review fields fail closed. *CLS v1 and *JOBD v1/v2 bytes remain
compatible; the new versions require valid lineage. Command metadata v25, scheduler
v4 unchanged; no real migration. No changes to class bounds or aggregate resource
semantics; routing, resources/cgroups and calendar/missed-occurrence scheduling
remain pending together with the master F05–F13 requirements.

## Contrato de admisión de routing, esquema v5 (2026-10-09)

El scheduler incorpora primitivas de selección y captura, todavía **sin comandos
ni selección efectiva en SBMJOB**. Son API para el servicio confiable; no autentican
por sí mismas. El servicio actual rechaza cualquier policy con routing, antes de
CALL, hasta completar lectura segura del catálogo y revalidación autenticada.
No se añade tipo de objeto ni cambia el contrato kernel en este bloque.

`select_authorized` recibe el catálogo completo, incluidas reglas privadas, y
elige la secuencia mínima cuyo subsistema **nombre e ID** coincida con la cola
admitida y cuyo comparison sea exacto o `*ANY`. Secuencias duplicadas por nombre
o ID de subsistema, referencias duplicadas y reglas malformadas rechazan todo
el catálogo. Sólo se autoriza la ganadora; una denegación nunca busca otra regla
ni revela su payload. Datos imprimibles ASCII de 1..80 bytes, comparación sensible
a mayúsculas y secuencias 1..9999 son decisiones explícitas de Linux/400. IBM devolvió
403 durante la investigación previa: no se declara equivalencia IBM ni se elude
esa restricción; comparación por posición/routing steps/pools/QCMD siguen pendientes.

La captura conserva JOBD, fija DefinitionRef de regla y clase, datos, subsistema
nombre/ID y límites acotados; no recibe UID, grants ni contexto para modificarlos.
Una policy ya capturada no puede refrescarse. `verify_admission` compara sólo la
regla capturada y su clase/límites exactos, exige autoridad actual mediante callback
y jamás reselecciona el catálogo. El servicio futuro debe leer esos IDs/hashes del
catálogo bajo lock y verificar por separado JOBD, clase, cola, subsistema y NSS.
Estos helpers no sustituyen esas comprobaciones ni habilitan ejecución.

Esquema v5 admite routing opcional, omitido al serializar policies previas. La
conversión v4 conserva jobs, contexto, referencias e historial: sólo cambia la
versión, más la recuperación conservadora de intentos activos ya existente.
Versiones 1..4 con routing se rechazan sin escribir. Routing requiere QueueBinding
durable coherente con el subsistema capturado; una admisión inválida no consume
número ni modifica el snapshot. No se han migrado stores reales.

Próximo bloque: objetos y lifecycle de reglas inmutables, retención por todo
historial/dependencias, comandos revisados y opt-in RTGDTA en SBMJOB, con pruebas
nativas de selección/denegación/reinicio y límites reales. F05–F13 y recursos
agregados/cgroups/periodicidad siguen completos y pendientes; ningún gate aceptado.


## Routing efectivo autenticado, contrato L400 optativo (2026-10-09)

El bloque posterior al contrato v5 conecta catálogo y scheduler sin habilitar
routing implícito. `L400CRTRTG RTG(LIB/name) SBS(QSYS/name) SBSID(id) SEQ(1..9999)
CMPVAL(exact|*ANY) CLS(LIB/class) CLSID(id) CLSDIGEST(hash) CONFIRM(*YES)` crea
`*RTGE` inmutable mediante journal. Exige NSS actual, *ALL de SBS registrado por
ID, *USE de clase y bibliotecas y *CHANGE destino. El payload v1 fija SBS nombre/ID,
secuencia, comparación y clase ID/hash/límites revisados; ID propio lo genera el
journal y no lo suministra el caller. No overwrite, grants/owner heredados ni
cambios a definiciones fuente; objeto nuevo privado del creador autenticado.

`L400DSPRTG RTG(...)` revisa ID/hash y dependencias con autoridades actuales.
`L400DLTRTG RTG(...) OBJID(id) DIGEST(hash) CONFIRM(*YES)` requiere *ALL de regla
y SBS, *CHANGE de biblioteca y ausencia de referencias por nombre o ID de **todo**
el historial durable, incluidos terminales/fallidos/ack. Catálogo write -> mutex
scheduler; ni purge ni fuerza. Las reglas retienen sus clases y SBS aun sin jobs;
se elimina primero la regla unused. Operaciones genéricas no mutan RTGE. El tipo
se añade al allowlist compartido como índice17, contrato v2.5; status v2.4 no puede
certificarlo y no se adjunta kernel/loader real ni se acepta perfil full aquí.

`SBMJOB ... JOBD(...) RTGDTA(data)` solicita routing explícito; sin RTGDTA sigue
la admisión previa. Requiere JOBD y QueueBinding durable de la cola real, incluidas
colas override. Bajo catalog read -> mutex scheduler se escanea el catálogo
completo, sin saltar reglas privadas, y se elige secuencia mínima exact/ANY para
SBS nombre/ID exactos. Toda forma/duplicado inválido falla cerrada; *USE actual de
la ganadora/clase/SBS/bibliotecas y referencias exactas obligatorios. No match y
ganadora no autorizada devuelven admisión unavailable, sin fallback ni payload.
Una sustitución de ruta retenida por historial no se adopta en nuevos envíos.

La policy conserva JOBD original y captura regla/data/SBS/clase/límites; no cambia
UID, permisos, ambiente ni grants. Bind worker/CALL revalidan NSS, binding real,
JOBD/defaults originales, regla exacta capturada y su clase/autorización actuales.
No reseleccionan: una nueva regla prioritaria sólo afecta futuros envíos. Cambio
de ID/hash, namespace o autoridad falla antes de CALL, sin correlación/proceso.
Reopen preserva admisiones y no adopta/reenvía jobs. El scheduler sigue v5; metadata
v26 describe comandos L2 parciales y F4 con CONFIRM(*NO), ambas anchuras/cancelación.

Sigue siendo el subset Linux/400 documentado (ASCII imprimible1..80, exact sensible
a mayúsculas, ANY, secuencia1..9999, executor CALL PGM acotado). IBM403 respetado,
sin certificación IBM. No pools, routing steps/QCMD/CMPPOS/*JOBD RTGDTA, transferencia,
control activo de reglas, recursos agregados/cgroups ni políticas calendar/missed
certificados. Estas funcionalidades y F05–F13 continúan en el alcance maestro.


### Presupuestos agregados revisados (scheduler v6, metadata v27)

`L400DSPBUD SCOPE(*JOBQ|*SBS) OBJ(QSYS/nombre) OBJID(id)` muestra límite y
reservas nominales. `L400CHGBUD` añade `ASMB(64..1048576|*NONE) CONFIRM(*YES)`.
Ambas operaciones requieren *ALL actual y la identidad registrada revisada; cola
revalida también su binding SBS. F4 comienza sin presupuesto implícito y con
confirmación *NO. Sin presupuesto se conserva la admisión original.

La reserva suma los MEMMB capturados de clase; no es RSS, cuota CPU ni aislamiento
kernel. Starting, Running, RunningHeld y Ending reservan; Interrupted reserva hasta
ACK explícito. Nuevas admisiones sin clase o mayores que un techo se rechazan sin
número; pendientes anteriores permanecen intactos y esperan si no caben. Ambos
ámbitos se comprueban en el claim persistente antes del lanzamiento, además de los
cupos existentes. Un presupuesto menor que reservas activas/inciertas se rechaza.
Historial, UID, permisos y routing originales no se refrescan.

La inspección cgroup2 es de sólo lectura y rechaza filesystem ordinario. El fixture
Docker separado verifica CPU, memoria y pids efectivos con descendientes sintéticos,
sin capacidades añadidas. No integra todavía el escritor cgroup de Linux/400. El
mount cloud readonly impide validar attach/escritura; requiere un subárbol privado
ya delegado, sin modificar seguridad/privilegios del host. La [documentación oficial
cgroup v2](https://www.kernel.org/doc/html/latest/admin-guide/cgroup-v2.html) define
la jerarquía/controladores; estos presupuestos y rangos son elecciones L400.


### Ocurrencia única de calendario (scheduler v7, metadata v28)

SBMJOB mantiene el envío inmediato si no hay parámetros temporales. Para admitir
una ocurrencia única se requiere `AT(YYYY-MM-DDTHH:MM:SS) TIMEZONE(zona/IANA)
MISSED(*RUNONCE|*SKIP) GRACE(0..86400)`. FOLD optativo *REJECT (omisión), *FIRST
(o primera UTC de hora repetida) o *LAST; las horas inexistentes se rechazan.
No se deduce zona del cliente, no USER/NOW/reloj remoto, ni modificación global TZ.
F4 deja campos temporales vacíos, para preservar el envío inmediato habitual.

El lector TZif acotado consulta sólo /usr/share/zoneinfo, acepta aliases canónicos
internos y exige archivo regular no escribible por grupo/otros, propietario de la
imagen raíz real (incluido UID remapeado en cloud), sin traversal ni escape. Captura
zona, SHA256, hora local, offset, instante UTC, margen y política junto con contexto,
definiciones, binding y routing originales en la misma transacción de admisión.
Reapertura/actualización de tzdata no reinterpretan lo ya admitido. Formato basado en
[RFC9636](https://www.rfc-editor.org/rfc/rfc9636.html); implementación parcial L400:
años1970..2099, sin segundos intercalares, antes del primer transition rechazado,
zonas dinámicas sólo dentro de transiciones explícitas. Footer POSIX fijo completo
permite futuro constante; reglas DST de footer no se extrapolan. Más cobertura y
recurrencia/calendarios de exclusión/cancelación de series siguen pendientes.

`claim_next_at(utc)` permite reloj controlado en núcleo trusted; el servicio utiliza
SystemTime y no expone el reloj inyectado al cliente. Antes de due no hay claim;
en due/tras atraso RUNONCE entra una sola vez en el lifecycle original. SKIP expira
Queued/Held al superar estrictamente due+GRACE: persiste Cancelled/result Missed,
sin PID/SessionId ni efecto. Retención de cola/job/SBS o recursos puede ocasionar
atraso: nunca se cambia la política al liberar. Starting y estados posteriores no
se saltan ni reenvían por cambios de reloj. Salto atrás no duplica jobs ya claimed,
y recuperación Interrupted conserva ACK explícito sin retry. No hay promesa de
precisión de reloj ni puntualidad durante bloqueo/carga; se mantiene reconciliación
conservadora de intentos inciertos.

Vistas autorizadas añaden DUE_UTC, LOCAL_AT, TIMEZONE, TZ_DIGEST, OFFSET_SECONDS,
MISSED y GRACE después de los índices existentes; SESSION_ID continúa en índice11.
Dispatch conserva prioridades/cupos y ambos presupuestos, revalida NSS/objetos/
permisos/routing antes de CALL. No certifica transacción entre catálogo y snapshot,
recurrencia, IBM ni perfil full. Cgroup delegado continúa pendiente: mount cloud
readonly; no se intentan remounts, privilegios o habilitación de controladores.


Los unit tests DST usan fixtures TZif2026b capturadas con SHA/provenance, independientes
de la seguridad de los archivos del runner. El lector de runtime conserva rechazo
de modo0777/root-owned observado en CI, además de owner/alias/tamaño. Tests de
seguridad usan exclusivamente archivos temporales; prueba nativa cubre consulta
real protegida. Anotaciones CI acotadas conservan fallos/código original, sin
consultar el endpoint de logs que devolvió403 ni cambiar permisos del runner.


### Recurrencia civil diaria finita (scheduler v8, metadata v29)

SBMJOB añade `REPEAT(*DAILY) COUNT(2..32)` junto con AT, TIMEZONE, MISSED y GRACE.
El rango es un límite de implementación L400, sin cron/RRULE IBM certificado. La
zona protegida se lee una sola vez para toda la expansión: fechas locales diarias,
hora de pared constante, UTC/offset por fecha y mismo digest original. DST puede
producir intervalos23/25h. FOLD explícito resuelve una hora repetida una vez por día;
un gap o ambigüedad no revisada en cualquier fecha rechaza la serie completa. No
se desplaza una hora inexistente ni se saltea silenciosamente una fecha.

La admisión reserva números contiguos para todos los miembros en un único cambio
atómico del snapshot; no lanza procesos. SERIES_ID es el primer número, ORDINAL
1..COUNT identifica el miembro, COUNT incluye todas las fechas. Validación exige
ledger completo sin números/ordinales duplicados, fechas civiles consecutivas y
UTC estrictamente creciente; contexto/UID, nombre/comando/prioridad, binding y
política de definición/routing coinciden con la admisión original. Miembros y
historial no se refrescan ni se generan otra vez al hacer tick/reabrir. Una nueva
petición SBMJOB explícita crea una serie distinta: no es deduplicación de reintentos
de transporte ni idempotencia de efectos externos.

Cada miembro usa lifecycle/hold/end/ACK originales y sus propios PID/session/log.
Antes de su CALL se revalida NSS y autoridad de todos los objetos/routing; revocar
permiso puede impedir cada miembro pendiente, nunca refresca el snapshot. Claim
respeta ambos presupuestos además de prioridad/cupos. RUNONCE ejecuta cada miembro
pendiente una vez al poder despacharlo; no coalescea fechas. SKIP conserva Missed
por cada fecha pendiente al superar due+GRACE, incluso Held; las futuras esperan.
Starting/Interrupted jamás se reintentan por reloj atrás/reinicio. Los controles por job permanecen; el control conjunto pendiente se describe abajo.
No hay edición, extensión, purge,
recurrencia indefinida, monthly, exclusiones ni retry automático.

Vistas autorizadas añaden SERIES_ID/ORDINAL/COUNT después de columnas calendario;
los índices previos, incluido SESSION_ID11, permanecen. F4 deja REPEAT/COUNT vacíos
para conservar admisión inmediata o una ocurrencia. Snapshot v7 migra sin añadir
ledger a jobs existentes; marcador antiguo con ledger se rechaza. Rechazo timezone
unsafe0777, ownership/alias/tamaño y TZif acotado se conservan; logs403 respetados.
Cgroup driver delegado sigue bloqueado por mountreadonly: ninguna habilitación de
privilegios/remounts/seguridad ni certificación full. Plan/gates generales abiertos.


### Control revisado de series pendientes (metadata v30, scheduler v8)

`L400DSPSER SERIES(primer_numero)` devuelve revisión SHA256, conteos y estado de
cada miembro. `L400CTLSER SERIES(primer_numero) ACTION(*HOLD|*RELEASE|*CANCEL)
REVIEW(token) CONFIRM(*YES)` exige revisión exacta y confirmación; ambos comandos
requieren autoridad actual *ALL en JOBQ y SBSD y las identidades originales fijadas.
Ser propietario del job o poseer *USE no sustituye esos derechos. NSS y catálogo se
revalidan bajo el orden de locks del servicio. Token no concede autoridad.

La revisión cubre admisiones y estados completos, identidad del directorio privado
y versión física del archivo de estado (device/inode/ctime nanosegundos). Cualquier
escritura del scheduler, incluso sobre otra cola o HOLD seguido de RELEASE, exige
una nueva revisión; no es un identificador portátil ni una garantía externa de
idempotencia. Una reapertura sin escritura conserva la revisión; recuperación de
Starting a Interrupted la invalida. No se adapta una revisión a otro almacenamiento.

Un único cambio atómico valida toda la serie antes de modificar sólo Queued/Held.
HOLD deja todos los pendientes Held; RELEASE los devuelve a Queued; CANCEL persiste
Cancelled y resultado Cancelled. Historial terminal, UID/contexto/comando/prioridad,
fechas/ledger, políticas/clase/routing y números se conservan. Cualquier Starting,
Running, RunningHeld, Ending o Interrupted no reconocido bloquea toda la operación.
Tras ACK existente sólo se controlan los pendientes; nunca se recrea el miembro
interrumpido ni se generan procesos, señales, sesiones o nuevos números. No se
borra historial. Sin pendientes se rechaza la operación. RELEASE conserva la
admisión: el worker revalida permisos actuales de programa/definiciones/routing
antes de CALL. HOLD/CANCEL siguen disponibles sin *USE en esos objetos cuando el
operador mantiene *ALL de cola y subsistema.

Siguiente bloque F05: especificar ledger durable para recurrencia indefinida y
otros calendarios, con identidad de ocurrencia, cursor/materialización acotada,
política explícita para missed/DST y recuperación sin duplicación. No extender
silenciosamente el actual COUNT2..32 ni declarar RRULE/cron/IBM completo. Mantener
las dependencias actuales de identidad, admisión congelada, recursos y workers.
Monthly/exclusiones, edición/extensión, routing steps/pools y enforcement
cgroup delegado siguen pendientes conforme al plan maestro; ningún gate aceptado.


### Cadencia semanal finita (scheduler v9, metadata v31)

`SBMJOB REPEAT(*WEEKLY) COUNT(2..32)` conserva los parámetros temporales explícitos
AT/TIMEZONE/MISSED/GRACE y FOLD. Parte de la fecha local inicial y suma siete días
civiles por miembro, con misma hora local y día de semana; no suma604800s UTC.
DST puede producir167/169h. Toda la expansión usa una sola lectura de TZif
protegida y se admite en una transacción. Gap/ambigüedad no revisada de cualquier
miembro, COUNT fuera de rango o horizonte civil/TZif excedido rechazan todo sin
consumir números. No BYDAY, mensual, exclusiones, cron/RRULE IBM ni indefinida.

La cadencia Daily/Weekly queda en cada SeriesBinding y debe coincidir con todos
los miembros y sus fechas. Serie v9 sin cadencia o mezcla de cadencias se rechaza.
El core diario existente delega explícitamente a Daily; no reinterpreta fechas.
Migración v8 sólo acepta cadencia ausente y añade Daily a sus ledgers legítimos,
sin tocar admisiones, fechas/UTC/hash/offset, recursos, estados/historial/sesiones
ni secuencia. Schema legado con cadencia efectiva explícita se rechaza; una
serie semanal etiquetada como diaria falla por intervalo. Migración anterior
1..7 mantiene sus guardas y no inventa ledger para one-shot. La escritura de
migración invalida reviews anteriores; una reapertura sin cambios no escribe.

WRKJOB y revisión de serie añaden CADENCE después de columnas anteriores. Los
controles revisados pendientes y autorización actual de cola/SBS se conservan;
cada CALL revalida original UID/NSS/clase/routing y ambos presupuestos. Weekly
RUNONCE ejecuta cada miembro admitido una vez; SKIP persiste Missed por miembro
pendiente sin PID/sesión, incluso Held. Starting/Interrupted sigue sin retry:
recuperación/ACK no regeneran jobs. Todo historial y ledger se conservan.

Siguiente independiente: contrato de cursor durable e identidad estable de
ocurrencia para materialización acotada de recurrencia indefinida. Requiere
atomicidad cursor+job, recovery/tick concurrente, deduplicación interna y control
revisado de serie ampliable con autoridad actual; no extender COUNT silenciosamente.
Mensual/exclusiones/routing steps/pools/operación y enforcement delegado siguen
en plan maestro. CI Build ISO permanece pendiente de diagnóstico concreto:
Forbidden del log no demuestra causa externa del Docker125. No cambiar build,
permisos o pruebas para ocultar fallos; no aceptar full/gates desde dev.

## Núcleo de cursor durable (schema10; adaptador operativo pendiente)

El núcleo confiable admite un cursor diario/semanal con ventana de1..32 jobs
pendientes o inciertos y lote de materialización de1..32. Cursor y jobs se
persisten juntos en el snapshot privado; ordinal y siguiente fecha civil avanzan
sólo al insertar sus miembros. Otros jobs pueden intercalar sus números sin
alterar el ordinal. El ledger conserva todo el historial y el límite existente
de16MiB del snapshot sigue aplicando: no se promete duración infinita ni purga.
La zona TZif se captura con bytes/digest al admitir y cada UTC se obtiene de esa
captura, sin cambio global TZ ni refresco de reglas de zona al reiniciar.

Ventana llena, Held, Cancelled o Blocked no escriben ni regeneran jobs. Recovery
mantiene un intento Interrupted dentro de la ventana hasta ACK explícito; nunca
reintenta ese ordinal. Cada nuevo miembro conserva contexto/policy/binding y
revalida presupuestos actuales de JOBQ/SBS y la misma identidad del catálogo.
Hueco civil no resoluble o fin del horizonte1970..2099 bloquean el cursor sin
saltar fechas. Un lote posterior puede conservar un prefijo válido y devolver
cantidad insertada + bloqueo explícito; el primer lote es todo-o-nada.

Hold/release/cancel requieren revisión de todos los miembros y la identidad
física del almacén, rechazan miembros activos/inciertos, no envían señales ni
purgan historial. Sólo cancel está habilitado sobre un cursor bloqueado. La
revisión no otorga autoridad: el futuro adaptador debe comprobar sesión/NSS,
*ALL actual en originales de JOBQ/SBS, confirmación y bindings antes de operar,
y el worker debe seguir comprobando originales antes de CALL. No hay aún
COUNT indefinido, comandos de cursor o tick automático autenticado. Metadata de
consola permanece31; no se acepta G05, ISO ni full por estas APIs internas.
Migración de schema9 a10 conserva Daily/Weekly explícitos; schemas anteriores
no pueden introducir un ledger de cursor bajo etiqueta antigua.

## Adaptador autenticado de cursor (metadata32)

SBMJOB REPEAT(*DAILY|*WEEKLY) COUNT(*UNBOUNDED) WINDOW(1..32) requiere AT,
TIMEZONE, MISSED y GRACE explícitos (FOLD conserva rechazo por defecto). Captura
TZif mediante el lector protegido existente; ningún cliente aporta bytes de zona
ni reloj. Requiere *ALL actual de cola y subsistema originales, además de las
comprobaciones CALL/JOBD/CLS/routing existentes. COUNT2..32 sigue admitiendo una
serie finita atómica; WINDOW fuera de *UNBOUNDED se rechaza sin consumir números.

El tick del servicio revisa hasta cuatro cursores activos por vuelta y materializa
hasta un miembro por cursor. La rotación en memoria es sólo una ayuda para repartir
turnos: tras reinicio la posición válida proviene exclusivamente del ledger. Bajo
read lock del catálogo y mutex del scheduler, reconstruye la identidad NSS del
titular original, compara perfil y grupos capturados, verifica *ALL actual de ambos
objetos/IDs y las definiciones/ruta/contexto y admisión CALL originales. No utiliza
la autoridad de un operador conectado para generar. Revocación, reemplazo, cambio
NSS, presupuesto insuficiente o capacidad de snapshot detienen esa materialización
sin saltar fecha/ordinal, refrescar admisión ni afectar otros cursores/jobs.
Persistencia fallida que deja el store inseguro propaga su error; no continúa con
memoria obsoleta. Ventana llena, catálogo ocupado, stop o recovery pendiente no
materializan; un intento Interrupted ocupa ventana hasta RCVJOB confirmado.

L400DSPCUR CURSOR(id) muestra revisión, estado, ventana, siguiente posición,
bloqueo, cadencia, cantidad histórica y ORIGINAL_AUTH_CURRENT. Este último campo
informa autorización/definiciones del titular, no capacidad de presupuesto ni
promesa de ejecución. L400CTLCUR agrega ACTION(*HOLD|*RELEASE|*CANCEL), REVIEW y
CONFIRM(*YES), exige NSS y *ALL actuales del operador en ambos originales y nunca
reintenta ni purga. WRKJOB muestra CURSOR_ID/CURSOR_ORDINAL por miembro.
ENDJOB sobre un miembro libera ventana: no cancela la generación del cursor;
utilizar L400CTLCUR ACTION(*CANCEL) para detener las ocurrencias futuras.

Se conserva límite16MiB/horizonte civil/TZif; no calendario mensual arbitrario,
purga/retención ilimitada ni garantía de equidad/latencia de dispatch. Worker
vuelve a comprobar originales y autoridad antes de CALL; revocar sólo *ALL puede
detener generación mientras *USE aún permite miembros ya admitidos. No se acepta
G05 completo, ISO ni full por pruebas de este subconjunto en userspace.

## Continuación: barrera de fallos de workers D05O

Panic consumido por tick o error de finalización deja latch de fallo del manager;
otro tick no despacha. Join devuelve Result, une todo y clasifica admisiones
sin resultado como Interrupted conservando identidad. Runtime propaga fallo de
batch/connection y aún limpia spool; conexiones terminadas se unen y liberan
cupo incluso con panic. Store poisoned exige reopen/recovery, sin replay ni
RCVJOB automático. Autoridad/CONFIRM/identidad viva siguen vigentes. D05O y
resume precisan evidencia, trabajo cloud y aceptación externa; G05 sigue abierto.
