# D05C — Spool autenticado y writers sintéticos

Continuación 2026-10-11: [D05Y](D05Y-ibm-outq-ownership-rename.md) añade CHGOBJOWN directo para OUTQ sintética y rename registrado vacío con recuperación conjunta. Distingue propietario de OUTQ de actor inmutable de writer; decisiones históricas pendientes quedan supersedidas dentro de ese subset.

El servicio admite contenido UTF-8 inline mediante `L400SPOOL OUTQ(LIB/OUTQ)
KEY(clave) NAME(nombre) TEXT('contenido')`. No importa archivos del spool local,
stdout ni PRTF. `.spool/state.json` privado v1 conserva número monotónico, UID,
perfil, SessionId, job opcional, identidad durable de OUTQ, clave, contenido,
SHA256, estado y receipt. Ausencia de job interactivo no fabrica un vínculo.

Cada operación vuelve a NSS y autoridades actuales bajo read lock de catálogo,
guard kernel y journal/cancelación. Biblioteca requiere *USE. Admisión requiere
*CHANGE de OUTQ; lectura propia *USE, cambios propios *CHANGE; acceso/control de
archivo ajeno y hold/release de OUTQ requieren *ALL. Son reglas del subconjunto
Linux/400, no equivalencia con todas las autoridades IBM i. La identidad peer
no admite overrides por USER, ruta, variable de entorno o token de sesión.
Sustituir el ID de OUTQ niega acceso a archivos anteriores; listados filtran lo
no autorizado y consultas directas niegan. No reparan metadata durante lectura.

`WRKSPLF` admite OUTQ/SPLF opcionales; `DSPSPLF`, `HLDSPOOL`, `RLSSPOOL`,
`CHGSPLFA STATUS(*READY|*HELD)` y `DLTSPLF CONFIRM(*YES)` usan SPLF numérico
durable. `WRKOUTQ`, `DSPOUTQ`, `HLDOUTQ`, `RLSOUTQ` exigen OUTQ explícita.
Default de admisión READY/HELD se interpreta expresamente; SAVED u otro valor
falla. Gate de cola privado es independiente de metadata histórica local.
Readers sin estado no crean almacén. Máximo 64 filas por consulta, 65536 bytes
por payload, 4096 archivos, 1024 colas/writers y snapshot 16 MiB; sin truncado,
evicción o purge automático. La clave idempotente es por cola de admisión,
UID/perfil: retry idéntico conserva origen/estado; conflicto falla; cancelado
limpia payload y no resucita con retry. SHA/clave y receipt histórico permanecen.

Wrappers FFI con runtime configurado remiten al servicio y conservan errores
sin fallback a rutas locales. CRTOUTQ/DLTOUTQ autenticados permanecen pendientes
y fallan expresamente; la ruta local no se convierte en implementación remota.
Con runtime configurado la TUI usa SpoolView autenticada: captura números y
origen/cola/sesión/digest, reconsulta por cada opción, confirma cancelación y
vuelve a validar estado al aceptarla. F5/activación de pantalla idle revalidan;
revocación/error purga metadata, contenido y tanda. El visor cruza número, bytes
y SHA antes de mostrar. Render no hace RPC por frame; F6 filtra OUTQ. Sesiones
sin runtime conservan la vista local; fallo de runtime no elige esa ruta.

El núcleo trusted `Store` no autentica por sí mismo. Writers sólo aceptan
`Destination::Synthetic`, identificador opaco sin interpretación de ruta/red.
No hay daemon de impresión, exportación o destino real inferido. El servicio
expone ejecución acotada sólo bajo el marcador privado de fixture descrito abajo.
El caller trusted configura writer/owner explícitamente. Claim monotónico
persiste Writing y liga spool/digest/destino antes de devolver contenido;
hold de cola/archivo excluye claims. Complete exige receipt exacto y persiste
Delivered con evidencia del claim; no implica prueba externa de impresión.

Reopen convierte Running/Writing a Interrupted durable antes de devolver store.
Un intento incierto bloquea todos los writers de esa OUTQ; no se adopta/reenvía
ni ofrece requeue automático. Reconcile explícito exige receipt exacto para
Delivered, o cancela y limpia contenido sin receipt. No puede deshacer una
salida externa. El fixture offline escribe un destino create-new privado,
sincroniza y abandona sin ack; otro proceso cruza digest/claim y reconcilia sin
reescribir salida. No certifica pérdida de energía ni entrega exactamente una
vez. El servicio autenticado revalida justo antes del efecto lógico de fixture;
un worker continuo y drivers operacionales permanecen pendientes.

