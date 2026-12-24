# Consola Linux/400

La consola utiliza una presentación de pantalla verde inspirada en AS/400. Admite formatos de 80×24 y 132×27; el formato disponible se selecciona según el tamaño de la terminal.

El acceso solicita usuario, contraseña, programa inicial, menú y biblioteca actual. La contraseña no se muestra. La autenticación utiliza la cuenta del sistema; las autoridades y el contexto del job pertenecen al servicio de runtime.

| Tecla | Función |
| --- | --- |
| Enter | Confirmar una selección o ejecutar un comando. |
| Tab / Shift+Tab | Avanzar o retroceder entre campos. |
| F1 | Consultar ayuda. |
| F3 | Salir de la función. |
| F4 | Solicitar parámetros del comando. |
| F5 | Actualizar una lista. |
| F9 | Recuperar comandos de la sesión. |
| F12 | Cancelar o regresar. |
| Page Up / Page Down | Cambiar de página. |
| Shift+F1…Shift+F12 | Enviar F13…F24. |

Las funciones disponibles se indican en cada pantalla. El regreso conserva el estado de la pantalla anterior. Las opciones de bibliotecas, objetos, perfiles, autoridades y trabajos se confirman con Enter. El estado inferior identifica el perfil efectivo `dev`, `degraded` o `full` y presenta los mensajes del sistema.

WRKLIB y WRKOBJ admiten opciones múltiples. Enter envía todas las filas con Opt y las procesa en orden de pantalla; al volver de un detalle, contenido, miembros, registros o DTAQ continúa la tanda. Cada eliminación y rename conserva su confirmación individual. F12/Esc en una entrada o confirmación cancela las opciones restantes; un error, un destino desaparecido o un cambio de identidad también detiene la tanda. Las selecciones capturan la identidad persistente cuando está disponible; F5 conserva el destino seleccionado en lugar de reutilizar su antiguo índice. F1 y las teclas inferiores describen la entrada o confirmación activa. Se conservan las limitaciones existentes de cada backend; esta navegación no habilita nuevas operaciones de biblioteca en el servicio.

WRKACTJOB, WRKUSRPRF y DSPOBJAUT envían todas las opciones en orden de fila. Los detalles de perfiles y trabajos se cierran con F12/Esc para continuar; WRKJOB vuelve con F3/Esc. Cada fin de job, deshabilitación de perfil y revocación exige confirmación. Cancelar una entrada o confirmación, un error o un destino cambiado detiene las restantes. F5 conserva el destino; la actualización automática de jobs espera mientras hay Opt sin enviar o una operación modal. F1 y el pie de pantalla explican el estado activo. Los perfiles conservan su backend local y las autoridades su ruta local o autenticada existente; esta mejora no completa el ciclo de perfiles ni el gestor F05.

PDM permite elegir biblioteca, archivo fuente y miembro. Sus opciones 2/3/4/5/7/14/16 se envían con Enter y se procesan en orden de fila; al regresar del editor o del visor se continúa con la siguiente. F12 en una operación de miembros cancela los pasos pendientes. La opción 5 presenta fuente de sólo lectura. La selección se conserva por nombre al actualizar.

SEU guarda antes de compilar y al salir con F3. F5 y F12 solicitan confirmación si existen cambios: Enter los descarta y F12 conserva la edición. Un guardado fallido mantiene abierto el editor. F13 permite ir a una línea, F16 buscar y Ctrl+Z recuperar el buffer de edición desde el último guardado o recarga.

Spool admite opciones múltiples de consulta, hold/release, conservación y eliminación confirmada. La lista utiliza los atributos persistidos y el mismo directorio prioritario que WRKSPLF. El visor permite paginar, desplazarse horizontalmente y recargar con F5; F12 continúa las opciones pendientes. La ayuda de F1 y las teclas inferiores corresponden a la operación activa.

El menú principal conserva la organización habitual de tareas. Las funciones específicas de Linux/400 se identifican por su nombre. Permanecen pendientes la integración de spool con el servicio autenticado y los writers, la generalización de opciones múltiples a las demás listas pendientes, pantallas definidas por programas y el resto de administración del plan.