Almacén valida propietario/permisos privados, enlace único, no symlink, lease,
dev/inode, versión, monotonicidad, referencias, digests y receipts coherentes.
Snapshot16MiB y recibos sintéticos256KiB se validan además después de la
lectura acotada: límite+1 detecta crecimiento posterior a fstat; un byte extra
se rechaza incluso si sólo es whitespace JSON válido. No devuelve contenido
parcial ni altera el archivo ante error. La estructura/permisos/identidad siguen
validándose por sus guardas anteriores; no es autenticación nueva.
Commit atómico sincroniza archivo/directorio; error incierto en persistencia
poisoned bloquea consultas/mutaciones hasta reapertura y validación. No importa
snapshots de otro catálogo ni repara corrupción por inferencia.

F05/R11 completos conservan routing, retención, activación/reconciliación
operacional, drivers reales, consultas/exportación/impresión y UI autenticada.
Destinos reales y retención operacional requieren definición expresa. F07 PRTF,
G05/A05–A07, full/kernel/instalación e ISO final permanecen pendientes.

## Writer autenticado — dispatch sintético acotado

`L400CRTWTR OUTQ(LIB/OUTQ) WTR(nombre) DEST(etiqueta)` registra cola estable y
writer Stopped en una decisión atómica; DEST es opaco, nunca ruta/red.
`L400RUNWTR WTR(nombre)` intenta un único archivo Ready y vuelve a Stopped en
la misma decisión durable que registra Delivered/receipt. Cola/archivo retenido
no produce salida; un intento Interrupted bloquea dispatch, sin retry implícito.
`L400DSPWTR WTR(nombre)|OUTQ(LIB/OUTQ)` consulta metadata bajo *ALL vigente,
sin payload. Metadata F4 v17 describe límites y autoridades.

Crear/ejecutar/reconciliar requiere `.synthetic-spool-fixture` regular, enlace
único, dueño UID del servicio, modo privado y bytes exactos
`linux400-test-only`. No se crea por defecto ni se importa configuración real.
Control exige además UID/perfil del dueño inmutable de writer y *ALL actual de
OUTQ; otro operador *ALL puede inspeccionar pero no hereda control por conocer
su nombre/token. SessionId de configuración conserva origen; cada efecto
registra Actor de la llamada efectiva, con job/sesión real cuando existe.

El servicio conserva read lock de catálogo y mutex de spool durante el dispatch.
Después del claim durable vuelve a validar NSS, owner, ID/autoridad de OUTQ y
biblioteca, marker, guard kernel, journal/cancelación y binding de batch antes
del efecto lógico. Revocación/sustitución tras claim deja Interrupted y no
produce salida. No promete revocación instantánea por escrituras Linux externas
al contrato del servicio ni acredita full/LSM.

Destino único es `.spool/synthetic-output/<claim>.json`, privado del servicio;
el label no selecciona un path. Output v1 conserva receipt, Actor efectivo y
contenido exacto; límite 256 KiB serializado. Directorio privado/no symlink;
archivo create_new/no overwrite/no-follow 0600, fsync archivo/directorio antes
de ack durable. Fallo deja intento conservador Interrupted; error incierto de
persistencia bloquea store hasta reapertura. Un archivo previo/partial no se
sobrescribe ni se acepta como entrega por existir.

`L400RECONWTR WTR(nombre) ACTION(DELIVERED|CANCEL) CONFIRM(*YES)` exige dueño y
autoridad vigentes. DELIVERED lee proof privado regular/enlace único y cruza
versión, writer, claim, digest, destino, UID/perfil, bytes y contenido con snapshot.
No recibe receipt/Actor por parámetros. CANCEL cancela el claim/limpia payload
o detiene idle interrumpido; no borra ni deshace una salida externa. No hay
requeue automático, actor override, purge o retención operacional.

Pruebas distinguen autenticación por peers reales de fixtures trusted de caída:
revocación/sustitución entre claim y efecto se inyectan en unidad, sin endpoint
de test remoto. El fixture offline multi-proceso abandona un claim/output del
writer previamente configurado por peer real; al reabrir, el dueño autenticado
reconcilia con permisos actuales y sin reescribir. No es power-loss. UI nativa
80×24/132×27 verifica lectura, rechazo de UID ajeno, purga por revocación y
rechazo de cancelación cuando otro dispatch entrega durante la confirmación.

Administración/transferencia de ownership de writers, routing/retención/drivers
reales y calificación R11 siguen
abiertos. No se reduce F05/F07 ni se aceptan G05/A05–A07/full/kernel/ISO final.