Referencia de presentación y operación: [entorno de usuario IBM i](https://www.ibm.com/docs/en/i/7.5.0?topic=strategy-setting-up-your-user-environment) y [pantallas con opciones y teclas](https://www.ibm.com/docs/en/i/7.6.0?topic=programs-removing-program-objects-from-debug-session).

SBMJOB utiliza la conexión compartida cuando la consola tiene sesión autenticada. CMD admite actualmente CALL PGM(...); JOB y JOBQ son obligatorios y la identidad USER se presenta sin edición. El envío omite USER en el protocolo y conserva el contexto de la sesión. Tras admisión durable vuelve a la pantalla anterior y deja el número de job en el mensaje del servicio. Un CPF de rechazo mantiene el formulario; una pérdida de transporte no reconecta ni reenvía automáticamente y no cambia a la ruta local. En modo local, una salida CLI no cero también se informa como error. La pantalla de trabajos usa WRKUSRJOB USER(*ALL) para presentar pendientes, intentos e historial autorizados por el servicio; muestra Number y JobQ. Opciones 3/6/4/8 operan por número durable con la misma sesión: hold/release, confirmación de end y WRKJOB. La identidad capturada se revalida antes de cada control; un cambio de propietario o error cancela las opciones restantes. WRKJOB consulta metadata y DSPJOBLOG autenticados y conserva una caché sólo hasta la siguiente consulta; Spool consulta WRKSPLF JOB con número/sesión/origen exactos y autoridad vigente; call stack conserva su límite pendiente. Errores CPF/transporte no habilitan consulta ni control local. La ruta local explícita conserva PID y no migra su registry.

Al confirmar ENDJOB por opción4 o F10, la pantalla vuelve a comprobar la
elegibilidad del estado recién consultado. Si ya no permite finalizar, muestra
ese estado y cancela la tanda sin enviar controles. Un cambio todavía elegible
conserva el número durable y la opción solicitada; el acuse no implica que el
proceso haya salido. [Contrato y pruebas](architecture/job-end-confirmation-20261029.md).

Los comandos de data areas autenticadas ofrecen prompting del subconjunto D05A: CRTDTAARA TYPE(*CHAR) LEN(1..2000), CHGDTAARA VALUE y rangos POS/LEN, DSPDTAARA/RTVDTAARA. El contenido CHAR es ASCII imprimible fijo y preserva espacios sin truncamiento. [D05AH](architecture/D05AH-logical-data-areas.md), metadata56, añade TYPE(*LGL) con LEN(1) explícito y valor textual exacto0/1, que sólo cambia completo. Se ejecutan por sesión del servicio; no existe pantalla dedicada. CL compilado por backend C recupera mediante CLVAR con destino local *CHAR LEN literal y rechazo de truncamiento; no es un parámetro remoto ni certificación de la ABI tipada general. Ver [D05A](architecture/D05A-data-areas.md).

DSPMSG MSGQ(biblioteca/cola), con MSGKEY opcional, abre la vista autenticada de inquiries; GENERAL ofrece entrada a la cola sin destino implícito. La consola conserva la misma sesión y no consulta archivos locales cuando falta o falla el runtime. Opt 5 muestra texto, origen histórico y respuesta; Opt 6 prepara una respuesta UTF-8 de 1..2048 bytes y requiere confirmación. Las opciones múltiples se procesan por orden de fila, con número y origen revalidados antes del detalle y de confirmar. F12 en detalle continúa la tanda; Esc la cancela. F12 en entrada o confirmación cancela toda la tanda sin enviar. Page Up/Down permite revisar textos largos; F5 consulta permisos actuales y conserva la selección por número.

Lectura y respuesta conservan autoridades independientes del servicio: poder listar no permite responder. Revocación, sustitución de cola/origen, respuesta concurrente o error vacían la vista y detienen la tanda. Un resultado de escritura incierto no se presenta como enviado, no reconecta ni reenvía. Una nueva sesión autenticada puede inspeccionar la decisión persistida después del reinicio; el origen mostrado sigue siendo histórico y no se adopta ni relanza el job. Esta pantalla cubre el subconjunto de inquiries de [D05B](architecture/D05B-inquiries.md); RCVMSG general, tipos restantes y estado de espera en WRKJOB siguen pendientes.

La metadata de comandos incluye `L400DSPGRANT OBJ(...)` y `L400AUTPLAN OBJ(...) OP(PREPARE|DISPLAY) PLAN(...)` con ayuda/F4 genérica. Son comandos administrativos autenticados: inspección de grants y propuestas inmutables, sin activación ni editor dedicado de permisos. Exigen *ALL de MSGQ y *USE de biblioteca; DISPLAY conserva el autor original. No existe fallback local cuando falla el runtime. El servicio de jobs añade SESSION_ID opcional con asociación durable del worker, visible sólo con identidad y acceso de cola/subsistema vigentes. La UI no lo usa como credencial ni deriva espera de PENDING. WRKJOB añade pestaña Wait (F11/F12) que consulta L400DSPWAIT por número, revalida sesión y sólo muestra estado/cola/key, sin texto ni reply. F5 actualiza y cualquier error purga metadata; F3/Esc cierran la vista sin cancelar la espera. El registro batch distingue WAITING activo, finalización e INTERRUPTED tras reinicio; no relanza/reenvía aplicaciones.

## Spool autenticado — subconjunto F05

Los comandos del servicio y la ayuda F4 genérica usan el contrato de
[D05C](architecture/D05C-authenticated-spool.md): `L400SPOOL` admite texto inline;
`WRKSPLF` filtra por OUTQ/SPLF y `DSPSPLF` usa número durable. Hold/release/cancel
revalidan autoridades actuales; DLTSPLF requiere CONFIRM(*YES). WRKOUTQ/DSPOUTQ
y controles de cola exigen OUTQ explícita. L400CRTWTR/L400RUNWTR/L400DSPWTR/L400RECONWTR exponen writer acotado sólo
en fixture privado sintético, con ownership/*ALL y reconciliación confirmada.
No activan destinos reales.

La pantalla dedicada con runtime utiliza SpoolView autenticada: opciones múltiples
2=Hold, 3=Release, 4=Cancel, 5=Display por número durable y origen capturado.
Cancelación confirma cada archivo y rechaza cambios de estado durante revisión;
visor valida digest/bytes. F5, regreso a pantalla idle y cada operación revalidan;
error/revocación purga datos y tanda. F6 filtra OUTQ. Sesiones sin runtime
conservan backend local. Wrappers FFI con runtime configurado preservan el error del
servicio sin leer rutas locales como fallback. Rutas reales, retención operacional
y administración/transferencia de writers permanecen pendientes.

WRKWTR/L400DSPWTR abren la vista autenticada de writers (GO GENERAL opción 6).
Opciones múltiples: 1 start continuo ligado a conexión, 2 stop solicitado,
3 un dispatch, 5 metadata, 6 reconcile Delivered con proof y 7 cancel claim.
Los dos últimos requieren Interrupted y confirmación con segunda consulta. F5
refresca y purga ante revocación/error; F12 continúa desde detalle o cancela desde
confirmación. Sin RPC por frame/backend local. SESSION_ID es histórico;
WORKER_SESSION/LOOP observan supervisor vivo. Cerrar sesión/daemon detiene el loop;
reopen nunca adopta/relanza. Destinos exclusivamente sintéticos.

WRKWTR F6 configura writer sintético: Writer, OUTQ LIB/NOMBRE y label DEST.
Enter revisa la identidad vigente y confirma configuración Stopped; vuelve a
consultar y el servicio comprueba OBJID exacto. F12 cancela revisión. No inicia
output. CRTOUTQ/DLTOUTQ están disponibles por línea de comandos/F4 v19 sólo en
fixture sintético privado; delete exige OBJID y CONFIRM(*YES), sin registro durable
spool/writer/historial. DLTOBJ/RNMOBJ rechazan OUTQ; ningún purge implícito.

JOBD/CLS disponen de ayuda F4 metadata v20 y comandos de servicio
L400CRTCLS/L400DSPCLS/L400CRTJOBD/L400DSPJOBD. Son definiciones privadas inmutables;
SBMJOB JOBD(LIB/OBJ) captura sus defaults y límites acotados sin sustituir identidad.
CPUSEC/MEMMB/TIMEOUT son extensiones Linux/400, distintas de CRTCLS de IBM.
No hay pantalla dedicada, editor de clases ni routing operacional en este bloque.


### JOBQ/SBSD: fases explícitas Linux/400

Los comandos L400 actuales aceptan QSYS/OBJ explícito. Crear un objeto no registra
el scheduler. La respuesta entrega OBJECT_ID para revisar la fase siguiente.
L400ADDSBSD registra detenido; L400ADDJOBQE registra retenido y exige OBJID de la
cola y SBSID del subsistema. MAXACT admite 1..64 en estas extensiones. F4 muestra
los parámetros mediante metadata v21.

```text
L400CRTSBSD SBS(QSYS/MYSBS)
L400CRTJOBQ JOBQ(QSYS/MYJOBQ)
L400ADDSBSD SBS(QSYS/MYSBS) OBJID(ID_REVISADO_DEL_SBS) MAXACT(1)
L400ADDJOBQE JOBQ(QSYS/MYJOBQ) OBJID(ID_REVISADO_DE_COLA) SBS(QSYS/MYSBS) SBSID(ID_REVISADO_DEL_SBS) MAXACT(1)
```

SBMJOB JOBQ(MYJOBQ) conserva una admisión autenticada. STRSBS SBS(MYSBS) y RLSJOBQ
JOBQ(MYJOBQ) habilitan despacho explícitamente; cada uno solo conserva el otro
control. El job captura los IDs y los verifica nuevamente al lanzar.

Para una cola sin jobs ni historial ni JOBD dependientes, L400RMVJOBQE exige cola
retenida e ID revisado; luego L400DLTJOBQ exige el mismo ID y CONFIRM(*YES). Para
subsistema sin colas/referencias, ENDSBS precede L400RMVSBSD, seguido por
L400DLTSBSD con confirmación. Retirar no borra el objeto; borrar no purga referencias.
Una reapertura entre fases conserva esa distinción. QBATCH/QBATCHSBS mantienen su
lifecycle bootstrap. Las extensiones no completan routing, recursos agregados,
retención ni semántica integral IBM i; [D05](architecture/D05-durable-scheduler.md)
detalla contratos, recuperación y límites verificados.

### Contención al cambiar autoridades

GRTOBJAUT/RVKOBJAUT del servicio esperan hasta un segundo por el lock exclusivo
del catálogo antes de ejecutar una única vez. Los lectores breves de mensajes
pueden coexistir con una espera activa sin rechazar inmediatamente la revocación.
Tras adquirir el lock se comprueban cancelación, guard, recovery y autoridad actual.
CPF3202 informa que el cambio **no se ejecutó** si la contención continúa; los
derechos anteriores siguen vigentes. Una respuesta de error no confirma revocación.
No se repite una mutación después de ejecutarla ni se interpreta timeout como éxito.

### Registro de subsistemas

`L400WRKSBS` abre la lista autenticada de asociaciones registradas que el usuario
puede consultar. Enter muestra el subsistema seleccionado y sus colas autorizadas.
`L400DSPSBS SBS(QSYS/OBJ) OBJID(id)` consulta directamente un ID revisado; OBJID es
opcional para una primera consulta explícita. F5 revalida identidad y permisos;
F12 vuelve a la lista o sale, F3 sale, F1 explica la vista. Un error elimina datos
cacheados; una selección desaparecida o cambiada no se reutiliza por posición.

Estado y MAXACT describen configuración persistente, no utilización de procesos.
El contador incluye sólo colas visibles con IDs verificados. Objetos sin registro,
excluidos o sustituidos se omiten; la consulta no adopta legacy ni reconoce intentos
inciertos. Se necesita el runtime autenticado, sin fallback local. Metadata v22.

### Intentos legacy sin binding

`L400DSPLEG JOB(n)` requiere ser el propietario original por UID/perfil y tener
*ALL actual de QSYS. Muestra el ID actual de biblioteca y el hash del registro que
se revisa. Antes de `L400RCVLEG JOB(n) LIBID(id) REVIEW(hash) CONFIRM(*YES)`, el
operador debe revisar logs, posibles lanzamientos sin PID, descendientes y efectos.
Un proceso no registrado o ya no actual no demuestra que no hubo efectos.

El reconocimiento conserva el job Interrupted y sin binding; sólo marca su
incertidumbre como reconocida. No reejecuta ni mata. IDs/revisión obsoletos, rol
revocado, otro propietario, un proceso conocido presente y jobs con binding
válido son rechazados. RCVJOB mantiene sus controles originales. Metadata v23;
esta extensión parcial no certifica recuperación instalada ni gates/full.

#### Reviewed definition lifecycle (schema v24)

Use `L400DSPDEF OBJ(QGPL/MYDESC) OBJTYPE(*JOBD)` (or `*CLS`) to review the
persistent OBJID and payload DIGEST. `L400DLTJOBD JOBD(QGPL/MYDESC)` and
`L400DLTCLS CLS(QGPL/MYCLASS)` also require `OBJID(...) DIGEST(...) CONFIRM(*YES)`.
F4 metadata defaults confirmation to *NO. Current object *ALL and library *CHANGE
are required; a review token never grants authority. All durable job history and
JOBD class references retain definitions. Unused objects are journaled away without
changing any job; recreation invalidates old reviews. No force/purge/overwrite.

New `L400CRTJOBD` definitions use payload v2 and pin the persistent ID of their
QSYS default JOBQ. `L400DSPJOBD` displays this ID and rejects a replaced dependency;
explicit SBMJOB JOBQ does not bypass its validation. V1 remains readable but
cannot admit new jobs: create a new v2 definition under another unused name.
Already admitted v1 jobs require their original durable matching QueueBinding;
legacy default dependencies unproved by an overridden queue fail before launch.
No automatic migration or identity adoption occurs; retained history is preserved.

#### Immutable revisions (metadata v25)

Review the source with L400DSPDEF, then use L400REVCLS FROMCLS(QGPL/OLD)
CLS(QGPL/NEW) OBJID(...) DIGEST(...) CONFIRM(*YES), optionally changing CPUSEC,
MEMMB or TIMEOUT. L400REVJOBD FROMJOBD(...) JOBD(new) supports JOBPTY, CURLIB and
INLLIBL; omitted values are inherited. F4 leaves optional edits blank and defaults
confirmation to *NO. Current *USE of source/dependencies and *CHANGE of the
new target library are required. Revisions always create a fresh object; no
existing target, owner/grant copy, source overwrite or admitted-policy refresh.

Explicit JOBQ replacement requires QUEUEID; explicit CLS replacement requires
CLSID and CLSDIGEST, all obtained from an authorized review. Legacy v1 needs
explicit JOBQ/QUEUEID, never an automatic upgrade. New objects retain `previous`
lineage; ancestors cannot be deleted until their unused descendants are removed,
and job history remains retained. Lineage does not grant source/ancestor rights.


F4/help metadata v26 añade `L400CRTRTG`, `L400DSPRTG`, `L400DLTRTG` y RTGDTA
optativo de SBMJOB. Creación exige revisiones de SBS/clase y CONFIRM(*YES); borrado
revisión ID/hash exacta. Cancelar F4 no crea objetos ni admite jobs. Sin RTGDTA
no se selecciona ruta; con RTGDTA se exige JOBD, autoridad actual de la ganadora
y binding real, sin fallback. No existe pantalla dedicada de edición de rutas
ni semántica IBM certificada: ver [D05](architecture/D05-durable-scheduler.md).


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


Calendario de ocurrencia única (metadata v28): SBMJOB agrega AT, TIMEZONE, FOLD,
MISSED y GRACE, todos optativos para conservar envío inmediato. Con AT se exige
zona explícita, política y margen. FOLD omitido rechaza ambigüedad; *FIRST/*LAST
seleccionan la UTC revisada, gap se rechaza. F4 inicia temporal vacío, cancelar no
admite jobs. WRKJOB expone UTC/offset/digest/política originales. Ver D05 para
límites de TZif, SKIP al vencer y recurrencia pendiente.


Recurrencia finita (metadata v29): SBMJOB REPEAT(*DAILY) COUNT(2..32) exige los
parámetros temporales completos. F4 ofrece REPEAT/COUNT vacíos; cancelar no admite
miembros. WRKJOB muestra SERIES_ID/ORDINAL/COUNT, y cada job conserva los controles
existentes. DST mantiene hora local, un gap rechaza toda la serie. RUNONCE/SKIP
operan por miembro; recurrencia indefinida sigue pendiente.


Control de serie (metadata v30): L400DSPSER SERIES(primer_numero) devuelve REVIEW
y estados; L400CTLSER exige SERIES, ACTION(*HOLD|*RELEASE|*CANCEL), REVIEW actual
y CONFIRM(*YES). F4 muestra esos campos en ambas anchuras y cancelar no escribe.
Requiere *ALL actual de cola y subsistema. Cambia sólo pendientes, conserva todo
el historial y bloquea miembros activos/inciertos; cualquier escritura concurrente
exige revisar de nuevo. No modifica procesos ni regenera ocurrencias; ver D05.


Cadencia semanal (metadata v31): REPEAT admite *DAILY o *WEEKLY con COUNT2..32
y parámetros temporales completos. *WEEKLY mantiene hora local y día de semana;
gap/ambigüedad no revisada rechaza la serie entera. WRKJOB y L400DSPSER muestran
CADENCE al final de las columnas. F4 conserva REPEAT/COUNT vacíos para one-shot;
los controles revisados siguen siendo pendientes y requieren autoridad actual.

Núcleo interno de cursor durable (schema11; ledger incorporado en10): ventana/lote1..32 y ledger atómico,
TZif capturado, bloqueo explícito y controles revisados, probados en userspace.
El adaptador autenticado y tick siguen pendientes: COUNT indefinido y comandos
operativos de cursor no están habilitados. La interfaz actual conserva metadata31
con recurrencia diaria/semanal finita2..32 y sus controles existentes.

Adaptador de cursor (metadata32): SBMJOB REPEAT(*DAILY|*WEEKLY)
COUNT(*UNBOUNDED) WINDOW(1..32) con AT/TIMEZONE/MISSED/GRACE completos. Requiere
*ALL actual de JOBQ/SBS originales; la ventana acota jobs pendientes/inciertos,
no duración o historial. F4 ofrece WINDOW vacío y ayuda de COUNT; cancelarlo no
admite jobs. WRKJOB agrega CURSOR_ID/CURSOR_ORDINAL. L400DSPCUR CURSOR(id) devuelve
REVIEW y ORIGINAL_AUTH_CURRENT; L400CTLCUR CURSOR(id) ACTION(*HOLD|*RELEASE|*CANCEL)
REVIEW(token) CONFIRM(*YES) controla generación y pendientes. ENDJOB de un miembro
no detiene el cursor. Revisión se invalida con cambios del snapshot; reconsultar
antes de confirmar. El tick revalida al titular original y no adopta permisos
prestados del operador. Ledger, fechas fallidas y límites están en D05.

## Verificación live en CI (TCG)

El verificador `scripts/test/test_ci_iso_boot.py` inicia la ISO recién construida
por UEFI/OVMF con emulación TCG, sin KVM, red ni discos del host. Exige pantalla
Sign On completa y luego el menú principal real tras autenticarse con los defaults
públicos QSECOFR/l400 del builder. Reconstruye celdas ANSI para no confundir redraws,
echo o logs de login con los resultados. La evidencia conserva log serial acotado,
SHA256 de los bytes ISO leídos en el runner, versión QEMU y estado de cada etapa.
No descarga artifacts ni consulta credenciales de instalaciones reales.

Esto verifica sólo arranque live y sign-on cuando el job termina success. No prueba
instalación, reinicio persistente, operación completa ni perfil full. La sonda
histórica `test_e2e_install_qemu.sh` espera un login root/shell que no representa
la imagen actual: root se elimina y QSECOFR entra en TUI. Adaptar ese flujo exige
probar el menú de instalación y las sesiones persistentes reales; no se habilita
una shell alterando cuentas/seguridad para satisfacer aquel fixture. El marcador
boot-mode y la cuenta se conservan según código; CI pendiente no equivale a boot.

El recorrido batch nativo con PostgreSQL tiene una [sonda sintética reproducible](architecture/D05E-batch-postgresql-probe.md). WRKACTJOB muestra el proceso mientras ejecuta y WRKJOB/DSPJOBLOG conservan su resultado. CALL está limitado a30s; una ISO construida no acredita una base configurada ni este recorrido dentro del guest.

DSPDTAQ consulta la cola mediante la sesión autenticada y muestra bytes/orden sin
consumir. F6 prepara envío; F7 confirma el consumo de la cabeza FIFO actual;
F12 cancela. F5 revalida y F21 activa actualización opcional cada5s. Revocación,
identidad cambiada o error vacían la vista y los borradores; un efecto sin ACK
no se repite. Ver [contrato DTAQ](architecture/D05D-authenticated-data-queues.md).

La sesión cubre el error de BusyBox al consultar tamaño cero; el TUI inicializa las dimensiones faltantes del terminal controlador a80×24 y conserva tamaños válidos. Las pruebas PTY no sustituyen el arranque live de la ISO.

### Valores de la instalación

En `GO DEFINE` elegí 1 o usá `WRKSYSVAL`. La opción 5 muestra el
detalle del valor. Para cambiarlo, escribí 2 y pulsá Enter, o usá F4.
Ingresá el nuevo valor y pulsá Enter para revisar el anterior y el nuevo.
F10 confirma y F12 descarta. F5 vuelve a consultar la revisión vigente.
Sólo una sesión interactiva de la cuenta del servicio con autoridad
`*ALL` sobre `CHGSYSVAL` puede confirmar cambios. En la instalación esa
cuenta es QSECOFR.

| Valor | Uso |
| --- | --- |
| `QSYSNAME` | Nombre visible en el estado del sistema, de 1 a 10 letras o dígitos, con letra inicial. |
| `QDATEFMT` | Fecha del panel en ISO, DMY o MDY. |
| `QTIMZON` | UTC o desplazamiento fijo entre `-1200` y `+1400`. El planificador y los plazos de retención mantienen UTC. |
| `QSTGLOWLMT` | Avisar cuando el espacio disponible esté por debajo del porcentaje indicado, entre 1 y 50. |

`WRKSYSSTS` muestra el reloj del operador y el espacio disponible del
catálogo y de la base instalada. Si aparece LOW, revisá retención y
capacidad antes de liberar salidas. Los indicadores de hora, espacio
y protección son de consulta. La vista local sin conexión sólo informa
el perfil de la terminal.

Desde la línea de comandos, si la lectura actual muestra revisión 0,
se puede ejecutar `CHGSYSVAL SYSVAL(QTIMZON) VALUE(-0300) REVISION(0)`.
El servicio comprueba la revisión y la identidad de nuevo. Cerrá primero
cualquier transacción pendiente. Si se interrumpe una confirmación,
consultá `WRKSYSVAL` antes de decidir si hace falta volver a cambiarla.
Ante una configuración dañada se rechaza la edición y se debe recuperar
la configuración guardada.

### Desarrollo desde una sesión instalada

En `WRKMBRPDM`, F6 crea un miembro. Indicá la extensión, por ejemplo
`CALC.RPGLE`, `DRIVER.CLP`, `FIX.C`, `SAY.CBL`, `INPUT.DSPF`,
`LIST.PRTF` o `TOTAL.SQL`. La opción 2 abre SEU. F14 solicita la
compilación y F15 salta al diagnóstico siguiente con línea y columna.
La opción 16 ejecuta programas. Los formatos DDS requieren un nombre
disponible y nunca invocan un programa homónimo.

Para probar un buffer RPG puro, F22 abre el depurador local. Elegí el
formato, marcá una parada con F9 y continuá con F5. Tab cambia el panel
de inspección. F12 regresa al editor. Esta ejecución local cubre el
subconjunto descrito en D07CR.

Para SQL, las opciones 14 y 16 abren SEU. F14 pide confirmación, F12
vuelve a la edición y F10 guarda, comprueba la revisión y envía el
miembro completo al trabajo actual. Una sentencia puede cambiar datos.
Si hay una transacción pendiente, revisá COMMIT o ROLLBACK antes de
publicar cambios en fuentes o compilar.

En los resultados de STRSQL, F19 prepara una copia tabulada con
encabezados. Escribí la cola calificada, por ejemplo `EDLIB/EDOUT`,
y pulsá Enter para revisarla. F12 cancela y F10 envía la copia. El
servicio comprueba la autoridad y devuelve el número de spool.
Repetir el mismo contenido en la misma cola y trabajo recupera el
comprobante. Usá WRKSPLF para revisarlo.

### Demo live PostgreSQL aislada (opt-in; WIP)

Estado confirmado 2026-10-10: fuente adf9d67/CI38010042737 pasa live default,
pero **la demo falla en initdb por Permission denied sobre /dev/null como
postgres**. El recorrido siguiente es el objetivo reproducible pendiente,
no una capacidad guest aceptada. Propuesta de acceso null efímero no aplicada;
requiere decisión del padre bajo la restricción de seguridad. Véase resume.md.

En GRUB elegir **Linux/400 Live PostgreSQL demo (ephemeral)** o hotkey `d`.
No es el arranque default ni una instalación. Sólo perfiles dev/degraded,
modo live y `l400.demo=postgres`; full/installed/install/rescue se rechazan.
La consola usa QSECOFR/l400 público ya existente; no se crean contraseñas
operativas. Se prepara un PostgreSQL18 local, sin TCP, datos/socket privados
bajo `/run/l400-live-demo`, descartados al apagar/reiniciar. Administrador peer
por UID0/QSECOFR; roles de jobs SCRAM restringidos son los existentes del runtime.
Ambas consolas comparten el runtime y los datos sintéticos. No conectar datos reales.

Después de Sign On, desde Selection or command:

1. `SBMJOB CMD(CALL PGM(QGPL/BATCHPG)) JOB(DBDEMO)`.
2. F12 y `WRKACTJOB`: DBDEMO/QSECOFR ACTIVE durante unos10 segundos.
3. F12 y `WRKJOB JOB(n)` con el número devuelto: Completed y PID real.
4. F12 y `DSPJOBLOG JOB(n)`: LIVE-DEMO-NATIVE y LIVE-DEMO-POSTGRES-OK.
5. F12 y `DSPPFM FILE(QGPL/BATCHDB)`: ID1, VALUE42.

BATCHPG es C compilado en guest por CRTPGM desde BATCHSRC; CALL utiliza su
canal autenticado heredado para SQL, conserva la identidad QSECOFR/UID0 del
submitter en el job y baja el worker nativo a `nobody`, sin grupos suplementarios,
con no_new_privs y límite30s. La sonda exige ese descenso; no corre el C como
root ni habilita shell arbitrario. Batch desde submitter no-root se prueba
por separado en cloud. Su servicio queda sólo hasta reboot;
logs y configuración DB privados en `/run/l400-live-demo`; configuración compiler
root-owned600 en `/opt/l400/live-demo-toolchain.json`, sin credenciales. Fallo de startup cierra
la demo: no reconecta a DB externa ni cae a consola legacy como éxito.

CI ejecuta `python3 scripts/test/test_ci_iso_boot.py --postgres-demo --iso
output/linux400.iso --work-dir /tmp/unique-new-evidence` con QEMU TCG, OVMF,
`-nic none`, ISO readonly y variables EFI nuevas. Guarda serial, pantallas y
summary; esta prueba debe resultar success al SHA exacto antes de afirmar el
recorrido. Instalación, persistencia/reboot y full se prueban aparte.

Los comandos CRTMSGF/ADDMSGD/DSPMSGD ofrecen prompting por metadata35 y ejecutan
el catálogo estático autenticado por servicio. No hay pantalla dedicada MSGF;
DSPMSG conserva su transporte literal. [Límites D05F](architecture/D05F-message-files.md).

SNDPGMMSG por servicio admite MSGF/MSGID junto con TOMSGQ/KEY, excluyendo
MSG/MSGTYPE (metadata36). El prompting describe ambas formas; DSPMSG mantiene
sus siete columnas y operación actual, mientras el store conserva procedencia
durable. [Contrato D05F](architecture/D05F-message-files.md).

Los programas CL C con MONMSG aceptan identificadores CPF literales completos
(7 caracteres ASCII); CPF0000 sigue siendo el genérico explícito. Un filtro
alfanumérico no captura otro error por conversión numérica. Filtros malformados
o no CPF se rechazan al compilar; los patrones de familia y escape real
siguen pendientes. [Límites D05G](architecture/D05G-cpf-monitors.md).

## Orientación explícita de experiencia —2026-10-10

Andrés prioriza forma de trabajo, look and feel y UX, sin exigir compatibilidad
o interoperabilidad IBM/5250. Variables MSGF usan PARMS y ARG1..ARG8 textuales,
{n} en el template, y errores de uso que indican qué corregir. Literales
existentes permanecen iguales; el usuario ve texto expandido. Diagnóstico
técnico debe estar disponible a administración autorizada, separado del flujo
normal; no se esconden fallos ni se presentan capacidades inexistentes.

Entrada SSH implementada en el template y comprobada con OpenSSH/TUI real
en fixture offline descartable (no deployment/ISO certificado):
entrada directa a terminal del producto, nunca bash/sh; exit/fallo cierra la
conexión o permanece dentro del producto sin fallback a shell. Identidad SSH
no permite adoptar otro UID/perfil ni saltar autoridades. Administración y
mantenimiento necesitan política explícita dentro del producto; entradas de
rescate externas requieren aprobación específica y no se crean implícitamente.
No hay autorización aquí para configurar sshd, shells, cuentas, permisos o
accesos reales de Oracle/host. Ocho pruebas PTY cloud verifican entrada, identidad, cierre y rechazos. El
preflight SSH se ejecuta antes de perfiles/bootstrap/rescate y reemplaza el
lanzador por la TUI; no reinicia al terminar. No cambia cuentas ni servidor.
Ver [contrato SSH](architecture/ssh-terminal-entry.md).

E2E23 verifica key auth sintética, Sign On/entrada coherente, UID1001,
80x24/132x27, F3, desconexión y SIGTERM de TUI con cierre/restauración del
cliente. No demuestra login posterior al runtime ni acceso de producción listo.

Confirmar recibido (7) marca atendido conservando mensaje, respuesta y origen;
no es Responder (6), no elimina ni libera capacidad. Sólo consultas respondidas
o mensajes INFO/DIAG pueden confirmarse. Se revisa antes de enviar y se
reautorizan lectura/confirmación; F12 cancela, fallos no reintentan solos.
DSPMSG mantiene STATE original y añade ATTENDED(YES/NO); la tabla muestra
ATTENDED con historial visible. La opción 4 «Delete history» es una acción
administrativa separada con revisión explícita: sólo retira contenido ya atendido,
requiere *ALL actual y no se ejecuta desde confirmar. Conserva números, auditoría
y decisiones de reintento; no conserva texto/respuesta/argumentos retirados. Una
espera viva impide la retirada. F12 cancela y la pantalla no reenvía ante
incertidumbre; un refresh revocado borra la vista y muestra el error.

L400DLTMSG MSGQ(...) MSGKEY(...) KEY(...) exige una clave durable para reintentos
y devuelve REMOVED; SNDPGMMSG exacto posterior devuelve el número original
con REMOVED, sin readmitir. ACK y reply exactos conservan sus decisiones previas.
L400WAITMSG propio falla visiblemente si la respuesta fue retirada. El límite
separado de 4096 decisiones retiradas no expira claves ni promete retención
ilimitada. Contrato y límites pendientes: D05L; ningún gate F05/full aceptado.

La pestaña Wait de WRKJOB muestra HISTORY_REMOVED/Active NO si el contenido
fue retirado administrativamente. Mantiene identidad de job/sesión/cola/número
y explica que no existe respuesta disponible. Es observación, no entrega ni
reanudación; F5 reautoriza y una denegación limpia los datos anteriores. El
intento durable mantiene su resultado original y no se adopta otra sesión.

RCVMSG autenticado permite lectura no destructiva de *FIRST o número positivo,
con WAIT0..30 para llegada y RMV(*NO). F4/ayuda usan metadata40. EMPTY/TIMEOUT
no son respuestas de operador; lectura no confirma/consume ni elimina. CL C
admite MSG/STATE/RPY/KEYVAR como salidas distintas y no usa fallback local.
Contrato y límites en [D05R](architecture/D05R-nonconsuming-reception-driver-contract.md).
DSPJOBLOG muestra también intenciones/resultados batch correlacionados de D05Q,
incluida historia incompleta tras caída, sin inferir éxito de una intención.

WRKSPLF JOB(n) selecciona spool por asociación durable y requiere autorización
actual de JOBQ/SBSD y OUTQ. WRKJOB/Spool muestra sólo metadatos, sin payload ni
fallback local; errores o fila de otro origen vacían la vista. Contrato D05S;
metadata41 conserva F4/ayuda comunes. Delivered del driver sintético no acredita
impresión/exportación real ni PRTF.

Continuación 2026-10-11: ayuda/prompting metadata45 expone CHGOBJOWN y
RNMOBJ OBJTYPE(*OUTQ) NEWOBJ(nombre); [D05Y](architecture/D05Y-ibm-outq-ownership-rename.md)
define el subset sintético, revocación/retención de autoridad y renombre de cola
registrada vacía. No añade un formulario de transferencia de writer ni cambia
las confirmaciones individuales de las tandas existentes.

Metadata46 incorpora SEQ/KEYLEN/KEYHEX/KEYORDER(EQ)/PEEK para DTAQ por clave
[D05Z](architecture/D05Z-keyed-data-queue-equality.md). El visor FIFO existente
no conserva KEYHEX entre acciones; operación keyed se limita a comandos de
sesión hasta implementar su vista específica.

D05AA/metadata47: DSPDTAQ abre atributos de cola keyed sin leer entradas; F8
elige clave hex exacta, F4/F5 y envío/recepción la conservan. F7 confirma la
entrada más antigua de esa clave, no la fila seleccionada. Sin filtro no hay
efectos; entrada inválida, echo distinto, revocación y ACK fallido purgan o
detienen la operación sin replay. Ayuda visible80×24/132×27.

Metadata48/D05AB enumera seis operadores RCVDTAQ. Resultado estructurado
distingue SEARCH_KEYHEX original de KEYHEX elegida; la vista D05AA permanece
EQ y conserva sus recorridos. No equiparar bytes UTF-8 con colación IBM.

D05AC/metadata49: F8 edita clave y Tab/Shift-Tab cambia comparación. Vista
relacional muestra claves reales en orden clave/FIFO. F7 muestra candidata
observada y confirma primera actual; recibo informa clave consumida sin
sobrescribir umbral. F6 envía a la clave exacta del umbral, sin usar operador.
Identidad, grant y ACK se revalidan; error purga sin replay.

Metadata50/D05AD: WRKACTJOB usa consulta activa en lugar de WRKUSRJOB;
WRKUSRJOB USER(*CURRENT|*ALL) conserva historial y SBMJOB vuelve al historial
del usuario para ver queued. F11/WRKJOB muestran observación actual de proceso
CPUms y RSS estimado, no cuotas/enforcement. No PID reutilizado ni cero ficticio.

CALL distingue en el diagnóstico desconexión del llamador, vencimiento del plazo
elapsed y cancelación explícita. SBMJOB permanece independiente de la conexión
remitente. ENDJOB conserva intención durable y estado terminal después de reaping;
los efectos DB ya confirmados permanecen visibles. No implica nuevos límites para
jobs largos: [D05AE](architecture/D05AE-bounded-call-lifecycle.md).

D05AF (metadata51) añade HOST_EXECUTION_SECONDS/EFFECTIVE_EXECUTION_SECONDS a
WRKACTJOB/WRKUSRJOB/WRKJOB; F11 y detalle muestran presupuesto Linux capturado.
`--batch-execution-seconds` pertenece al arranque del runtime, rango1..120/default30,
no se acepta desde SBMJOB. Con clase se conserva el TIMEOUT inferior; sin clase un
host explícito permite la ejecución prolongada acotada de integración. *IMMED
cancela espera SQL además del grupo nativo; *CNTRLD conserva contrato vigente.
Ver [D05AF](architecture/D05AF-finite-batch-host-budget.md).

D05AG (metadata52): L400CRTCLS/L400REVCLS admiten TIMEOUT Linux1..120.
31..120 requiere CLS v3 explícita; v1/v2 conservan máximo30/default30.
El plazo efectivo sigue siendo mínimo(host capturado, clase); con presupuesto AS
de cola/subsistema se exige clase y se reserva MEMMB.
[Contrato](architecture/D05AG-classified-long-batch.md).

Metadata53: WRKJOB muestra Database (at job start), POSTGRESQL/NONE/UNKNOWN.
Es captura de la sesión propia del worker, nunca health actual ni credenciales;
legacy/sin binding permanece desconocido.

## Selección de mensajes D05BD

`DSPMSG MSGQ(QGPL/MIQ) MSGTYPE(*INFO) ATTENDED(*NO) SEV(40)` selecciona
mensajes informativos todavía no atendidos de severidad al menos40. Tipo y
atención admiten `*ALL`; severidad mínima0 incluye todos los niveles. F5,
detalle y revalidaciones conservan los mismos criterios y sesión. La selección
activa aparece sobre la lista. Un cambio concurrente de atención o nivel que
excluye el mensaje detiene la acción preparada y purga la vista.

RCVMSG RMV(*NO) comparte esos criterios y devuelve el retenido más antiguo
coincidente; WAIT espera llegada coincidente, sin cursor ni lectura destructiva.
RMV(*YES) exige número/KEY explícitos y criterios neutros; un filtro no neutro
se rechaza antes de confirmar incluso un recibo retirado. No hay nuevos outputs
ni cambio del ABI C de recepción. F4 obtiene criterios/defaults de metadata75.
[Contrato y límites](architecture/D05BD-message-selection.md).

## F4 desde la cola de mensajes

F4 en la lista conserva cola, número opcional, tipo, atención y severidad mínima
en el formulario compartido. Desde la entrada de cola conserva lo ya escrito;
si está vacía, exige elegir destino sin asumir QSYSOPR. F12/Esc vuelve a la misma
pantalla, cuya lista se revalida con la sesión actual. Enter abre la consulta con
los criterios editados; borrar MSGKEY sólo ocurre por edición explícita.

Primero revisar o cancelar opciones por fila pendientes: F4 no abandona una
selección ni interrumpe un detalle/reply/confirmación. La ayuda inferior muestra
la tecla donde es válida. Abrir formulario usa metadata compilada local; la
consulta ejecutada exige autoridad actual del runtime y no tiene fallback a
archivos locales cuando falla el servicio. [Contrato D08F](architecture/D08F-message-operator-prompt.md).

## Revisión de retención desde DSPMSG

F6 consulta la identidad actual de la cola por la sesión y abre L400RTNMSG con
OP(*PLAN). KEEP queda vacío para elegir cantidad0..64; BEFORE es un corte
opcional absoluto de fecha del ACK, sin plazo o reloj inferido. La retención
abarca la cola completa: tipo, atención, severidad y MSGKEY de la lista no la
limitan. El servicio exige autoridad administrativa para obtener el plan;
lectura del catálogo no la concede. Opciones de filas y modales deben terminar
o cancelarse antes de abrirlo.

El plan muestra hash completo, capacidad, conteos y cada número seleccionado.
Page Up/Down revisa todos los campos en80/132 columnas; F4 conserva la consulta
exacta y F12 retorna. La revisión no cambia historia ni configura política.
Aplicar desde el comando existente conserva requisitos explícitos de hash,
clave y confirmación; F6 no los completa ni ejecuta automáticamente.
[Contrato D08G](architecture/D08G-message-retention-prompt.md).

## D07BP — referencias locales en SEU

El código de SEU incorpora F21 (Shift+F9) para miembros RPGLE abiertos por PDM
(opciones2/5). Consulta el buffer actual, incluidos cambios sin guardar; también
funciona en modo de sólo lectura. Primero se elige 1=RPG-FREE1 o 2=RPG-COLUMN1;
no se deduce formato ni compatibilidad con RPG histórico. Flechas/Home/End/PgUp/
PgDn seleccionan; Tab alterna el símbolo léxico exacto/todos y conserva la fila;
Enter vuelve a su línea/columna. F4 cambia formato; F3/F12/Esc sólo cierran la
consulta, sin guardar ni salir del editor. F7 conserva sus referencias de
compilación guardadas y no es la misma operación.

La consulta está limitada a65536bytes y RPG puro: SQL, archivos y otros tipos de
miembro se rechazan sin filas parciales. Es análisis estático directo; no afirma
efectos de ejecución ni alias transitivos. Las coordenadas se comprueban contra
el buffer antes del salto. PASS20tests aislados (18nuevos y2del teclado compartido),
widget Ratatui real en Frame/TestBackend, Clippy/formato. El hook SEU se revisó y
formateó; no se compiló/ejecutó el binario TUI completo por la exclusión F09.
No aceptación de terminal instalada/PDM autenticado/ISO/full. Ver
[D07BP](architecture/D07BP-seu-rpg-symbol-navigation.md).


## D07CR — depurador local del buffer SEU

F22(Shift+F10) abre el depurador local para fuente RPGLE, incluso cambios sin
guardar y modo sólo lectura. Elegir F9=FREE o F10=COLUMN sólo prepara el perfil;
F5 inicia una invocación explícita. Usa inicializadores de declaraciones, sin
valores externos. No guarda/compila el miembro ni llama un programa instalado.

Antes de iniciar: flechas y F9 configuran breakpoints. En pausa:F11=paso dentro,
F10=siguiente,F6=salir de procedimiento,F5=continuar,F12/F3=detener el intérprete.
F1 abre ayuda sin avanzar. En terminado/detenido/error,F12 vuelve al mismo editor;
F5 no reejecuta ni reanuda. EOF/error de UI en pausa detiene cooperativamente;el
error de UI sigue siendo error. Ventanas menores de80×24 sólo permiten salir o
pedir detener, sin comandos de ejecución ocultos. Se comparten geometrías80×24 y132×27.

Se reutiliza el motor/vista puro existente. SQLRPGLE,DCL-F,EXEC SQL y llamadas
externas no entran en este perfil. Los adaptadores SQL/I/O en proceso existentes
no se conectan ni se reemplazan por datos ficticios. Compilación y tests de
componentes no equivalen al recorrido instalado sign-on/PDM/SEU;ver
[alcance y aceptación](architecture/D07CR-seu-local-debug-dialog.md).

## Pools lógicos y revisión conjunta de stores

`GO CMDSYS`/`GO GENERAL`, opción8, abre `WRKPOOL`. Enter consulta sin crear
configuración. F4 abre parámetros y ayuda; Page Up/Down recorre todos los campos,
incluido REVIEW completo. La administración requiere *USE del CMD y *ALL actual
de todas las JOBQ/SBSD registradas. Metadata CMD92 requiere bootstrap normal
revisado antes de usar un root instalado antiguo; no se activa aquí.

Cada cambio requiere el REVIEW obtenido de la última respuesta y CONFIRM(*YES).
El token cambia si cambia cualquiera de los stores; volver a consultar tras error.
Ejemplos de parámetros (sustituir tokens/generaciones por valores observados):

```text
WRKPOOL
WRKPOOL ACTION(*CRT) POOL(SYSTEM) CPUUS(200000) MEMMB(256) HIGHMB(192) PIDS(128) CPUWGT(100) IOWGT(100) REVIEW(<token>) CONFIRM(*YES)
WRKPOOL ACTION(*CRT) POOL(BATCH) PARENT(SYSTEM) PARGEN(<gen>) CPUUS(100000) MEMMB(128) HIGHMB(96) PIDS(64) CPUWGT(100) IOWGT(100) REVIEW(<nuevo-token>) CONFIRM(*YES)
WRKPOOL ACTION(*ROUTE) JOBQ(QBATCH) POOL(BATCH) GEN(<gen>) REVIEW(<nuevo-token>) CONFIRM(*YES)
WRKPOOL ACTION(*RECONCILE) JOB(<numero-durable>) REVIEW(<nuevo-token>) CONFIRM(*YES)
```

*CHG exige el conjunto completo de límites y GEN; *UNROUTE requiere JOBQ;
*RMV requiere POOL/GEN y nodo drenado sin dependencias. No hay caps implícitos.
CPUUS usa período fijo100000us; MEMMB/HIGHMB son MiB; PIDS limita tareas, no jobs.
Capacidad sin asignar es diferencia de caps configurados, no RAM libre observada.

*RECONCILE sólo libera una asociación exacta con Failed/LaunchError y sin proceso.
RETAIN indica que no se puede inferir liberación: no reintenta, adjunta claims,
inspecciona PIDs o ejecuta jobs. La configuración presente **bloquea dispatch**
porque falta backend físico de join/enforcement, incluso después de retirar todos
los nodos. No usar estos ejemplos como activación física. Alcance, pruebas y
pendientes en [D05CY](architecture/D05CY-pool-console-reconciliation.md).

## Origen y decisiones de un mensaje vigente

En DSPMSG, opción5 y **F8=Decisions** leen origen y actores capturados para ese
mensaje, con Read actual de la cola. F5 recarga y descarta esos detalles; errores
purgan la vista. Page Up/Down recorre el texto. También está disponible:

```text
L400DSPMDE MSGQ(QSYS/MI_COLA) MSGKEY(123)
```

La primera tabla conserva las9 columnas DSPMSG; la segunda identifica SEND,
REPLY y ACK presentes, actor UID/perfil/job, tipo y MESSAGE_SEV del mensaje original,
fuente e IDs MSGF capturados. KNOWN_ACK_MS sólo aparece si se registró la fecha
ACK. NULL conserva ausencia de dato: no hay tiempos SEND/REPLY ni severidad propia
de respuesta inferidos. Los IDs capturados no se resuelven a la definición actual.

La consulta sólo admite mensajes vivos de la cola actual; no reconstruye retirados
ni es un log operacional. No modifica envío, respuesta, confirmación o retención.
CMD93 requiere bootstrap normal revisado en un root instalado antiguo; no se activa
el servicio en este incremento. [Alcance y evidencia](architecture/D05CZ-message-decision-detail.md).

## Reportes PRTF producidos por programas

`l400::report_spool::PreparedReport` conecta el modelo PRTF y buffers L400TXT1
con el comando L400SPOOL existente mediante la RuntimeSession del caller. Exige
OUTQ calificada, key estable y nombre de salida explícitos; preserva páginas/FF,
valida todos los registros y totales antes de enviar, y comprueba el recibo.
El número confirmado selecciona WRKSPLF/DSPSPLF existentes. Ready/Held reflejan
la política actual de la OUTQ, sin iniciar writers ni impresión.

Un intento incierto no se reenvía automáticamente: revisar cola/key antes de
construir otro. Payload máximo65536bytes; no se trunca ni reparte en salidas
parciales. El puente Rust/glue no acredita archivo catalogado, llamada instalada
C/COBOL/RPG, ABI ILE o consola instalada. [API, pruebas y fronteras](architecture/D07CX-prtf-spool-integration.md).

## PRTF catalogado y productores C/COBOL/RPG

`L400DSPPRT PRTF(ORDAPP/REPORT)` devuelve un snapshot de un *FILE con payload
canónico L400FMTFILE1/PRTF: nombre, ID, digest y manifiesto. Requiere *USE vigente
de biblioteca/objeto y Read. No crea un PRTF ni acepta PF/LF/DSPF por apariencia.
`CatalogedPrinter::resolve` consume esa respuesta por la sesión del caller.

`ReportCollector` reúne header/detalles de los bindings reales. C y COBOL usan
el contexto prestado descrito por `libl400/include/l400_prtf_records_v1.h` y el
helper C enlazable; RPG recoge DS calificadas de una Execution exitosa. El glue
llama finish y submit_cataloged. `L400PRTF` exige OBJID/DIGEST revisados y revalida
PRTF y OUTQ antes de delegar al spool existente; el SDK verifica luego el recibo.
TEXT ya está renderizado por el caller, no es ejecución DDS en el servidor.

Contexto nativo es intraproceso/scope/hilo únicos y no cruza exec ni se retiene.
Un error conocido bloquea el informe entero. No hay envío/replay automático.
La metadata CMD95 requiere bootstrap normal revisado en un root instalado viejo;
no se activa aquí. Los creadores se describen abajo; entrada/glue del programa
instalado siguen pendientes. [Contratos, evidencia y límites](architecture/D07CY-language-prtf-catalog.md).

## Crear DSPF/PRTF desde miembros fuente

```text
CRTPRTF FILE(ORDAPP/REPORT) SRCFILE(ORDAPP/QDDSSRC) SRCMBR(REPORT) TEXT('Informe')
DSPOBJD OBJ(ORDAPP/REPORT) OBJTYPE(*FILE)
L400DSPPRT PRTF(ORDAPP/REPORT)
CRTDSPF FILE(ORDAPP/DISPLAY) SRCFILE(ORDAPP/QDDSSRC) SRCMBR(DISPLAY)
L400DSPDSP DSPF(ORDAPP/DISPLAY)
```

FILE/SRCFILE son nombres LIB/FILE explícitos; destino QTEMP privado no soportado.
SRCFILE debe ser *FILE/SRC y
SRCMBR contiene DDS UTF-8 del subconjunto soportado. Los creadores exigen
*USE del CMD y fuente y *CHANGE/Add de biblioteca destino; generan *FILE con
atributo PRTF/DSPF, ID nuevo y *PUBLIC *EXCLUDE. TEXT admite hasta256 bytes.
Un objeto existente o cualquier REPLACE/parámetro no soportado produce error,
sin sobrescribir. Una fuente inválida no publica un objeto parcial.
L400DSPDSP devuelve DSPF/OBJID/SHA256/MANIFEST; el manifiesto contiene el modelo
y fuente compilada, independiente de posteriores ediciones del miembro.

Se probó crear/consultar/consumir con componentes reales bajo fixture aislado;
no activa un programa, terminal, writer ni impresión física. Rechazo explícito
de DDS no soportado, sin compatibilidad IBM completa. [Contrato y límites](architecture/D07CZ-format-creators.md).

## Preparación de la entrada nativa de informes

Para el glue Rust de un programa, `CatalogedPrinter::run_native(&plan, entry)`
valida primero el layout y las sumas del PRTF revisado. `entry` recibe la dirección
del puntero al contexto ABI1 C/COBOL y sólo devuelve un `PreparedReport` cuando
la producción/renderización completas tienen éxito. El caller conserva init/tidy
del lenguaje y solicita después `submit_cataloged` explícitamente; no hay envío
ni reintento automáticos. El helper `l400_prtf_record_v1` está en el runtime de
build normal; no hace falta compilar otra copia para enlazar ese runtime.

Es soporte SDK/enlace calificado bajo fixture, no configuración de un programa
instalado ni ejecución Worker/CALL. [Contrato y fronteras de desarrollo](architecture/D07DA-report-program-entry.md).

## Programas PRTF configurados desde fuente

```text
CRTPGM PGM(ORDAPP/PRINT) SRCFILE(ORDAPP/CSRC) SRCMBR(PRINT) RPTSRCFILE(ORDAPP/CONFIGSRC) RPTSRCMBR(SETUP)
CRTCBLPGM PGM(ORDAPP/CBLPRINT) SRCFILE(ORDAPP/CBLSRC) SRCMBR(PRINT) RPTSRCFILE(ORDAPP/CONFIGSRC) RPTSRCMBR(SETUP)
```

SETUP es JSON PRTFPGM1 generado/validado por `report_spool::program::Config`:
PRTF/plan capturados, símbolo productor, OUTQ y nombre. Requiere los dos parámetros
RPTSRC y acceso vigente al miembro; su versión/contenido se revalida al construir.
El productor es una función C o GnuCOBOL libre que recibe el contexto de registros
y retorna; el main lo genera el compilador. Sin módulos/includes/SQL combinados;
SQLPREFIX(*NONE) conserva el default sin activar SQL. Frontends sólo artifact-only.

El main requiere una única clave explícita como argumento del programa; no abre
otra sesión ni reintenta envíos. Revalida el PRTF del catálogo antes de llamar al
productor y conserva las autoridades OUTQ al enviar. Cambiar el PRTF compilado
requiere reconstruir la configuración/programa. Las pruebas ejecutaron funciones
productoras en proceso; main/Worker/CALL instalados siguen sin ejecutar. CMD96
requiere bootstrap normal revisado del sistema instalado; no se activó aquí.
[Configuración, ABI, pruebas y límites](architecture/D07DB-prtf-program-main.md).

### Reportes nativos RPG (PRTFPGM2, CMD97)

CRTRPGPGM admite RPTSRCFILE(LIB/SRC) y RPTSRCMBR(CONFIG) para la configuración
[PRTFPGM2](architecture/native-rpg-reports.md). Requiere SRCFMT(*FREE), PARMVAR
idéntico al orden declarado en la configuración y RESULTVAR(*NONE); no SQL,
includes ni módulos. El programa recibe primero una clave explícita de envío y
luego hasta63 parámetros tipados; los ausentes conservan INZ. Selecciona DS
calificadas al terminar el cuerpo nativo, no WRITE dinámico ni RPG general.
La definición PRTF debe conservar el contenido revisado al compilar y las
autoridades actuales se comprueban al resolver y admitir. C/COBOL conservan
PRTFPGM1. Desarrollo y fixture en proceso no certifican Worker/CALL instalado.

### Trasladar una salida pendiente (CMD98)

`CHGSPLFA SPLF(123) OUTQ(QGPL/REPORTQ)` cambia sólo la OUTQ actual de un spool
Ready/Held. Es excluyente con STATUS; F4 deja ambos sin default automático.
Conserva hold, propietario/productor, número, contenido y clave de admisión.
La cola actual exige *CHANGE del productor o *ALL para otro productor; la
destino exige *CHANGE. La salida cambia de vista OUTQ sin reenvío ni impresión.
Estados en curso/finales y parámetros de identidad/ruta Linux se rechazan.
El modo local legado no admite OUTQ; necesita el servicio autenticado.
Véanse [contrato y límites](architecture/D05DA-spool-routing.md).

### Servicio local estático C (CMD99)

`CRTSRVPGM SRVPGM(APP/COUNTER) FROMFILE(APP/PACKAGE)` crea sin reemplazo un
paquete privado producido con `c400c --srvpgm --service-descriptor descriptor.json`.
`DSPSRVPGM SRVPGM(APP/COUNTER)` muestra el contrato y sus hashes.
`L400BNDSRV SRVPGM(APP/COUNTER) CONTRACT('<digest-revisado>')` valida un plan
de enlace; no activa código. D07DP añade `CRTBNDDIR BNDDIR(APP/BIND)
ENTRY(APP/COBOL APP/RPG)`, `DSPBNDDIR` y `L400BNDSRV BNDDIR(APP/BIND)
CONTRACT('<digest-manifiesto>')` para directorios locales inmutables
`*FILE/BNDDIR`, con pins revalidados, sin búsqueda implícita ni loader.
[Paquetes COBOL/RPG y límites](architecture/D07DP-language-service-packages-bnddir.md). [Subconjunto y límites](architecture/D07DO-service-package.md).

D07DR (CMD101) permite además FROMFILE de `*FILE/SRVIMG`, binding de imagen
propia con recibo y paquete consistentes. Crea `*SRVPGM/SRVIMG`; DSPSRVPGM añade
CONSTRUCTION e IMAGE_SHA256, y BNDDIR fija su identidad y bytes. Consultar/enlazar
no aprueba procedencia, carga el ELF ni adopta un runtime. La carga local exige
revisión explícita separada; no es ejecución instalada. [Contrato](architecture/D07DR-managed-service-images.md).