## Supervisor continuo sintético y WRKWTR

L400STARTWTR requiere propietario UID/perfil, OUTQ *ALL vigente, marker y conexión
viva del servicio. Persiste Running antes del worker; snapshot privado conserva
peer/contexto/session/binding, sin adquirir credenciales ni ownership de QTEMP.
Repetir start en la misma sesión viva es idempotente; otra debe detener primero.
Máximo 64 workers. Cada ciclo revalida NSS, catálogo/ID de OUTQ, biblioteca,
autoridad, guard y binding; antes del efecto, después del claim durable, vuelve a
comprobar todo y stop/shutdown/poll del canal iniciador. Complete conserva Running.
Idle/cola held no escriben snapshot; libera locks y espera 100 ms entre ciclos.
El mutex de spool serializa solicitudes durante el efecto privado acotado;
poison nunca reabre automáticamente. No destino real/retención/replay.

L400ENDWTR solicita stop con dueño/autoridad actuales. Desconexión/half-close y
shutdown también detienen: fuera de claim Stopped; si llegó después de claim,
Interrupted exige reconciliación sin replay. Revocación/error/guard interrumpen.
Daemon señala stop, cierra canales y une conexiones; cada sesión une sus propios
workers antes de QTEMP. Luego el supervisor une remanentes y comprueba estado
durable, después de los joins de sesión. Reopen Running histórico→Interrupted, sin adopción/relanzamiento.
L400DSPWTR/WRKWTR añaden WORKER_SESSION/LOOP (ACTIVE/STOPPING/FINISHED), observación
viva diferente del SESSION_ID histórico de configuración; nunca una capacidad.

WRKWTR usa runtime compartido sin fallback. Opciones múltiples 1 start, 2 stop,
3 dispatch único, 5 detalle, 6 Delivered con proof y 7 cancel claim. Captura origen,
cola/destino/claim y vuelve a consultar antes de cada control y de confirmar
reconcile. Cambio/error purga metadata/tanda; F5/retorno idle revalidan; render
sin RPC. Ayuda contextual en detalle/confirmación. No transfiere ownership.

La conexión mantiene el límite de inactividad de lectura de 300 segundos de D02:
expirar una sesión idle detiene sus workers. El loop no es un daemon independiente
ni añade keepalive oculto. Errores al persistir settlement se propagan al join de
shutdown, sin reportar cierre durable exitoso ni reabrir el core; consultas del
store poisoned fallan. Una caída SIGKILL de fixture prueba reinicio conservador,
no power-loss/verificación de disco ni gates operacionales.

## Lifecycle sintético de OUTQ y configuración revisada

CRTOUTQ OUTQ(LIB/NOMBRE) TEXT(...) exige marker privado sintético, NSS/peer/binding
vigentes y *CHANGE de biblioteca real. Publica *OUTQ con owner del peer, ID nuevo
y public *EXCLUDE mediante staging, fsync y journal del catálogo. No reemplaza
objetos ni acepta owner, permisos, paths o biblioteca implícita.
DLTOUTQ OUTQ(LIB/NOMBRE) OBJID(id-revisado) CONFIRM(*YES) exige además *ALL de
OUTQ e identidad exacta, bajo exclusión de catálogo y mutex de spool. Niega toda
cola registrada durablemente, incluso sólo held, writer detenido o historial
terminal; no purga/desprende referencias. Errores/poison no reabren el store.
DLTOBJ/RNMOBJ no cambian namespace de OUTQ por fuera de este contrato. No existe
rename autenticado de OUTQ en este subconjunto.

WRKWTR F6 abre formulario Writer/OUTQ explícita/destino sintético opaco. Enter
consulta y muestra ID, confirma, vuelve a consultar y envía OBJID a L400CRTWTR;
el backend lo cruza antes de abrir storage. Configura Stopped, nunca start ni
efecto implícito. Revocación/sustitución/error cancela revisión; F12 no muta.
Owner sigue exclusivamente del peer. Metadata F4 v19 describe este contrato de
servicio; CLI local histórica no certifica autenticación ni lifecycle persistente.
Recuperación de journal conserva ID publicado e historial sin replay. Fixtures
nativos son descartables; no destinos, permisos o migraciones reales.

Continuación D05N: reconcile/dispatch bloqueados mientras haya supervisor o
join pendiente; start idempotente exige estado durable Running coherente.
Shutdown conserva STOPPING/sesión hasta join y persiste Interrupted ante
Running residual, incluso por sesión. Fault injections y evidencia en resume.
No destinos reales, TTL ni G05 aceptado.
