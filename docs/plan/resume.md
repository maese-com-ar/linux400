# Punto de reanudación

Revisión: 2026-10-10. Objetivo vigente: completar todo el plan, agrupar la implementación para reducir construcciones, ejecutar formato, Clippy y pruebas con cobertura, producir la ISO final y entregar documentación concisa.




## Compilador entrega ELF; publicación autenticada del servicio — 2026-10-10

Partida ba2334e0424f5e18cb9ff005cf5dea43d75c250e, PR17 OPEN draft→main,
una WIP y cuatro ramas remotas verificadas; único worktree, sin trabajo
concurrente. CI38031548156 terminó failure: Tests+smoke y live default TCG
success. En opt-in PG, initdb terminó, PostgreSQL18.6 abrió el socket privado,
CREATE DATABASE y runtime arrancaron. CRTPGM generó ELF pero falló al catalogar
su archivo temporal con Permission denied. No alcanzó SBMJOB; la causa exacta
del EACCES de metadata no fue medida y no se atribuye a un dispositivo concreto.

D07 ya asigna metadata/journal/publicación final al daemon autenticado.
El worker ahora solicita L400_TOOLCHAIN_ARTIFACT_ONLY=1; C/CL/COBOL entregan
ELF sin catalogación temporal redundante. Sin flag, o con otro valor, conservan
catalogación estricta y errores. El flag no acredita identidad ni autoridades;
el servicio valida ELF y publica sus propios atributos después de autorización.
Se conservan UID no-root, grupos vacíos, NNP, cierre de FD, límites, fsync y
no-overwrite de COBOL. No cambios de dispositivos, credenciales ni permisos.

Cierre: fmt, Clippy estricto frozen de seis paquetes y707 tests/32 suites
aprobados, cero fallos/ignorados. Nuevo unit test del flag y fixture de entorno
ampliado. 36 verificaciones con compilación/ejecución C/CL/COBOL real en modos
standalone default, artifact-only y valor inválido;24 de CRTPGM autenticado
real incluyendo identidad final, reemplazo, integridad, recuperación y PDM/SEU.
Docker offline con imagen cacheada verifica aislamientos reales del worker y
CALL; el host nativo no certifica descenso root→nobody con compilador real:
la combinación se comprueba en ISO CI. Sin medición nueva de cobertura/full.

Evidencia: output/validation/cloud-compiler-artifact-boundary-20261010.
GnuCOBOL3.2 se extrajo del cache de paquetes existente en directorio de usuario,
sin instalación del host ni descarga. Se quitaron21 binarios de ejemplos
obsoletos regenerables (manifest conservado), preservando fuentes, evidencia,
bundles y binarios estables. Primer build pidió un ejemplo en paquete incorrecto;
log conservado y selección corregida, build posterior aprobado. Se agruparon
cambios antes de validar; ninguna prueba deshabilitada ni resultado ocultado.

La pausa temporal por cuota Actions se respetó. El padre verificó luego
presupuesto $0/Stop usage activo sin cambios y autorizó retomar un push normal
y CI exacta, sin reruns duplicados. Se publica sólo en la WIP de PR17; resultado
terminal por SHA y recuperación independiente se entregan con el bundle
/workspace/linux400-cloud-compiler-artifact-boundary-20261010.bundle.
No se presume ISO+PG verde hasta recibo terminal. Si la cuota bloquea, conservar
bundle y evidencia; no modificar gasto/permisos ni eludir respuestas403.

Sigue abierto el objetivo maestro F05–F13 y decisiones D05H, escape real,
retención y calificación operacional. No gates full/kernel/instalación/G05,
merge, promoción, tag, release ni deploy aceptados por estas pruebas.

## Patch null autorizado y reanudación ISO/PostgreSQL — 2026-10-10

Andrés autorizó explícitamente el2026-10-10T06:29:14.779407Z el cambio
/dev/null0660→0666 únicamente en la máquina virtual efímera de prueba.
Se aplica exactamente el patch revisado0903958fc5b96dea334bae93b3f7d9a0e45b7f5c9f221beae12e42a4bf0edecf,
sin modificarlo ni ampliar su alcance. La afirmación de autorización pendiente
en checkpoints anteriores queda superada sólo para este dispositivo/contexto.

prepare_demo_null valida antes de abrir:UID0 existente, live explícito,
l400.demo=postgres y perfil dev/degraded. Abre sólo /dev/null con NOFOLLOW,
CLOEXEC/NONBLOCK, verifica mediante fstat carácter major1/minor3 root:root;
0666 existente no cambia, únicamente0660 admite fchmod0666, otro modo/tipo/dueño
falla. Cierra el fd incluso al fallar. Se ejecuta antes de configurar PG.
No cambios en host/Oracle, mdev general, installed/full, otras rutas, cuentas,
credenciales/red, privilegios de CALL, autoridades ni límites. El docstring
"PROPOSAL ONLY" queda literal por aplicar exactamente el patch revisado;
su autorización y condición efectiva son las indicadas aquí.

Pruebas locales:19 demo Python (6 nuevas de dispositivo/errores/orden),4 del
protocolo boot, py_compile,fmt,Clippy frozen y706 Rust/30 suites aprobadas;
cero fallos/ignorados. Fuentes Rust inalteradas, artefactos nativos reutilizados;
sin construcción Rust innecesaria. Tests del dispositivo mockean syscalls:
no cambian /dev/null del cloud ni certifican boot. Cloud sin QEMU; la prueba
real ISO SBMJOB→CALL autorizado no-root/NNP→PG aislado→WRKACTJOB/WRKJOB/log/valor42
se retoma mediante el workflow existente offline TCG y su sonda sin cambios.
Hasta su resultado terminal no se presume demo verde ni gates aceptados.

Partida2e49b4762952e704da2ef7925522b7b5ab93361c, único worktree/WIP, PR17 OPEN
draft hacia main y4refs remotas verificados. Lecturas actuales GitHub funcionan
como acpaysa; no401 observado en ellas ni cambios de credenciales. El push se
verifica realmente y la CI se sigue por SHA exacto. Evidencia en
output/validation/cloud-live-null-authorized-20261010, recibo terminal en la
entrega sin nuevo commit documental; bundle recuperable en
/workspace/linux400-cloud-live-null-authorized-20261010.bundle (clone con
-b wip/cloud-f05-writers-2026-10-08 a directorio nuevo,fsck y hashes).

La metadata/sonda de CI conserva la primera causa si surge otro fallo después
de initdb; no se debilitan pruebas, se reenvían jobs ni alteran más permisos.
Modo inicial real del guest no había sido observado en CI anteriores:0660
no se declara medido a partir de EACCES. El guard verifica sus precondiciones
al ejecutarse; resultados reales y límites se informan con el recibo exacto.
Conservar objetivo maestro completo F05–F13, decisiones D05H y pendientes;
no certificación full/kernel/instalación/gates, merge/promoción/tag/release/deploy.

## Capacidad retenida y próximo contrato de mensajes — 2026-10-10

Partida publicada9293fa7ed84097faf2a5cd4d37771cbca1ba3c04, PR17 OPEN draft
hacia main; cuatro refs remotas y una WIP, sin trabajo concurrente ni cambios
de configuración. CI anterior38023063907 terminal failure: Tests+smoke y live
default TCG Sign On/menú success; demo PostgreSQL falla por /dev/null EACCES
al inicializar. Propuesta patch0903958fc5b96dea334bae93b3f7d9a0e45b7f5c9f221beae12e42a4bf0edecf
intacta y sin aplicar; modo del dispositivo no observado. DemoISO+PG sigue
siendo objetivo prioritario pendiente de esa aprobación específica.

D05B/D05F definen historial no consumidor, límites y retries; sustitución,
RCVMSG/ACK y retención operacional no tienen contrato suficiente. Se entrega
[propuesta breve D05H](../architecture/D05H-message-next-contract.md): elegir
primero *CHAR UTF-8 explícito o compatibilidad binaria MSGDTA; definir formato,
aridad, límites y argumentos durables antes de implementación. Consumo/ACK y
retención necesitan decidir historial versus eliminación y horizonte de dedup,
referencias waits y reloj/eligibilidad. No se adopta ni implementa la propuesta.
No se consulta nuevamente ni se elude el403 de IBM; fuentes internas accesibles.

Componente independiente:3 unit tests nuevos verifican el contrato vigente de
saturación, historial mixto/respuestas/procedencia y retry tras reopen; límite
4096 globales con reply/retry y espacio en bytes; JSON expandido mayor a16MiB
rechazado antes del writer, sin poison ni pérdida de secuencia. Sonda nueva
--retained-capacity llega a64 mensajes con identidades reales del fixture,
comprueba lectura no consumidora, reply/retry al límite de cantidad, revocación
actual y recuperación íntegra/byte-idéntica. No hay cambios de comportamiento
productivo, endpoints, esquema3, protocolo1, metadata36 ni autoridades reales.
Respuesta puede fallar si sus bytes exceden límite; no respuesta ilimitada.
Cierre local:fmt/Clippy/build frozen aprobados;706 tests en30 suites, cero
fallos/ignorados. Sonda offline:156 verificaciones aprobadas con CL, MSGF,
MONMSG y capacidad retenida; QSYSOPR byte-idéntico. Sin medición nueva de
cobertura, power-loss ni calificación operacional/kernel/full. Fuentes y
pruebas cerradas en un bloque; no pruebas deshabilitadas ni fallos maquillados.

Código de pruebas, sonda, propuesta y checkpoint se agrupan en un único commit.
Evidencia:output/validation/cloud-message-retained-capacity-20261010; recibo
remoto/CI terminal por SHA exacto en la entrega y allí, sin asumir resultado.
Bundle completo:/workspace/linux400-cloud-message-retained-capacity-20261010.bundle;
recuperación mediante clone -b wip/cloud-f05-writers-2026-10-08 a directorio nuevo,
fsck y hashes. Evidencia y checksums se entregan junto al bundle. No nuevo
commit documental para forzar otra CI del mismo bloque.

Pendientes: decisión de D05H, escape real por destino/nivel/propagación/ACK,
sustitución/traducción, recepción, retención/lifecycle y todo alcance F05–F13.
No gates A06/G05/full/instalación aceptados ni producción, merge, promoción,
tag/release/deploy. Los *PGM CL existentes necesitan recompilar para incorporar
D05G; este bloque de pruebas no cambia el lowering ni su ABI.

## Bloque MONMSG/CPF exacto — 2026-10-10

Desde el checkpoint remoto c3aa25c4b9ee5f2a689eb2b019fe43e6d578a814,
se corrige un prerrequisito real de F05/F03: MSGID alfanumérico o inválido ya
no se convierte en cero y captura genéricamente otro error. CL C compara el
CPF completo; CPF0000 conserva el genérico explícito. Validación recursiva
rechaza filtros inválidos/no CPF antes de compilar. Estado completo efímero
por thread, clear de ambos estados, ABI numérico compatible y nueva función
C de comparación. LLVM rechaza MONMSG; no se acredita lowering LLVM.
[Contrato y límites D05G](../architecture/D05G-cpf-monitors.md).

Formato, Clippy estricto y build frozen aprobados. All-targets de l400/clc/
os400-tui/l400-ebpf-common:703 pruebas,30 suites,cero fallos/ignorados. Incluye
3 unit tests nuevos de identidad exacta, filtros negativos, aislamiento por
thread/FFI y validación del compilador, sin retirar ni deshabilitar pruebas.
Sonda nativa offline: 128 verificaciones aprobadas, con CL compilado,
UID1001/L400_USER falsificado, catálogo privado, autoridad actual/revocación
y reinicio. Filtro exacto captura/resume; filtro incorrecto conserva fallo
y detiene flujo, incluso tras revocación y reopen. Persistencia y procedencia
MSGF/replies anteriores y QSYSOPR byte-identical siguen verificadas.
La primera ejecución Clippy señaló literal C manual de una prueba de UTF-8
inválido; se corrigió con literal C sin relajar el lint. Logs iniciales y
finales preservados. Sin medición nueva de cobertura ni aceptación full.

Código, tests y checkpoint se agrupan en un único commit. Evidencia local en
output/validation/cloud-monmsg-cpf-20261010; el recibo de publicación y CI
terminal por SHA exacto se guarda allí y se informa en la entrega, sin
presuponer resultado antes de ejecutarla. Remoto verificado: cuatro ramas,
PR17 OPEN draft hacia main, una WIP, actor acpaysa; sin cambiar identidad,
fetch, permisos o credenciales. Bundle completo recuperable en
/workspace/linux400-cloud-monmsg-cpf-20261010.bundle; clonar con
-b wip/cloud-f05-writers-2026-10-08 a un directorio nuevo y verificar fsck y
checksums de fuentes. Evidencia/SHA256SUMS se entregan junto al bundle.

Escape real sigue bloqueado por contrato de destino/nivel de llamada,
propagación/consumo/ACK y ámbito/precedencia de monitores no definidos en
D05B/D05F. La consulta oficial IBM MONMSG devolvió HTTP403; no se eludió ni
se usó como prueba de semántica. Se corrigió el subconjunto documentado del
proyecto, sin añadir *ESCAPE. Sustitución/traducción, recepción/ACK, retención,
lifecycle y todo F05–F13 permanecen abiertos. Schema3/protocolo1/metadata36
permanecen; MSGF admite únicamente INQ/INFO/DIAG. No se persiste ni relanza
un monitor tras reinicio. Ningún gate G05/A06/full aceptado. La propuesta
/dev/null continúa sin aplicar: no hay aprobación de ese cambio.

## Cierre publicado de MSGF — 2026-10-10

Catálogo2cd86e2 y envío/procedencia b332b4fffeb749e8b02606d91c848ca3ec91280c
publicados por push ordinario como acpaysa en la única WIP de PR17 OPEN draft
hacia main; cuatro ramas remotas, sin promoción/merge/tag/deploy. CI exactas
38019640564 y38020429062 ambas terminal failure. Tests+smoke success y live
default TCG Sign On/menú success en ambos SHA; demo PostgreSQL falla antes de
Sign On por initdb/postgres sin acceso a /dev/null. No demo verde ni gates
full/operacionales aceptados. Metadata/anotaciones terminales preservan primera
causa; no descarga por rutas alternativas ni ajuste de permisos.

Sourceb332b4f: fmt/Clippy/build frozen pasan,700 unit/integration tests de las
cuatro packages/all-targets (cero fallos/ignorados,30 suites),121checks nativos
con CL real, autoridades/revocación y procedencia persistida tras restart.
Estos resultados cubren el subconjunto D05F; no todo el workspace, líneas de
cobertura, instalación, full o aceptación operacional. Counts previos y fallos
pre-cierre siguen conservados. Schema3/protocolo1/metadata36; fuentes Rust y
sonda no cambian en este checkpoint, por lo que se reutilizan artefactos y
verificaciones locales. CI del checkpoint documental se sigue separadamente
por SHA exacto, con recibo final en la entrega; no se presume resultado.

GitHub confirma b332b4f en PR17. Cache local de remote-tracking no contiene
esta WIP; la verificación usa ls-remote/PR y ancestro real, sin cambiar fetch,
credenciales/proxy ni seguridad. No queda commit fuente sólo local. Bundles
completos y evidencia en /workspace/linux400-cloud-msgf-send-20261010.bundle
(sourceb332b4f), linux400-cloud-msgf-send-checkpoint-20261010.bundle
(checkpoint), linux400-cloud-msgf-send-evidence-20261010.tar.gz y checksums.
Recuperación independiente de source: git clone -b wip/cloud-f05-writers-2026-10-08
<bundle> <directorio-nuevo>; fsck pasa y11fuentes del bloque coinciden en SHA256.
El checkpoint se recupera y compara igualmente antes de la entrega.

Pendientes: vista operacional de procedencia, sustitución/traducción, escape
con MONMSG, recepción/ACK, retención y lifecycle MSGF, y todos los restantes
requisitos/gates del plan F05–F13. Demo guest depende de aprobación específica
/dev/null, patch0903958fc5b96dea334bae93b3f7d9a0e45b7f5c9f221beae12e42a4bf0edecf
sin aplicar. Sujeto/ámbito son el dispositivo null efímero del live opt-in,
no host/installed/full. No se alteran permisos o identidades para ocultar fallo.

## F05 independiente: envío MSGF y procedencia durable — 2026-10-10

Publicación autorizada del catálogo2cd86e2dc6561b2c0184cf130cd68f0cf6a2cfc2
por push ordinario como acpaysa, mismo PR17 OPEN draft/main y cuatro ramas.
CI38019640564 terminal failure: Tests+smoke success, live default TCG Sign On
+menú success; demo PostgreSQL falla antes de Sign On por initdb/postgres sin
acceso a /dev/null. Anotaciones/metadata preservadas en
output/validation/cloud-msgf-catalog-20261010. No403 ni cambio de credenciales,
proxy, red o permisos. Publicación confirma este push, no acceso permanente.
La nota inferior sobre entrega local quedó superada por este push verificado.

Bloque dependiente: SNDPGMMSG TOMSGQ/KEY admite MSGF/MSGID como alternativa
exclusiva a MSG/MSGTYPE. La cola y el catálogo se autorizan bajo el mismo lock
con una sola identidad NSS vigente; cada retry consulta y autoriza nuevamente
la definición. Tipo/texto se copian al mensaje. Store schema3 guarda Inline
o Definition(file_id, message_id); requiere kind/source explícitos. Migración
1/2 conserva número, secuencia, tipo, texto, reply y contexto, marca Inline
sin inventar procedencia. ID de MSGF debe ser hexadecimal32, sin fallbackFS.
Retry compara source además de tipo/texto/perfil: un reemplazo o forma literal
no adopta historia aunque coincida el body. KEYVAR CL C recibe número; faltantes,
mezcla o malformados dan CPF0006 sin fallback. Metadata36/protocolo1; tablas
previas de7 columnas y NUMBER/STATE permanecen. Contrato actualizado D05F.

Cierre local: fmt, Clippy estricto all-targets y build frozen agrupado pasan.
700 tests l400/clc/os400-tui/common, cero fallos/ignorados,30 suites; cuatro
nuevos sobre696 del catálogo: migración/source estricto, persistencia/retry
frente a reemplazo, autoridad/revocación/reopen y forma CL. La sonda offline
--message-files --msgf-send --program-probes pasa121checks en contenedor nuevo
con peers reales0/1001/65534, CL compilado, inquiry/reply, retry/revocación MSGF
y MSGQ, source durable y job original tras restart, QSYSOPR byte-idéntico.
No datos reales, migración productiva ni calificación kernel/guest/full.
Primeros Clippy fallaron por manual_range_patterns y comparación de Vec de
referencias con Vec de valores en dos tests nuevos; corregidos antes de test.
Logs conservados, sin deshabilitar ni relajar assertions.

Recibos de source/CI y límites en output/validation/cloud-msgf-send-20261010.
Fuente se publica en la misma WIP con CI exacta hasta estado terminal; el recibo
terminal y SHA se entregan junto al bundle, sin presumir éxito ni aceptar gates.
No merge/tag/release/deploy/promoción. Snapshot3 no tiene downgrade automático
hacia2; Source histórico no requiere reabrir MSGF para leer/responder por cola
actual autorizada. Sigue pendiente una vista operacional de procedencia.
Sustitución/traducción, escape/MONMSG, recepción/ACK, retención/lifecycle MSGF y
objetivo maestro F05–F13 siguen abiertos. /dev/null0903958fc5b96dea334bae93b3f7d9a0e45b7f5c9f221beae12e42a4bf0edecf
continúa sin aplicar; sólo git apply --check. No se certifica demo PostgreSQL.

## F05 independiente: catálogo estático MSGF — 2026-10-10

Partida real verificada:38d6c0288d699acf788f6bdc33eee4dd95330bcf, única worktree
wip/cloud-f05-writers-2026-10-08; PR17 OPEN draft/main y cuatro ramas remotas.
PR16/SHA64ebd91 pertenecen a la partida histórica ya superada. Actor de lectura
GitHub acpaysa; no nueva prueba de escritura ni cambios de credenciales/red.
.agents/skills no existe en este checkout; workflows disponibles contienen
rutas locales históricas, que no se usaron. Sólo se operó en cloud /workspace.

Bloque: CRTMSGF crea objeto privado *MSGF; ADDMSGD añade definición inmutable
*INQ/*INFO/*DIAG; DSPMSGD consulta un ID o todas las definiciones con autoridad
actual. Biblioteca CHANGE para crear; USE y objeto CHANGE/USE para añadir/leer.
Payload version1, MSGID AAA0000, hasta16 entradas/2000 bytes JSON codificados,
texto UTF-8 literal1..1024 bytes; rechaza truncamiento, duplicados y corrupción.
Journal de creación/atributos, PUBLIC EXCLUDE, archivo600, ID preservado; aliases
simbólicos/hardlinks y colisiones se rechazan. Bootstrap toma las tres CMD de
metadata35; tipo común añadido al final preserva índices. Comparte prefijo
kernel *MSG con MSGQ, sin nueva calificación kernel/full. No crea QCPFMSG ni
modifica QSYSOPR. Inventario/save-restore/límites documentados en D05F.

Cierre final: fmt y Clippy estricto all-targets l400/clc/os400-tui/common pasan;
tests frozen serial696, cero fallos/ignorados,30 suites. Conteo: selección
anterior687 +5 unit tests MSGF +4 common incluidos esta vez=696; no confundir
con696 histórico de otra selección. Build agrupado de runtime/session/bootstrap
y message_fixture pasa. Sonda nativa --message-files82checks pasa en contenedor
nuevo descartable sin red: peers0/1001/65534, grants/revocación/negativas, datos
e ID estables tras restart y QSYSOPR byte-idéntico. No son datos reales ni una
migración de autoridades. Evidencia en output/validation/cloud-msgf-catalog-20261010.

Fallo inicial nativo conservado: seis checks pasaron antes de KeyError tables;
l400-session --json no solicitaba formato estructurado y DSPMSGD textual sólo
emitía título. Corrección: salida textual contiene tabla; nueva opción explícita
--structured solicita tablas, independiente de --json y sin cambiar su default.
Sonda final comprueba ambos modos. Se repitieron Clippy/tests/build después del
cambio Rust; logs anteriores se conservan. No se deshabilitaron tests ni se
relajaron assertions. La sonda final es un fixture nuevo, no replay del fallido.

Fuente y checkpoint quedan en commit local WIP listo para revisión/publicación
por el padre, como exige esta delegación antes de nueva publicación remota.
No push ni nuevo CI; remoto continúa38d6c02. Bundle completo y evidencia aparte
linux400-cloud-msgf-catalog-20261010.bundle y
linux400-cloud-msgf-catalog-evidence-20261010.tar.gz en /workspace; recuperación
soportada con git clone -b wip/cloud-f05-writers-2026-10-08 <bundle> <directorio>,
verificación fsck y hashes de fuentes. La referencia exacta se entrega al padre.

Siguiente bloque dependiente: envío de definición mediante MSGF/MSGID, autoridad
vigente simultánea sobre catálogo y cola, procedencia durable ligada al ID del
objeto y definición, retry sin adoptar reemplazos y migración explícita del
store de mensajes. SNDPGMMSG actual sigue literal; aún no admite MSGF/MSGID.
Sustitución/traducción, escape/MONMSG, recepción/ACK, retención y lifecycle
MSGF siguen abiertos. Objetivo F05–F13/gates íntegro. No se certifica restore
consistente, installed, full ni demo PostgreSQL guest. Propuesta /dev/null
0903958fc5b96dea334bae93b3f7d9a0e45b7f5c9f221beae12e42a4bf0edecf sigue sin aplicar;
únicamente git apply --check pasa. Su ajuste específico sigue pendiente del
padre/usuario; no cambios de permisos para resolver el bloqueo.

## F05 independiente: información y diagnóstico autenticados — 2026-10-10

Checkpoint4ef3f0d publicado en la misma WIP/PR17 draft por push ordinario como
acpaysa. CI38014092609 terminal failure: tests/smoke y live default TCG pasan;
demo vuelve a fallar por initdb/postgres sin acceso a /dev/null. Anotaciones
preservadas; patch pendiente sigue sin aplicar, sin cambios de permisos.

Se avanzó en el requisito explícito F05 de mensajes informativos/diagnósticos:
SNDPGMMSG con TOMSGQ/KEY/MSGTYPE explícitos admite *INFO y *DIAG además de *INQ,
con las mismas autoridades OBJOPR+ADD. DSPMSG conserva columnas y muestra INFO
o DIAGNOSTIC, sin consumo. SNDRPY y L400WAITMSG rechazan esos registros; retry
con otro tipo es conflicto. Schema2 exige kind explícito, sin convertir datos
corruptos en inquiries; migración1 conserva números/contexto/texto/reply/secuencia.
La lectura mantiene rechazo de campos duplicados/desconocidos y límites previos.
CL C con TOMSGQ explícita usa servicio sin fallback; *INFO simple sigue local.
Consola admite ambos estados y sólo permite reply a PENDING. Metadata34/protocolo1.
MSGF, escape, recepción/ACK, retención, operación y todos los gates siguen abiertos.

Cierre: fmt, Clippy l400/clc/os400-tui all-targets y build frozen agrupado pasan.
687 pruebas de esas tres packages/all-targets, cero fallos/ignorados,29 suites;
90 checks nativos con --program-probes --operator-ui en contenedor descartable
sin red y peers1001/65534/0 pasan: CL INFO real, ambos tipos/retry/rechazos,
revocación, UI y restart con origen preservado. QSYSOPR conserva su fingerprint.
No es evidencia guest/full ni migración de autoridades reales. Recibos en
output/validation/cloud-typed-messages-20261010, con fuentes y límites.

Conteos reconciliados por logs:696 anteriores eran workspace sin eBPF; selección
posterior l400/clc/os400-tui omite18 pruebas (common4, loader12+integración2),
y seis packages/siete suites adicionales, las otras con cero tests. Tres tests
de concurrencia añadidos producen696-18+3=681. Este bloque añade seis:687.
La diferencia es selección/versión de fuentes, no eliminación de tests ni prueba
de regresión o cobertura total. Initial686 anterior al endurecimiento se conserva.

Fallos de cierre conservados: reopen legacy recibió WouldBlock bajo forks ajenos;
solo pasó1/1 y se aplicó el helper existente que exige una ejecución exacta del
test en child, manteniendo todas sus aserciones y el resto paralelo. PTF perdió
un manifiesto porque cinco fixtures borraban /tmp/l400_ptf_test compartido;
ahora cada uno retiene TempDir propio. Sólo cambia ese harness, no PTF runtime
ni las limitaciones de sus tests históricos. También se corrigió antes de
publicar la inferencia de kind ausente en schema2 con prueba de corrupción.

## Revisión independiente F05: concurrencia y espera — 2026-10-10

Tres pruebas nuevas cubren el contrato existente: cancelación DTAQ compartida
entre threads mientras la respuesta sigue pendiente; timeout sin reservar el
siguiente mensaje; y controles Hold/Cancel de cursor que compiten con el mismo
token, con exactamente un ganador. El cursor se reabre desde disco: el token
anterior permanece inválido, los miembros conservan su estado y no se materializan
nuevas ocurrencias. No se agregan features ni se modifica el runtime; OBJID sigue
restringido a WAIT(0), consumo/ACK incierto no adquiere garantía exactly-once.

La primera ejecución de biblioteca pasó391 pruebas. La comprobación conjunta
posterior agotó disco durante compilación de consola (os error28, no fallo de
assertions). Se conservó el log y se eliminó sólo target/debug/incremental,
caché regenerable de1.4GiB. La repetición volvió a agotar disco; se retiraron
2165 objetos/archivos estáticos de caché y luego84 ejecutables con hash de
target/debug/deps (manifiestos conservados). El intento serial intermedio falló
al enlazar inquiry_store_probe con Bus error y disco lleno. No se retiraron
fuentes, bundles, evidencia ni ejecutables nativos de uso. Verificación
final: cargo fmt --all --check y Clippy l400 --all-targets pasan; cargo test
-j1 -p l400 -p clc -p os400-tui --all-targets pasa681 pruebas, cero fallos e
ignorados,29 suites. Las tres nuevas pasan en ese cierre. Recibos completos y
manifiestos de limpieza en output/validation/cloud-f05-concurrency-review-20261010.
Fuente6167ada64e4311827c1c89640e2119b0bb8e47c1 publicada por push ordinario
como acpaysa; GitHub confirma el mismo HEAD en PR17 OPEN draft/main. Cuatro
ramas remotas; main/develop/testing conservan sus tips. Escritura de este push
confirmada sin cambiar credenciales/proxy/permisos; no garantiza acceso futuro.
CI38013166058 terminal failure del SHA exacto: Tests+smoke success, BuildISO
failure. Arranque default TCG observa Sign On/menú (success); demo PostgreSQL
detecta primera causa: initdb/postgres no puede abrir/crear /dev/null, falla
post-bootstrap y sale1 antes de Sign On. Anotaciones/metadata conservadas;
no se descargaron logs por rutas alternativas ni se reintentaron efectos.
Este checkpoint de resultado queda en commit local; fuente publicada no cambia.
No se acepta gate full ni demo PostgreSQL guest: sigue pendiente aprobación
específica del patch /dev/null0903958fc5b96dea334bae93b3f7d9a0e45b7f5c9f221beae12e42a4bf0edecf,
que continúa sin aplicar. Los fallos CI anteriores se conservan más abajo.

## Diagnóstico GitHub por ruta soportada, sólo lectura — 2026-10-10

Tras401 del checkpoint b6ed0d8, la misma petición gh run view38009629495
funcionó por proxy configurado, sin auth login, cambios de token/proxy ni otra
ruta. Git ls-remote respondió cuatro ramas y WIP adf9d67. API identifica acpaysa
(User), repo privado andrescastiglia/linux400 con pull=true/push=true,
admin=false/maintain=false. Son respuestas de lectura autenticada y permisos
anunciados: no se ejecutó push/dry-run ni se acredita escritura actual/permanente.
401 no reproducido; no se determina si causa fue proxy, credencial o servidor.
No se leyó/imprimió/copió valor, prefijo o hash de token; sólo presencia de GH_TOKEN.

CI1dede63/38009629495 ahora terminal failure (Tests+smoke success, BuildISO/demo
failure por ausencia de Sign On); PR17 continúa OPEN draft hacia main. Receipts
secret-free en output/validation/cloud-github-read-diagnosis-20261010. No modifica
el fallo confirmado adf9d67: initdb no puede abrir /dev/null como postgres.
Padre ya solicitó autorización concreta a Andrés; patch0903958fc5b96dea334bae93b3f7d9a0e45b7f5c9f221beae12e42a4bf0edecf
sigue sin aplicar, git apply --check pasa y fuente/runtime no cambian.

Trabajo independiente permitido por F05/R05–R06: ampliar evidencia/pruebas de
admisión concurrente, materialización acotada y recovery conservador de cursores,
con revocación/reemplazo/NSS y sin replay de Interrupted; revisar contrato/pruebas
de espera/cancelación DTAQ en servicio con fixtures sintéticos no-root. OBJID
actual sólo acepta WAIT0: ampliarlo requiere revalidación mientras espera, no
retirar el rechazo. FIFO consume, ACK incierto nunca se reenvía. No nueva feature
iniciada: se conserva prioridad del recorrido guest hasta respuesta del padre.
Destinos/retención de writer, nuevos tipos/Unicode DTAARA, CALL>30s, cgroups/full
y instalación/reboot necesitan sus contratos/entornos; no inventarlos ni usar
este análisis como aceptación de gates. Rust/artefactos iguales no se recompilan.
Checkpoint previo y bundles conservados; actualización documental local solamente.

## Bloqueo parcial confirmado de demo guest — 2026-10-10

Fuente publicada adf9d6760b1626f021bdcce9d6ffd36c151f9eb8, PR17 draft/main,
cuatro ramas sin promoción. CI38010042737 terminó failure: Tests+smoke pasan,
BuildISO construye/publica artifact y observa Sign On/menú live default reales;
demo detecta primera causa y falla antes de Sign On. initdb corre como postgres
(cuenta de paquete bloqueada, no root) y sus shells no pueden abrir /dev/null:
Permission denied. No PostgreSQL guest ni C/SBMJOB/WRKACTJOB/valor42 certificados.
El modo exacto del dispositivo no fue impreso; 0660 es expectativa del mdev
sin reglas, no un stat observado. No cambiar runtime/CALL a root para ocultarlo.

Cierre local:13 unit Python pasan,4parserANSI/2PTY pasan, sintaxis C con
-Wall/-Wextra/-Werror pasa, ejecutable real Sign On y fmt/Clippy pasan; Rust696
se reutiliza al no cambiar sus fuentes. Native cloud46checks/10.411s y consola
80/132 siguen separados del guest. e028ec2/38008407910 y ef05462/38009380684
terminaron failure en demo (default/tests pass); primera causa se perdía en
FileExistsError/pgdata. Sus annotations y el primer error adf9d67 se conservan.
1dede63/38009629495 debe registrarse por estado terminal, sin presumir resultado.

La delegación exige reportar antes de una decisión de seguridad fuera del diseño
y no alterar seguridad/permisos. Se prepara propuesta NO APLICADA:
output/validation/cloud-live-postgres-20261010/proposal/demo-null-policy.patch.
Valida modo live opt-in/dev-degraded/UID0 y sólo dispositivo character root:root
major1/minor3 abierto NOFOLLOW: permitiría null0660→0666 en devtmpfs efímero
del guest, no host/installed/full ni otros dispositivos; modo inesperado falla.
No cambia identidad, autoridades, CALL30s, cuentas, contraseñas o red. Cuatro
tests offline de propuesta con syscalls mock y git apply --check pasan; no son
chmod real ni aceptación del guest. Padre debe confirmar alcance/autorización
del ajuste antes de aplicar. Si se autoriza, integrar tests, nueva VM limpia y
probar todo el recorrido; no reusar fixture failed ni reenviar SBMJOB incierto.

Después de guardar CI/annotations terminales de adf9d67, una consulta de
38009629495 devolvió HTTP401 Bad credentials. No se hizo auth login, refresh,
cambio de credenciales ni lectura por otra vía. Último push exitoso permanece
adf9d67; estado terminal de1dede63 no confirmado. Padre debe restablecer la
autorización GitHub del entorno cloud Linux400 para nuevas consultas/pushes.
El error es actual de Linux400, distinto del bloqueo RENT descartado.

Progreso y propuesta se conservan en commit/bundle locales; no nueva publicación
documental mientras el padre decide. Publicación funcionó hasta adf9d67; luego401 bloquea acceso actual.
No es el bloqueo RENT. Scope maestro F05–F13 intacto; instalación/reboot/full y
gates pendientes. Evidencia metadata/annotations en carpeta anterior; no descargas
ni rutas alternativas ante Forbidden histórico. Recuperar bundle con git clone.

## Demo PostgreSQL dentro del live — bloque en verificación 2026-10-10

Se agrega entrada GRUB explícita Live PostgreSQL demo (hotkey d); live default
se conserva. Fixture efímero compartido por consolas en /run/l400-live-demo:
PostgreSQL18 sin TCP, socket0700, administrador peer QSECOFR UID0 existente,
roles por job SCRAM del runtime; no contraseñas operativas nuevas. Rechaza
installed/install/rescue, falta de opt-in y profile full. No cambia cuentas
operativas ni servicios persistentes. Runtime autenticado y toolchain se
configuran sólo para esa sesión; sintéticos QGPL/BATCHDB y BATCHPG/C se preparan
por endpoints autorizados, sin shell arbitrario. CALL30s permanece intacto.

Prueba nueva QEMU TCG de ISO selecciona demo por GRUB, autentica con el default
público existente, envía SBMJOB CALL, observa WRKACTJOB/ACTIVE, job log nativo
PostgreSQL y DSPPFM valor42. En este checkpoint todavía debe ejecutarse CI;
no declarar éxito del recorrido antes de evidencia terminal del SHA publicado.
Trece unit tests Python cubren modo/perfil/identidad, framing, desconexión,
respuesta sobredimensionada/error sin replay, revisión source y entorno privado.
Revisión de arranque frío agrega pg_isready acotado antes de CREATE DATABASE,
subprocesos de preparación con timeout y F5 para consultar ACTIVE/Completed real;
no cambia presupuestos ni presupone finalización por una espera fija. Framing
verifica versión1/1MiB y frames vacíos sin replay. Local pasan13 unit nuevos,
4parserANSI,2PTY y ejecutable real Sign On; fmt/Clippy reutilizan Rust696.
Fuente inicial e028ec2 publicada; CI38008407910 confirmó Tests+smoke y arranque
live default Sign On/menú. Demo guest aún en curso; conservar resultado terminal
y verificar también el SHA de esta corrección antes de cerrar el recorrido.
Fuentes Rust iguales: reutilizar artefactos y evidencia696; fmt/Clippy pertinentes.
CI inicial e028ec2/38008407910 terminó failure en demo Sign On, mientras
Tests+smoke y live default pasaron. La annotation preservada sólo conserva
FileExistsError/pgdata de los relanzamientos, no confirma primera causa. Se agrega
marca failed privada con primer log redacted, sin reinicialización/replay; CI
reconoce fallo startup y conserva el motivo temprano. No se descarga artifact
ni se cambia ruta de acceso ante Forbidden histórico. Reboot sólo crea fixture
nuevo; no es prueba de persistencia instalada.
Configuración compiler se empaqueta root-owned/private600 en
/opt/l400/live-demo-toolchain.json; sus ancestros siguen el contrato trusted de
compile.rs. No se relaja ese contrato ni se cambian permisos de /run: DB, socket
y objetos efímeros permanecen /run, el asset no contiene credenciales. Revisión
se basa en montaje tmpfs de /run y validación real de ancestros del compilador.
Revisión CALL: identidad del submitter QSECOFR/UID0 se conserva en el job,
pero el worker administrativo debe bajar a nobody (cuenta existente), grupos
vacíos/no_new_privs. La expectativa inicial UID0 en C era incorrecta: se corrige
la sonda, no el runtime ni sus límites/autoridades. Ver call.rs, sin cambios.
Instalación/reboot/full permanecen independientes, sin gates aceptados.

## Cierre live real y límite de integración ISO — 2026-10-09

Fuente978fff837c001abbafd137d6afa1a578c4370876 publicada y verificada en PR17
OPEN/draft/main, cuatro ramas sin promoción. CI38005962726 terminó success:
Tests+smoke, PTY ejecutable real y BuildISO pasan; las annotations confirman
Sign On y menú observados en guestTCG offline después de QSECOFR/l400. El fallo
BusyBox queda corregido sin retirar ni relajar esa prueba. No prueba instalación,
persistencia/reboot, full/G05/G10 ni la integración PostgreSQL dentro del guest.
175f9d0/38004221831,ebf6d72/38004493155 y330fcb1/38005072421 conservaron tests/smoke
success y BuildISO failure por el mismo Sign On antes de esta corrección.

Capacidades probadas: cloud nativo SBMJOB/CALLC autorizado, PostgreSQL aislado,
Running/PID real y panelWRKACTJOB80x24/132x27, Completed/log/valor42;46checks,
10.411s y límiteCALL30s intacto. ISO: arranque default Sign On y menú reales.
Configuración real de imagen: builder copia /opt/l400/bin/l400-runtime pero
configure_shell_environment no exporta L400_RUNTIME_SOCKET y los launchers
runtime/build no arrancan ese servicio. La consola por defecto aún no conecta
los endpoints autenticados F05. Tampoco provisiona una DB ni el PGM de muestra.
Siguiente bloque coherente: integrar arranque/configuración del runtime en la
imagen y probar su contrato real, después el recorrido DB sintético dentro de
VM, respetando perfil/guard kernel. No presentar features empaquetados como
operación default ni reducir el alcance maestro. DocsD05D/D05E preservan límites.

696tests Rust/formato/build/Clippy y sondas nativas previas permanecen válidos;
este checkpoint sólo cambia documentación, sin recompilar fuentes Rust iguales.
Bundle /workspace/linux400-cloud-native-terminal-20261009.bundle recuperado en
clone independiente con13 hashes/fsck; evidencia y checksums junto al bundle.
Artefactos/logs no descargados; metadata/annotations guardadas localmente en
output/validation/cloud-iso-native-terminal-20261009. Checkpoint documental se
publica sobre fuente verificada, conservando WIP; seguir su CI porSHA exacto.

## BusyBox y terminal nativa; consola batch real — 2026-10-09

175f9d0/CI38004221831 terminó failure, aunque tests/smoke pasaron: Sign On volvió
a vencer360s con sólo resets ANSI. La hipótesis de dimensiones necesitaba cubrir
el runtime real: BusyBox1.37 en el fixture Alpine devuelve error sin imprimir0 0
para dimensiones cero (confirmado con tty real); GNUstty sí imprime0 0. Se
corrige salida vacía/error, sin relajar el verificador. Conservados intentos de
fixture sinTTY y ausencia local del digestAlpineCI; no se hizo pull alternativo.
El TUI inicializa directamente el mismo controllingTTY que consulta Crossterm:
ioctl GETWINSZ/SETWINSZ sólo si alguna dimensión falta, conserva tamaños válidos
y pixels. UnitPTy real prueba cinco tamaños; ejecutable real enPTY0x0 muestra
Sign On y cambia a80x24. CI añade esta comprobación, mantiene Sign On+menúTCG.
696tests Rust/alltargets, build/formato/Clippy estricto y2testsShellPTY pasan.
No se acredita ISO hasta resultado terminal del nuevo SHA.

La sonda batch también captura el panel real abierto por WRKACTJOB80x24/132x27,
contrasta Running/PID con el servicio y preserva salida.46checks PostgreSQL
sintético pasan; batch10.411s. El panel usa WRKUSRJOB en su listado actual;
WRKACTJOB del servicio sigue filtrando activos. Se documenta esa diferencia,
sin cambiar la semántica del panel para satisfacer la sonda. Fuentes/probes y
resultados en output/validation/cloud-batch-console-20261009 y
output/validation/cloud-iso-native-terminal-20261009. Capturas no son ISO guest.
DTAQ330fcb1 publicado con recuperación independiente; CI38005072421 pendiente.
Todo sigue WIP; CALL30s, maestroF05–F13, instalación/reboot/full sin aceptar.

## DTAQ autenticada y verificada — 2026-10-09

DSPDTAQ TUI deja de abrir sled local: sesión autenticada, tablas binarias exactas,
lectura sin consumo1024entradas/128KiB, decoder estricto/cache fail-closed,
selección por secuencia/F4/F5/F21 opcional5s. F6 envío citado una vez/F7 cabezaFIFO
confirmada/F12 cancela; OBJID revisado y autoridad vigente antes del efecto,
WAIT0 para receive con pin. ACK fallido no replay/fallback. Metadata33/protocolo1.
[D05D](../architecture/D05D-authenticated-data-queues.md) detalla contratos/límites.

695tests Rust userspace/alltargets paralelos pasan sin ignored/fail; diez nuevos
reader/adapter/UI. Formato/Clippy estricto/build frozen pasan.163checks nativos
mensajes/dataareas/jobs/UI y1104checks scheduler/spool/writers pasan en peers
sintéticos reales sin red, incluyendo revocación/reemplazo entre vista y Enter,
UTF8quoted send/consumo/cancel80x24/132x27. El conteo de checks del fixture incluye
polls de estado y varía; no se retiraron escenarios ni flags.44checks PostgreSQL
con runtime final pasan: batch13.928s/UID1000/PID420641/valor42; PID/UID de joblog
coinciden exactamente con WRKACTJOB.17offline cache tests/auditoría oficial fresca
Rust1.99/28crates pasan, excepciónLLVM23/Inkwell22 vigente.

Fallos iniciales conservados: loader test mutaba env global y forks paralelos
heredaban momentáneamente flock de reapertura; asserts de reapertura y prueba
de env ahora corren subprocess exacto/1passed0failed, misma semántica interna.
Fixtures UI asumían handshake SESSION inexistente y CLI JSON no estructurado;
se ajustó mock al RPC real y sonda de filas a Client estructurado. No mocks de
autoridad/kernel ni guardas debilitadas. Caché incremental reconstruible retirada
tras detener Cargo por espacio, conservando artefactos finales/fuentes/evidencia.
Evidencia output/validation/cloud-dtaq-ui-20261009 conserva fallos/salidas finales,
hashes, capturas y JSON reproducible. CI exacto/publicación pendientes al cierre;
PR17 sigue draft/main. Sin aceptación full/instalación/reboot ni gates maestros.
El recorrido PostgreSQL sigue siendo cloud nativo, NO ejecutado dentro de ISO.

## Aceptación sintética batch/PostgreSQL — 2026-10-09

Sonda reproducible --batch añadida a test_runtime_database.py; fuente C real
compilada/autorizada por CRTPGM y enviada con SBMJOB CMD(CALL PGM(QGPL/BATCHPG)).
PostgreSQL18.6 aislado sin red, SCRAM verificado/password descartable/config0600,
44checks pasados con binarios userspace anteriores c227; no rebuild Rust para
esta sonda. Running real con UID1000/PID391914 y sesión batch propia, Completed
10.864s, marcas nativas/joblog y resultado42 visible, ausente al terminar en
WRKACTJOB. Primer fallo de fixture por colisión PF/PGM documentado y corregido
sin cambiar guards. JSON/logs output/validation/cloud-batch-database-20261009;
[D05E](../architecture/D05E-batch-postgresql-probe.md) conserva pasos y límites.
Esto NO prueba el recorrido dentro de ISO, ni DB preconfigurada/distribución,
procesos largos, instalación/reboot/full. Límite30s inalterado.
Corrección serial175f9d0 publicada PR17; CI38004221831 todavía pendiente.

## Diagnóstico live y corrección de terminal — 2026-10-09

CI38002285887/c227dbb terminó success en Tests+smoke y BuildISO.
CI38002687304/1143fdb terminó failure: no apareció Sign On en360s;
annotation muestra sólo secuencias de redibujado sin celdas visibles. El arranque
llega a emitir TUI, pero no se acepta login/boot/instalación/full.
La consola serie carece de negociación de dimensiones y nace0x0; l400-session
ahora establece80x24 exclusivamente cuando stty reporta alguna dimensión cero.
Prueba con PTY real reproduce0x0/0x132/27x0 y conserva27x132/24x80.
No cambia cuentas, permisos, límites ni requisitos del verificador TCG; conserva
la exigencia de Sign On y menú reales. El nuevo CI debe confirmar la causa en ISO.
DTAQ autenticada sigue en cambios locales no compilados; no se publica con este
bloque. Se prepara recorrido PostgreSQL sintético independiente, sin afirmar
que ya corre dentro de ISO ni permitir CALL prolongado fuera del límite30s.

## Verificador live TCG preparado — 2026-10-09

Bloque data areas c227dbbb32146c88cce2af7c0cd9e3963f2b35b7 publicado; CI38002285887
pendiente de resultado terminal en este checkpoint, con685 tests Rust/64checks
nativos/17offline locales verificados y recuperación independiente del bundle.
No se vuelve a compilar Rust por el verificador Python/workflow/documentación.

Cloud no tiene QEMU ni KVM/OVMF; el job efímero Build ISO añade paquetes normales
QEMU/OVMF de su repositorio, sin ampliar permissions(contents:read), cgroups,
KVM, seguridad ni credenciales. Corre contra ISO local recién construida después
de upload, guest sin red/discos del host y variablesEFI descartables. Exige la
pantalla Sign On real y luego menú principal después del default público
QSECOFR/l400, cuyos bytes/hash de la fuente fueron contrastados. Conserva ISO
SHA256 local en runner/versionQEMU/logserial/summary y notice/error annotations,
sin descarga/reiteración/ruta alternativa del Forbidden de provenance.

Cuatro unitarios offline del parser pasan: form completo, echo insuficiente,
redraw incremental sobre celdas existentes, borrado de pantalla anterior/cursor,
escape parcial y límites. Se preserva expectativa inicial de erase corregida
(XBY se conserva antes de borrar desde cursor siguiente). YAML y Pycompile pasan.
Sin prueba QEMU real todavía ni certificación boot. La sonda histórica install
espera loginroot/shell; imagen actual elimina root y ejecuta TUI de QSECOFR.
Este bloque no altera esos contratos para hacerla pasar: instalación persistente,
reboot y full/G05/G10 siguen sin aceptar. Resultado real CI del nuevo SHA pendiente;
evidencia en output/validation/cloud-iso-tcg-20261009 y checkpoint CL previo.

## Data areas recuperadas en CL autenticado — 2026-10-09

Checkpoint b28cd4725927e7f80b13d5bf4dc117961083ebf5 reconciliado y publicado en
PR17 draft/main. CI38001088335 terminal success en tests/smoke y Build ISO;
evidencia de e04fef3/37999684583 conservada. Cuatro ramas permanentes/WIP intactas.

RTVDTAARA CLVAR en backend C recupera valor *CHAR del servicio en destino local
único DCL TYPE(*CHAR) LEN literal1..2000; no parámetro PGM ni alias con inputs.
Sólo inputs DTAARA/POS/LEN viajan al servicio. Conserva espacios, completa padding
del destino y rechaza truncamiento/capacidad insuficiente; errores vacían el
destino, sin fallback local. LLVM rechaza integración; ABI tipada general, otros
tipos/locks/transacciones y restoF05–F13 siguen pendientes según D05A/plan maestro.

685 tests Rust paralelos (3 nuevos), formato/Clippy estricto userspace/alltargets,
build frozen agrupado y scanner pasan.64 checks nativos autenticados mensajes/CL
pasan en contenedor descartable sin red con peers1001/65534/0, incluyendo parcial,
padding, máximo2000, rechazo de overflow estático/dinámico y runtime ausente,
revocación, lectura sin consumo y reinicio real.17 tests offline de caché pasan.
Fuentes/binarios finales hashados; no rebuild tras corrección del fixture Python.
Auditoría oficial fresca Rust1.99/28crates; excepción LLVM23/Inkwell22 permanece.

Fallos iniciales conservados: API Result incorrecta, test esperaba AST de parámetro
duplicado ya rechazado por parser, carreras de fork entre fixtures y expectativa
FD100 fijo, escape de braces al corregir fixture, variable de sesión histórica
sobrescrita en sonda. Reopen se prueba en subprocess exacto con aserción1passed,
conservando concurrencia interna; test de cierreFD verifica descriptor asignado.
No guardas debilitadas, tests omitidos ni reintentos ocultos. Limpieza sólo de
caché incremental reconstruible y ELF hashed obsoletos, dos últimos por target,
sin retirar enlaces raíz/librerías/fuentes/evidencia; manifiesto preservado.

Evidencia: output/validation/cloud-data-area-clvar-20261009. Publicación y CI del
bloque completo se registrarán con sus SHA/resultados reales; permanece WIP.
Capacidad cloud sin QEMU/KVM/OVMF; preparar verificación TCG aislada en runner CI
con ISO recién construida, disco sintético, sin red de guest/artifact download,
cambios de seguridad ni full. Ningún gate/instalación se afirma antes de evidencia.

## Cierre CI del cursor autenticado — 2026-10-09

Fuente publicada y verificada: e04fef3d5cce729ce5718c8ea8618a61cd94bc5f,
PR17 draft → main, cuatro ramas remotas sin promoción. CI37999684583 terminal
success: Tests+smoke y Build ISO, incluido upload del artefacto, pasan. El CI
cd12ea1/run37998892135 también terminó success: login oficial con secretos
existentes, adquisición autorizada de Alpine y logout normal/postaction pasaron.
El run del adaptador restauró caché verificada y no guardó/pulló otra imagen;
login, preparación por ID exacto y logout pasaron. Notice público conserva
alpine@sha256:294b683cb724975bec92580e1e685676bd4b50bda910ddb8c51d4cabeaec77e6,
image_id sha256:320994c3b997e2ec6433f717f153e108023c5bec8fefa8d76b83451d16d05ea8,
adquirida 2026-10-09T22:29:31.824390+00:00. alpine:latest es mutable;
rootfs sigue su versión explícita3.23, sin inferir actualización de OS.

Artefacto linux400.iso ID11648644765, ZIP109589583 bytes; digest del ZIP informado
por API sha256:0c839cca9d60f2e27aaca108ebc02b4c01b49dce6c18eb8d186264b4088051e2,
NO checksum local de ISO. Una descarga previa de provenance fue Forbidden;
se preservó recibo redactado y no se reiteró ni buscó ruta alternativa. No hay
ISO local descargada, arranque/instalación probado ni certificado full/G05.
682 tests Rust,1125 checks nativos y17 tests cache/provenance locales conservan
su evidencia final; no hubo recompilación por este cierre documental.

Este checkpoint documental queda en commit local y bundle final; el SHA remoto
validado continúa e04fef3. Evidencia terminal y artefactos están en
output/validation/cloud-cursor-adapter-20261009 y cloud-ci-docker-auth-20261009.
Próximo trabajo independiente: continuar pendientes maestros F05/G05 conforme
implementation_plan, sin reducir contratos ni aceptar gates por tests dev.
Host cgroup readonly: full requiere delegación aislada autorizada; no se cambió
seguridad/permisos. Historial completo del cursor sigue acotado16MiB y horizonte
civil1970..2099. Los checkpoints inferiores son históricos y quedan superados
por este resultado terminal, manteniendo fallos y límites documentados.

## Cursor autenticado y tick acotado — 2026-10-09

Checkpoint core0c6dda0da1f2165efc1f4eab9f5ed9d9f12b9aa9 publicado en la misma
WIP/PR17 draft/main; cuatro ramas conservadas. CI37996942944 terminal failure:
Tests+smoke success, BuildISO falla en Prepare image exit1. Sin rerun; anotación
sólo genérica. Lectura explícita del job distinto de b303802/run37996027934 fue
rechazada Forbidden por receptor logs; no ruta alternativa ni reiteración.
No atribuir estos exit1 a una cuota nueva; antecedente125 con stderr de Andrés
sí acredita cuota anónima. Este bloque agrega error annotation acotada/escapada
al helper para que próximo CI identifique rechazo de cooldown/cache/pull con
su causa concreta, preservando exitcode. La confirmación posterior de Andrés autorizó usar secretos ya configurados:
CI se implementó separado en059ca72 y corrección de contextos en cd12ea1, sin
valores consultados/copias/credenciales nuevas; sólo login oficial4.6.0 fijado por
SHA y logout inmediato/normal. Primer CI059ca72 no creó jobs: runner.temp no
estaba permitido en job.env; corregido a step.env según docs oficiales, sin
reescritura remota ni relanzar aquel run. CIcd12ea1 run37998892135 está en curso.
Login exitoso autoriza un coldpull original; sin éxito --no-pull. Provenance
secret-free se guarda como artifact y notice con digest/fecha/ID. ISO pendiente
hasta resultado real terminal; no se reinicia login Cloud.

Adaptador COUNT(*UNBOUNDED) exige WINDOW1..32 y calendario completo y lectorTZif
protegido. Metadata32 cambia COUNT a CHAR y añade WINDOW y L400DSPCUR/L400CTLCUR;
WRKJOB agrega CURSOR_ID/CURSOR_ORDINAL. *ALL actual de cola y subsistema original
para admisión/control; ninguna excepción por owner. Tick hasta4 cursores/1 nuevo
miembro cada uno por vuelta, con rotación temporal sólo como ayuda de reparto.
Antes de generar, bajo read lock de catálogo y mutex de snapshot, reconstruye
NSS del titular capturado, exige perfil/grupos originales, *ALL de ambos IDs,
contexto JOBD/policy/routing originales y CALL autorizado actual. No toma derechos
del operador ni refresca admisión. Ventana llena/stop/catálogo ocupado/recovery
no generan; revocación, presupuesto o límite de snapshot conservan posición.
Fallo persistente inseguro propaga error. Recovery Interrupted consume ventana
hasta RCVJOB autenticado confirmado; no vuelve a generar ese ordinal.

L400DSPCUR expone revisión/estado/posición/bloqueo/ventana/cadencia/historial y
ORIGINAL_AUTH_CURRENT (autoridad/definiciones, no presupuesto ni promesa de efecto).
L400CTLCUR exige REVIEW/CONFIRM*YES y puede hold/release/cancel sólo sin miembros
activos/inciertos, conservando todos los resultados y ledger. ENDJOB de un miembro
NO cancela el cursor, puede liberar ventana; cancelar generación explícitamente.
Drivers agregados a listas userspace/rootfs; scripts y camposF4 verificados sin
prometer ISO. Límites16MiB,1970..2099/TZif y gatefull/G05 permanecen.

Formato/Clippy estricto/build agrupado y682 tests Rust pasan (9 nuevos adaptador:
revocación de ambos originales, NSS obsoleto, IDs reemplazados, catálogo ocupado,
stop, reinicio/ACK, concurrencia/rotación, controles confirmados y no acceso a
catálogo cuando el cursor está ocioso).17 tests offline
cache/provenance/anotación y scanner no-stubs pasan; auditoría oficial fresca
Rust1.99 y28crates sin fuentes unresolved, excepción LLVM23/InkwellLLVM22 vigente.
Cgroup host readonly sin delegación ni intento de privilegios. Regresión nativa
spool/batch1125 checks pasa con metadata32/schema10 y binarios finales, incluyendo
CALL real con sesiones durables y reinicio sin replay de resultados ni bindings.
Conservar evidencias de expectativas metadata31 corregidas,
colisión response del fixture corregida y tercer intento interrumpido al detectar
colisión args/Namespace antes de su fallo inevitable. Luego un rechazo declarado
Catalog busy antes de admitir cursores mostró contención del tick nuevo: se
quitó su acceso al catálogo si no hay capacidad que materializar y se probó esa
ruta. Suite ampliada final completa pasó; no reintentos ocultos. No guardas relajadas ni
tests omitidos; artefactos Rust reutilizados en estas correcciones Python.
Evidencia: output/validation/cloud-cursor-adapter-20261009. SQL/Postgres, mensajes
y kernel previos conservan fecha/proveniencia y no son checks nuevos de este bloque.

## Cursor durable: núcleo verificado, adaptador pendiente — 2026-10-09

Bloque confiable userspace schema10: snapshot único guarda cursor, TZif capturado,
ventana1..32, posición civil/ordinal y ledger completo de jobs originales. Lotes
1..32 rellenan únicamente espacio liberado por resultados terminales o ACK de
Interrupted, sin replay ni refresco de zona/contexto/routing. Identidad original
y ambos presupuestos actuales se revalidan por miembro. Ventana llena/held/
cancelled/blocked no escribe. Huecos de calendario y horizonte civil bloquean
sin saltar; lote posterior devuelve prefijo válido + bloqueo explícito, inicial
es todo-o-nada. Hold/release/cancel revisados conservan historia y rechazan
revisión stale/de otro store o miembros activos/inciertos. Historial sujeto al
límite16MiB; no garantía de materialización para siempre. Migración9→10 conserva
Weekly, esquemas anteriores no admiten cursor etiquetado como legacy.

NO habilita COUNT indefinido, comandos ni tick automático. Metadata31 y API
operativa finita permanecen. Próximo bloque: adaptador autenticado con sesión,
NSS, *ALL actual sobre JOBQ/SBS originales, confirmación/binding y materializador
acotado del servicio; worker conserva comprobación antes de CALL. No gateG05/full.

Validación:fmt, Clippy estricto workspace/alltargets, build agrupado y673 tests
Rust (13 nuevos de cursor) pasan. Regresión autenticada spool/batch1061
checks pasa con binarios finales schema10, sin red/producción.14 tests offline
cache/provenance y scanner no-stubs también pasan. Inicialmente dos intentos de link agotaron
espacio; se preservan logs y manifiestos: caché incremental reconstruible y120
ELF hashed antiguos retirados, manteniendo dos más nuevos por target y enlaces
de raíz; fuentes, Git, bibliotecas, SDK, bundles/evidencia intactos. Tercer intento
corrió tests:12 cursor pasaron y fixture de presupuestos falló por falta de pin
original. Se corrigió el fixture, no la guarda; batería final completa pasó,
sin ignorados. Auditoría oficial fresca Rust1.99/28crates; excepción LLVM23 vs
InkwellLLVM22 continúa documentada. Cgrouphost sigue readonly sin delegación;
no intento de privilegios ni certificación full. Evidencia en
output/validation/cloud-cursor-core-20261009; resultados previos de mensajes/
Postgres/kernel mantienen su fecha/proveniencia y no se cuentan como nuevos.

Publicación solicitada del bloque latest: b3038025801d092b29fc6e1fffe96234523d90f7
verificada en misma WIP/PR17 draft/main, cuatro ramas intactas. CI37996027934
terminal FAILURE: Tests+smoke SUCCESS, BuildISO falla en Prepare exact Alpine
image, antes de rootfs/release. Anotación sólo exit1; no atribuir este run a una
nueva cuota sin stderr individual. Código impide coldpull antes10oct03:00UTC;
no hubo login exitoso ni rerun/secret nuevo. ISO continúa pendiente. La causa
cuota del run37989389466 sí fue acreditada por stderr aportado por Andrés.

## Login Docker y selector latest — handoff 2026-10-09

Nueva instrucción de Andrés supersede conservar el selector alpine:3.23: los
workflows PR y packaging seleccionan alpine:latest. El tag es mutable; PR usa
cache diario UTC, provenance v2 con digest/configID/SHA256 y acquired_at UTC,
conservados al restore, y ejecución --pull=never por ID. Packaging realiza un
único pull original y registra digest/ID/fecha antes de ejecutar ese ID. No se
promete reproducibilidad ni comprobación remota fresca durante restore. El
script de rootfs mantiene ALPINE_VERSION=3.23 y minirootfs3.23.0/reposv3.23;
cambiar la imagen de herramientas NO actualiza automáticamente ese sistema.
No se presume cuál release resuelve latest; digest/fecha reales de Alpine
pendientes de una adquisición legal, sin inventar valores.

Se ejecutó UN docker login oficial (CLI28.4.0, sin --username): falló iniciar
web/device flow y cayó a Username. Se canceló Ctrl-C sin introducir usuario,
password/PAT ni generar código. No hay consentimiento pendiente ni código válido.
URL oficial de activación: https://login.docker.com/activate ; abrirla sin código
no completa el login. La CLI no mostró causa técnica detallada; no atribuir
403 específico a este intento. No se repitió login ni cambió red/credenciales.
El padre debe gestionar acceso soportado al flujo web/terminal Cloud con Andrés.

Login Cloud no autentica runners GitHub. Propuesta mínima pendiente de aprobación:
Andrés configura directamente en GitHub los secrets DOCKERHUB_USERNAME y
DOCKERHUB_TOKEN (nombres propuestos, no existencia verificada), usando credencial
existente autorizada o aprobación separada para una de sólo lectura. Incorporar
login oficial antes de Prepare Alpine, en runner efímero, con logout/limpieza
al cerrar; no copiar config.json/token Cloud, no valores en chat/logs/Git ni
cambios de permisos/eventos para exponer secrets a forks. No se implementa ni
configura esa autenticación CI todavía; lectura de secrets ya rechazada403.
El cooldown anónimo sigue vigente hasta autorización/auth efectiva.

Validación de este bloque:14 unit tests offline cache/provenance pasan; ambos
YAML parseados; py_compile y diff --check pasan. Rust comprometido no cambia en
este bloque: no recompilado ni resultados anteriores recontados. Build ISO y
pull Alpine no ejecutados porque login no autorizado exitosamente. CI81ef53e
run37994638570 terminó Tests+smoke success / BuildISO failure en Prepare image;
no rerun ciego ni gate aceptado.

Trabajo cursor core previo preservado SIN verificar y SIN incluir en este commit:
5 archivos existentes modificados + nuevo scheduler/cursors.rs; falta el módulo
cursors/tests.rs referido por cfg(test), por lo que no compilar/pruebas antes de
completarlo. Incluye propuesta schema10/capturedTZ/window1..32/ledger atómico,
no habilita CLI indefinite ni tick autenticado. Evidencia/patch/copias en
output/validation/cloud-docker-latest-20261009; fuente sigue en working tree.
Retomar las pruebas y validación del bloque completo; no publicarlo como feature
terminado. Se conservan todos los bundles y archivos anteriores.

## Diagnóstico aportado — cuota Docker Hub y caché legal, 2026-10-09

Andrés aportó stdout/stderr concreto del job114021722964/run37989389466:
"Unable to find image alpine:3.23 locally", Docker "toomanyrequests: You have
reached your unauthenticated pull rate limit", exit125 antes del script Alpine.
La causa de ESE fallo queda acreditada: cuota Hub anónima al descargar imagen,
no código de rootfs/scheduler. Se conserva la historia/anotaciones anteriores;
los otros fallos sin stderr individual no se atribuyen sólo por coincidencia125.
Forbidden del receptor de logs sigue respetado, sin ruta alternativa.

Consultas read-only de nombres de secrets/variables/permisos devolvieron403;
no valores leídos, no se presume credencial disponible, no se cambian permisos.
Se pidió confirmar sólo nombres de credenciales ya configuradas/autorizadas.
Sin respuesta, no login ni cuentas/tokens/configuración persistente nueva.
Metadata pública Docker Hub del tag también devolvió403 de túnel; no otra vía
ni digest inventado. Se conserva original alpine:3.23, sin mirror/fuente nueva
ni identidades rotativas/descarga Cloud para cebar cache y eludir cuota del runner.

Workflow PR usa restore/save Actionscache6.1.0 con key OS/arch/alpine3.23/v1,
archivo Docker save y provenance (RepoDigest observado al pull original, configID,
SHA256 archivo). Verifica destino/plataforma/hash/config antes de Dockerload,
rechaza cache corrupto/parcial/alias sin fallback/pull. Ejecuta exact configID
con --pull=never. Confía en cache de Actions con ámbito del repo/PR y proveniencia
de su pull legal, no promete nueva atestación criptográfica del registry al load.
Guarda cache inmediatamente; errores posteriores de rootfs/ISO permanecen fallos.
Epoch revisado invalida cache para futuras actualizaciones del tag; sin restore
prefix que adopte otro origen. No cachea Dockerconfig ni credenciales.

Cache miss requiere imagen ya local verificada o espera mínima desde denegación
20:55UTC: primer pull permitido después de2026-10-10T03:00Z, una sola vez, sin
retry/fallback. Seis horas elapsed NO garantizan cuota libre en IP compartida:
si Hub vuelve a negar, se conserva su error y se detiene, sin reruns ciegos.
Antes del umbral y sin cache el job falla explícitamente sin consumir un pull;
ISO real sigue pendiente, no se simula éxito. Auth con secreto existente sólo
si nombres y autorización se confirman; alternativa válida esperar renovación.

12 tests Python offline y3 comprobaciones Docker reales de mecanismo (Ubuntu
ya cacheada, save/load/run --pullnever/networknone/capdrop, NO base ISO alterna)
pasaron. Python compile/diffcheck; artefactos Rust660/native1192 previos se
reutilizan como evidencia ANTERIOR, no ejecución nueva: sus fuentes no cambiaron.
Build/tests/admisiones no relajados, ninguna prueba deshabilitada. Documentación
oficial consultada: Docker Hub usage/pulls, CLI image save/load/run y Actionscache.
Evidencia en output/validation/cloud-iso-pull-cache-20261009/summary.json.

Continuar core de cursor durable/materialización acotada conforme F05 mientras
cuota/credenciales permiten ejecutar Build ISO real. Master intacto, cuatro ramas
PR17draft, cgroupreadonly sin privilegios/seguridad/red nuevos; no merge/release/deploy.

## Continuidad autorizada — cadencia semanal finita, 2026-10-09

Base ef0b0a84620df5c47a06725e9653b6c0673cae74, checkout cloud limpio/único
worktree y PR17 draft/main en única WIP con cuatro ramas; permanentes intactas.
Se pidió a Andrés stdout/stderr concreto del job114021722964/stepAlpine, sin
secretos. Sigue pendiente respuesta, Forbidden respetado sin otra ruta/log
request ni rerun manual. Autorización vigente permite independiente F05 mientras
falta diagnóstico, manteniendo build/ISO pendientes y causa histórica abierta.

CI documental37990858564 terminó failure para ef0b0a8: Tests+smoke success,
release tools success, Build Alpine rootfs failure. No Build ISO/full/gate verde,
no causa atribuida ni suposición de infraestructura. Workflow/build/pins siguen
idénticos al último éxito5002bb7; nuevo bloque no modifica construcción/acceso.
La historia Docker125 se conserva incluso si una corrida posterior pasa.

Scheduler v9/metadata v31 añade REPEAT(*WEEKLY) COUNT2..32 con todos los
parámetros temporales explícitos. Siete días civiles desde fecha inicial, mismo
día semanal/hora local; DST167/169h y FOLD por miembro, no604800s fijo. Una
lectura protegida de TZif/expansión/admisión atómica; gap/ambigüedad no revisada,
horizonte/count inválidos rechazan todo sin consumir números. Cadencia explícita
en ledger y uniforme con fechas/mismos atributos originales; mezcla/ausencia
v9 denegadas. v8 legítimo añade Daily sin reinterpretar fechas/UTC/offset/hash,
UID/contexto/clase/routing, estados/sesiones/historial/recursos ni numeración.
Cadencia efectiva bajo schema legado se rechaza; guards1..7 intactos.

WRKJOB/L400DSPSER añaden CADENCE al final; índices anteriores preservados.
Controles revisados/currentAll de cola y SBS, workerNSS/USE/routing, ambos
presupuestos y lifecycle/ACK conservados. RUNONCE por miembro una vez; SKIP
persiste Missed sin PID/session inclusoHeld; Starting/Interrupted sin replay.
No materialización posterior, deduplicación de transporte o garantía externa.

660 tests Rust (siete nuevos) y1192 checks nativos recién ejecutados:1061
spool/batch,123 mensajes,8 núcleo. Civiles DST/fold/gap/bisiesto/horizonte, conteo,
ledger/cadencia inválida/atomicidad, migración/reapertura, clock/recovery/ACK/
review/no duplicación; fixture autenticado migra v8 y dispatch weekly con sesiones
únicas, conserva historial y rechaza routing revocado antes de cada CALL tras
HOLD/RELEASE. F4 schema31, anchuras/cancelación y regresiones previas pasaron.
Fmt/Clippy -D warnings/locked frozen suite/build conumask022/scanner/Python y
auditoría oficial pasaron a primer intento. Sin editar Cargo/locks/pins; excepción
LLVM registrada. Artefactos userspace agrupados, sin recompilación por docs.
Suite PostgreSQL484 del bloque previo se conserva como evidencia anterior, no
se cuenta ni certifica como recién ejecutada aquí. Fuentes/binaries/hash/CI/refs/
recovery en output/validation/cloud-weekly-20261009/summary.json.

Master F05–F13 íntegro. Próximo: contrato de cursor durable/clave de ocurrencia/
materialización acotada para indefinida con atomicidad/recovery/tick concurrente
sin duplicación y control de serie ampliable. No extender COUNT2..32 silenciosamente.
Mensual/exclusiones/edición/routing steps/pools/operación y enforcement delegado
siguen pendientes. Cgroupreadonly persiste, sin nuevos privilegios, cambios
host, credenciales/red/seguridad, andrex, datos reales, merge/release/deploy.

## Diagnóstico ISO — log autorizado rechazado, 2026-10-09

Prioridad: identificar causa de Build Alpine rootfs (Docker) antes de ampliar
recurrencia. Checkout cloud limpio/único worktree en88288b5; código publicado
eaf1debe6e706add2cdda4a9e1e5c620968120e1, PR17 draft/main.

Lectura explícitamente autorizada: gh run view37989389466 --job114021722964
--log. GitHub entregó URL de logs pero el receptor respondió Forbidden. Se
detuvo la lectura: ninguna vía/endpoint alternativo ni nuevo request de logs,
ningún rerun durante este diagnóstico, sin cambios de acceso/red/credenciales.
Falta stdout/stderr concreto del step8 Build Alpine rootfs (Docker), job
114021722964, corrida37989389466, intento2; archivo logs_102935711696.zip.
El padre debe aportar ese contenido mediante acceso ya autorizado. Este rechazo
acredita el bloqueo de acceso al diagnóstico, NO una causa externa del exit125.

Comparación permitida con último éxito37986619385/job114011671983 en5002bb7:
workflow PR CI, build_alpine_base/userspace/initramfs/iso, Cargo.toml/lock y
rust-toolchain idénticos byte a byte. Ambos runners usan etiqueta ubuntu-latest,
IDs distintos; no hay datos de Docker/image/registry del runner fallido. Binarios
de aplicación sí cambiaron con el feature; no se infiere causalidad desde el
exit125 ni se afirma entorno equivalente por la etiqueta. Tests+smoke success,
release build success, Alpine step failure; no Build ISO/full/gate verde.

Evidencia: output/validation/cloud-iso-diagnosis-20261009/summary.json y comparación
de fuentes/jobs; error original conservado local, query firmada omitida del
informe compartible. Documento publica estado fiel en misma rama WIP, sin rerun
manual ni ampliación de recurrencia hasta diagnóstico concreto o bloqueo externo
del build acreditado. Master/ledger/admisiones/aserciones permanecen intactos.

## Checkpoint local — CI Docker bloqueado, 2026-10-09

Código de control de series publicado en PR17 draft/main, misma rama WIP,
SHA eaf1debe6e706add2cdda4a9e1e5c620968120e1. Push ordinario verificado, cuatro
ramas remotas, permanentes intactas. 653 tests Rust/1600 checks nativos pasaron
según evidencia del bloque siguiente; fuentes, SDK y runtime tienen procedencia
documentada (última corrección sólo cfg(test), runtime nativo SHA coincide).

CI37989389466 terminó failure para ese SHA. Tests + smoke success. Build ISO
falló en Build Alpine rootfs (Docker), anotación exit125; único reintento del job
fallido, mismo SHA/sin cambios, volvió a failure en el mismo step/exit125. No
causa atribuida: anotaciones estructuradas no incluyen el mensaje concreto de
Docker. Fallos/ambos intentos preservados; sin consulta ni bypass del endpoint de
logs que antes devolvió403, sin credenciales/red/seguridad/permisos modificados.
No se deshabilitó prueba, no se aceptó Build ISO/full ni se ocultó el fallo.

Este checkpoint se conserva en commit/bundle local, sin publicar otro SHA sólo
para repetir un fallo sin diagnóstico. El padre debe obtener el error concreto
de Docker del step fallido mediante acceso/UI ya autorizado y diagnosticarlo
antes de otro reintento; no se presume rate limit, daemon, red ni permiso.
Evidencia terminal y recovery en output/validation/cloud-series-control-20261009.
Sigue disponible el siguiente bloque independiente de contrato/calendar F05;
cgroup delegado también continúa bloqueado por readonly como se describe abajo.

## Continuación cloud — control revisado de series pendientes, 2026-10-09

Partida publicada 5002bb71265b0063cfb895f462ca6a10a2922a54, PR17 OPEN/draft/main;
checkout limpio, único worktree, upstream/push URL/capacidades actuales y cuatro
ramas verificadas. Autorización vigente para push ordinario/CI exacta, sin merge,
promoción/tag/release/deploy ni cambios de permisos/credenciales/red/seguridad.
Sólo cloud linux400, fixtures sintéticos, sin andrex ni producción/datos reales.

Scheduler v8/metadata v30: L400DSPSER SERIES(primer_numero) devuelve revisión
SHA256/conteos/estados de todos los miembros. L400CTLSER exige SERIES, ACTION
*HOLD/*RELEASE/*CANCEL, REVIEW exacta y CONFIRM(*YES). Ambos requieren *ALL actual
de JOBQ y SBSD con identidad de catálogo original y NSS actual; propietario del
job/*USE/token no sustituyen derechos. Locks de catálogo y scheduler conservados.

Control atómico sólo Queued/Held, sin señales, procesos, sesiones, expansión ni
nuevos números. Historial terminal, ledger y admisiones originales intactos.
Starting/Running/RunningHeld/Ending/Interrupted no reconocido bloquean el conjunto.
ACK existente permite controlar sólo pendientes restantes, jamás recrea al miembro
incierto. Revisión incluye contenido/estado completo, directorio privado y versión
física del state.json: toda escritura requiere revisión nueva, incluso HOLD+RELEASE
o una cola ajena. Reinicio sin escritura conserva revisión, recuperación la cambia;
no se adapta token a otro store. RELEASE conserva validación worker antes de CALL.

653 tests Rust, seis nuevos: atomicidad/historial, revisión obsoleta/claim/ACK,
restart/copia privada/tokens/rangos, controles concurrentes con un ganador y sin
duplicación, confirmación/NSS/identidad, y denegación *USE de operador ajeno.
1600 checks nativos recién ejecutados:985 spool/batch,123 mensajes,8 núcleo y484
runtime/PostgreSQL18.6 (24 compilación,53 identidad compilador,9 runtime,67 DDS,331
base de datos). F4 dos anchuras/cancelación, revocaciones efectivas de cola y SBS,
restart/historial/no reexpansión, routing revoked antes de CALL y demás regresiones.
Fmt/Clippy -D warnings/userspace locked frozen tests/build/scanner/Python y auditoría
oficial pasaron. Cargo/locks/pins intactos; excepción LLVM estable documentada.

Se conservaron fallos iniciales: un nombre incorrecto en contexto de fixture y
una finalización Exit inválida desde Starting; corregidos sólo tests, sin deshabilitar
asserts. Revisión final fija modo0600 del fixture de copia independientemente del
umask; suite final con022. Código de producción nativo permanece intacto; último
cambio sólo cfg(test), fuentes y hashes se conservan con procedencia explícita.
Evidencia, SHA/publicación/CI terminal/bundle/recovery en
output/validation/cloud-series-control-20261009/summary.json.

Cgroup readonly sigue bloqueado: se necesita subtree privado writable ya delegado
y revisado; no cambios host ni certificación full/ISO/gates desde dev. Revocación
histórica sin evidencia causal continúa abierta, independiente de los nuevos
negativos controlados. Master F05–F13 íntegro. Siguiente: ledger/cursor/materialización
acotada de recurrencia indefinida y otros calendarios según D05/NEXT_BLOCK, sin
extender silenciosamente COUNT2..32; después operación/routing steps/pools según
plan. No edición/extensión/exclusiones/cron/RRULE IBM completo aceptados.

## Continuación cloud — recurrencia civil diaria finita, 2026-10-09

Partida publicada912b2045d693b5c80b6e1aad85ac4c0558d1dfb3, PR17 OPEN/draft/main;
[CI37984044773](https://github.com/andrescastiglia/linux400/actions/runs/37984044773)
terminal success Tests+smoke/Build ISO exactos. Checkout limpio, único worktree,
cuatro ramas verificadas y permanentes intactas; autorización push ordinario/CI
continúa sin merge/promoción/tag/release/deploy. No andrex ni datos reales.

Scheduler v8/metadata v29: SBMJOB REPEAT(*DAILY) COUNT2..32 junto a AT/TIMEZONE/
MISSED/GRACE. Un único read de zona protegida captura todas las fechas locales y
UTC/offset/digest. DST23/25h, FOLD explícito una ocurrencia diaria; gap/ambigüedad
cualquier miembro rechaza todo. Números contiguos/SERIES_ID primer número/ORDINAL/
COUNT se insertan en una transacción; no se generan de nuevo en tick o reapertura.
Ledger completo/ordenado/único y mismos UID/contexto/comando/prioridad/binding/
clase/routing requeridos. Todos los jobs históricos y admisiones previas intactos.

1551 checks nativos:936 spool/series,123 mensajes,8 núcleo y484 runtime/PostgreSQL18.6.
647 tests Rust, siete nuevos: civil DST/folds/bisiesto/gap/rangos; reloj atrás/
reinicio/reconciliación/no duplicación; missed por miembro/held/futuro; corrupción,
atomicidad y rechazo v7 mal etiquetado; ambos presupuestos/políticas originales;
parámetros explícitos completos. Fmt/Clippy -D warnings/locked frozen userspace
suite/build/scanner/Python pasaron. Evidencia nativa, SHA/push/CI terminal y recovery
en output/validation/cloud-recurrence-20261009/summary.json. Artefactos agrupados,
no cambios de Cargo/locks/pins; auditoría oficial fresca y excepción LLVM registrada.

RUNONCE no coalescea fechas, SKIP persiste Missed por cada vencida sin PID/session;
futuras esperan. Cada miembro revalida derechos actuales y routing antes CALL,
reserva ambos presupuestos, y usa hold/end/log/session/ACK existentes sin retry.
F4 campos vacíos conserva one-shot/inmediato, dos anchuras/cancelación; vistas
mantienen índices anteriores. Migración7 añade series=None sin reinterpretar fechas.
Zona unsafe0777 sigue denegada; fixtures TZif2026b verificadas, sin cambios de
permisos del host/runner ni consulta/bypass de logs403. Histórica revocación sin
causa atribuida sigue abierta, independiente de los nuevos negativos controlados.

Alcance parcial explícito: diaria finita2..32, sin cron/weekly/monthly/indefinida,
exclusiones, edición/extensión o stop/cancel conjunto; una nueva petición explícita
crea otra serie, sin deduplicación de transporte ni garantía idempotente externa.
Cgroup delegado continúa bloqueado por mountreadonly; no privilegios/seguridad
habilitados ni perfil full/gates/ISO final aceptados. Master F05–F13 íntegro.
Siguiente bloque: control revisado de series pendientes con autoridad actual y
retención de ledger, después otros calendarios/operación/routing steps/pools según
plan. Driver cgroup sólo con fixture privado ya delegado revisado sin cambios host.

## Continuación cloud — calendario de ocurrencia única, 2026-10-09

Partida publicada 046505b88bc9a509e46a4700aedba4ca6cc6a6c6, PR17 OPEN/draft/main;
checkout limpio, único worktree, cuatro ramas remotas y permanentes verificadas.
Autorización vigente incluye push ordinario/CI exacta; no merge/promoción/tag/deploy.
Sin andrex, datos reales, credenciales, permisos persistentes ni reloj host cambiado.

Scheduler v7/metadata v28: SBMJOB AT+TIMEZONE+MISSED+GRACE admite una ocurrencia
única; FOLD *FIRST/*LAST explícito para repetición o rechazo por omisión, gap falla.
Zona sistema readonly con propietario real de imagen y SHA256; UTC, offset, local,
política y margen se capturan atómicamente con UID/contexto/binding/defs/routing.
No refresh tras tzdata/reinicio. F4 temporal vacío conserva envío inmediato; ambas
anchuras/cancelación y vistas autorizadas verificadas, índices previos preservados.
Núcleo trusted claim_next_at acepta reloj controlado, servicio usa SystemTime sin
NOW cliente. SKIP persiste Missed sin PID/session al superar due+grace en pendientes
incluidos Held; RUNONCE usa claim único y recuperación Interrupted sin retry.
Todos los derechos actuales se revalidan antes CALL, incluidos routing revocado;
ambos presupuestos/clases originales se preservan. No early/duplicate por reloj atrás.

1195 checks nativos:580 spool/calendario,123 mensajes,8 núcleo y484 runtime/PostgreSQL18.6.
640 tests Rust, doce nuevos: civil/bisiesto, gap/fold/zonas, TZif/provenance/inválidos,
reloj/restart/no replay, SKIP/held/margen, atomicidad/migración6 y recursos conjuntos.
Fmt/Clippy -D warnings/locked frozen userspace tests/build/scanner/Python pasaron.
Evidencia nativa, publicación ordinaria, SHA/CI terminal y recuperación exacta en
output/validation/cloud-calendar-20261009/summary.json. Fixtures sintéticos: no
privilegios/cgroups/reloj host habilitados; artefactos reutilizados tras corrección
exclusiva de script. Rust1.99 y27/28 directas auditados oficial nuevamente, excepción
LLVM integración documentada; Cargo/lock/pin sin cambios.

Logs iniciales preservados: digest SHA tipo actualizado y conversiones Clippy;
test integración nuevo corrigió firma bind; test previo SessionId actualizó índice11
al agregar columnas (misma aserción); ownership timezone validado contra UID real
de imagen remapeado sin chmod/chown. Native corrigió cliente viejo ya cerrado tras
reinicio, no weakening ni tests deshabilitados. Revocación histórica sigue no atribuida.

CI inicial37982734878 falló en libl400; log remoto denegado403, sin eludirlo ni
cambiar identidad. Anotaciones originales sólo contienen exit101; workflow ahora
publica contexto acotado de fallos como anotaciones preservando el exit original,
sin omitir tests. Diagnóstico37983519690: archivos timezone root-owned modo0777
son inseguros y siguen rechazados. DST usa ahora fixtures TZif2026b con provenance/
SHA capturadas; dos tests nuevos verifican modos022/777, owner distinto, alias,
directorio y tamaño sin modificar datos ni permisos del sistema. Prueba nativa del
lector real protegido continúa obligatoria. No se debilitó el guard ni se omitió
ninguna aserción DST. Reproducción local del comando CI agotó disco por variantes
de Cargo; sólo cachés regenerables obsoletas limpiadas, manifiesto preservado.
Evidencia de diagnóstico y estado terminal en summary.json.

Límites: una ocurrencia,1970..2099, transición explícita o footer POSIX fijo; sin
leap seconds, extrapolación DST, recurrencia, series o calendario de exclusiones.
No scheduler operacional/full/gates/ISO final aceptados. Cgroup escritor continúa
bloqueado por mountreadonly/cgroup.procs no escribible; siete checks Docker del
bloque anterior independientes, no evidencia de attach L400 ni privilegios pedidos.
Alcance maestro íntegro. Siguiente: contrato durable de recurrencia/ocurrencias e
idempotencia con missed policies y autoridades actuales, después integración
operacional/routing steps/pools según plan. Driver cgroup sólo con fixture privado
ya delegado revisado, sin cambios de host para habilitarlo.

## Continuación cloud — presupuestos agregados y aislamiento sintético, 2026-10-09

Partida publicada 11355e599aa2cc0a3c2059bb67a05aeaf1a50cf8, mismo PR17 draft/main,
único worktree; cuatro ramas remotas y puntas permanentes verificadas intactas.
Scheduler v6/metadata v27: L400CHGBUD/L400DSPBUD administran presupuestos optativos
por JOBQ/SBS mediante nombre QSYS, OBJID revisado y *ALL actual. Cambios exigen
CONFIRM(*YES); F4/cancelación comprobados en ambas anchuras. No se altera UID,
permisos, routing publicado ni políticas originales de jobs.

ASMB reserva la suma de límites declarados de clase, no RSS ni enforcement kernel.
Starting/Running/RunningHeld/Ending y Interrupted no reconocido retienen reserva;
ACK explícito libera incertidumbre. Admisión sin política/costo superior falla sin
asignar número. Claim atómico considera ambos ámbitos además de prioridades/cupos;
first-fit conserva el orden entre candidatos elegibles. Reducciones inconsistentes
se rechazan sin escritura; cambiar presupuestos no refresca admisiones previas.
Migración v5 conserva routing/políticas y añade presupuestos vacíos, sin adoptar
identidades ni hacer migración de datos reales.

628 tests Rust (10 nuevos), 1148 checks nativos: 526 spool/budgets, 123 mensajes,
8 núcleo, 484 runtime/PostgreSQL18.6 y 7 aislamiento kernel independiente. Fmt,
Clippy -D warnings, tests/build locked/frozen, scanner y Python pasaron. Fixtures
sintéticos únicamente; pruebas junto al código, construcción agrupada y binarios
reutilizados. Auditoría oficial fresca: Rust1.99, 27/28 directas actuales; excepción
LLVM23/integración LLVM22 documentada; Cargo/locks/pin sin cambios.

Contrato cgroup2 de lectura verifica filesystem real, atributos acotados y política
CPU/memoria/pids; rechaza archivos simulados. Docker privado efímero sin red, rootfs
readonly, UID65534, cap-drop ALL y no-new-privileges prueba pids EAGAIN, throttling y
OOM del hijo designado, todos unidos. No se escriben cgroups ni seguridad del host.
Esto NO certifica un escritor delegado de Linux/400 ni perfil full. Inspección cloud:
/sys/fs/cgroup readonly, cgroup.procs no escribible, UID1000. Validación de attach/
escritor L400 bloqueada hasta disponer de un subárbol cgroup2 privado previamente
delegado con ownership/controllers revisados; no remount ni privilegios añadidos.

Evidencia: output/validation/cloud-resource-budgets-20261009/summary.json,
cgroup-runtime-capabilities.json y cgroup-kernel.json. Commit, bundle, recuperación
independiente, publicación ordinaria y CI exacta quedan registrados en summary.
No gates aceptados ni merge/promoción/tag/release/deploy. F05–F13 conservan todo el
alcance. Revocación histórica sigue sin causa atribuida; nuevas pruebas no la cierran.
Siguiente: integración del driver sólo con fixture ya delegado; mientras tanto,
calendar/timezone/missed policies es bloque independiente, luego routing steps/pools
según dependencias. No sustituir enforcement agregado pendiente por presupuestos.

## Continuación cloud — routing efectivo autenticado, 2026-10-09

Partida 9f1032e5bed357308cbad6e1c5eea4dfc37af5a5 publicada por push ordinario al
mismo PR17 draft/main, SHA remoto exacto, cuatro ramas/permanentes intactas.
[CI37971367733](https://github.com/andrescastiglia/linux400/actions/runs/37971367733)
terminal success Tests + smoke y Build ISO exacta. Autorización actual explícita
incluye publicación normal/CI de checkpoints: la restricción antigua de devolver
cada push al padre quedó superada; no se asumen blockers ni se eluden denegaciones.
Entorno cloud reiniciado disponible, único worktree/checkout limpio de partida;
no andrex, otro equipo, credenciales, cambios operativos/permisos o datos reales.

`*RTGE` v1 creado inmutable por L400CRTRTG con SBS nombre/ID registrado y clase
ID/hash/límites revisados, CONFIRM(*YES), NSS/*ALL SBS/*USE dependencias/*CHANGE
biblioteca. Owner privado nuevo del creador, sin copiar grants ni editar fuente.
L400DSPRTG revisa referencias y derechos actuales; L400DLTRTG revisado ID/hash
CONFIRM retiene por nombre o ID todos los jobs, incluidos terminales/fallidos/ACK.
Reglas unused también retienen clase y SBS; borrarlas primero, sin purge/force.
Operaciones genéricas no mutan rutas. Locks catálogo -> scheduler; sólo journal
crea/elimina objetos, ninguna adopción/registro cruzado inventado.

SBMJOB RTGDTA optativo exige JOBD y binding real. Catálogo completo incluso privado,
selección mínima secuencia exact/ANY por SBS nombre/ID; inválidos/duplicados fallan
cerrados. *USE actual ganadora/clase/SBS/bibliotecas y referencias exactas; sin
fallback. No match y ganadora privada responden unavailable sin revelar existencia
del match. Captura conserva JOBD/contexto/UID/grants; nueva regla sólo afecta
admisiones futuras. Dispatch/CALL revalida regla capturada, clase, NSS, binding y
defaults originales, nunca reselecciona. Namespace ID/hash retenido sustituido
rechaza también nuevos envíos; no refresh de historial ni aceptación de sustitutos.

**618 tests Rust**, seis nuevos del bloque: admisión/old/new, sustitución ID/hash/
clase, borrado/recreación/revisión, invalidación atómica, retención real CLS/SBS
sin jobs y permisos actuales/NSS. **1096 checks nativos**: 481 spool/routing (+54),
123 mensajes, 8 núcleo, 484 runtime/PostgreSQL18.6 sintético. Exact sensible a
mayúsculas y ANY, privado/no fallback/no oracle, UID admitido preservado, restart,
RLIMIT reales1/2, revocación aceptada con denegación antes CALL sin PID/correlación,
retención histórica, genéricos y unused ID nuevo verificados. F4/cancelación ambas
anchuras. Fmt/Clippy/locked frozen workspace userspace tests/build/scanner/Python
pasaron; binarios reutilizados tras cambios sólo de gramática de fixture.

Logs iniciales preservados: visibilidad de helpers Clippy corregida; unit detectó
adopción de ruta sustituida y se endureció el guard histórico; aserciones kernel
mantienen índices15/16 literalmente y RTGE17/v2.4 rechazo. Tres fallos nativos de
fixture por gramática incompleta OBJTYPE/AUT y RVK AUT(*USE) no admitido; se corrigió
a contrato AUT(*ALL), sin debilitar pruebas ni afirmar revocación de un rechazo.
Falla histórica de revocación sigue no atribuida, distinta de estos errores.

Scheduler v5/metadata v26; tipo compartido añadido como índice17, contrato kernel
v2.5. VM histórica v2.3 no lo califica; loader v2.4 se rechaza, no status fake/attach
ni full certificado. Auditoría oficial fresca Rust1.99 y27/28 directas actuales,
excepción LLVM23 frente a integración LLVM22 documentada; Cargo/locks/pin idénticos.
Evidencia/SHA/CI terminal/recovery final:
output/validation/cloud-effective-routing-20261009/summary.json. Respaldo working
previo preservado; commit/bundle final independiente y evidencia con checksums.

IBM403 respetado, sin compatibilidad IBM no probada. Sigue L400 ASCII1..80,
exact/ANY, secuencia1..9999, executor CALL acotado, no pools/routing steps/QCMD/
CMPPOS/RTGDTA*JOBD/transfer/control activo de reglas. Alcance maestro F05–F13 íntegro.
Siguiente bloque: recursos agregados por cola/subsistema y contratos de capacidades
cgroups, sin certificar aplicación full desde dev; después calendar/missed policies
y routing-step/pools/operación instalada según dependencias del plan. No gates/ISO
final aceptados, merges/promociones/tag/releases/deploy o datos reales.

## Continuación cloud — contrato durable de routing, 2026-10-09

Partida real 5ff9d0331a59e02890dfe941e0de76017891b43a, checkout limpio y único
worktree, remoto coincidente y PR17 OPEN/draft/main; cuatro ramas, permanentes
sin mover. PR16/64ebd91 son antecedentes ya superados, no se revierte progreso.
Cloud exclusivamente; .agents/skills ausente. Docker 28.4 y las dos imágenes
existentes confirmados mediante consulta inocua. No credenciales/permisos/red
persistente cambiados ni operación real. Una creación de proceso falló por
transporte; read-only inmediato confirmó cambios esperados y ausencia de archivos
de evidencia pendientes antes de continuar, sin mutaciones repetidas a ciegas.

Nuevo contrato interno scheduler::routing: selección por mínima secuencia del
catálogo completo, exact/ANY, coincidencia nombre e ID del subsistema. Duplicados,
catálogo inválido y falta de match rechazan; autoridad de ganadora denegada no
permite fallback ni revela payload privado. Captura inmutable de regla ID/hash,
datos, subsistema y clase/límites; sin modificación de JOBD/contexto/grants. No
refresh de policy capturada; revalidación sólo de la regla capturada y autoridad
actual, no nueva selección. **No comandos ni routing efectivo de SBMJOB todavía**:
el servicio rechaza policies de routing antes de CALL, probado expresamente.
Este bloque habilita el contrato, no completa routing ni ningún gate F05.

Scheduler v5 añade routing opcional omitido en policies anteriores. Migración v4
conserva historial/identidades/contexto/policies sin inventar rutas; intentos
activos siguen Interrupted según recuperación existente. Versiones 1..4 no pueden
atribuirse routing. Binding ausente/sustituto rechaza admisión sin consumir número
ni escribir snapshot. No stores reales migrados; metadata v25/kernel v2.4 intactos.
Once tests nuevos cubren orden/exact/ANY, no fallback/leak, captura, cambio futuro,
recuperación, IDs/hashes/clase/límites/autoridad, denegación atómica y compatibilidad.
612 tests Rust y **1042 checks nativos** (427 spool/lifecycle, 123 mensajes,
8 núcleo, 484 runtime/PostgreSQL18.6 sintético) pasaron;
fmt/Clippy/build/scanner locked/frozen pasaron. Primeros seis
fallos CLI atribuibles a env.sh exportando socket runtime inactivo: Connection
refused. Suite completa con variables de runtime limpiadas pasó; logs iniciales
preservados. Dos fallos Clippy de tests corregidos sin suppressions. Esto es
independiente de la falla histórica de revocación, que sigue no atribuida.

Auditoría oficial fresca: Rust1.99, 27/28 directas actuales; llvm-sys231 continúa
incompatible con integración LLVM22 documentada. Inputs manifests/locks/pin byte
idénticos a partida. Evidencia y resumen final en
output/validation/cloud-routing-contract-20261009/. IBM403 del bloque previo se
respeta; secuencia 1..9999/datos ASCII 1..80/exact/ANY son contrato L400, sin
compatibilidad IBM certificada. Pools, routing steps, QCMD y semántica IBM restante
continúan pendientes junto al plan maestro F05–F13 intacto.

Próximo bloque: catálogo/lifecycle inmutable de reglas, retención por historial y
CLS/SBSD, comandos revisados, opt-in RTGDTA y revalidación autenticada bajo lock;
probar ejecución nativa con RLIMIT, revocación, cambios de reglas y restart. Luego
recursos agregados/cgroups y calendar/missed policies. No full/ISO final aceptado.
Checkpoint local revisable y bundle recuperable antes de publicación nueva; el
padre gestiona publicación/autorización y CI exacta. No merge/promoción/tag/release/
deploy ni cambios de permisos. No asumir acceso de escritura por lecturas remotas.

## Continuación cloud — revisiones inmutables de definiciones, 2026-10-09

Partida 5f131d928485aa5b0426df97f944473cedee5a86, checkout y remoto coincidentes,
PR17 OPEN/draft/main, cuatro ramas; ninguna modificación posterior/concurrente.
[CI 37874016561](https://github.com/andrescastiglia/linux400/actions/runs/37874016561)
terminal success exacta Tests + smoke/Build ISO. Entorno reiniciado disponible:
ejecución real 17:14:36 UTC confirmó archivos y SHA ante avisos de desconexión;
una creación de proceso falló por transporte, read-only confirmó cero mutaciones
antes de repetir. Docker 28.4 y dos imágenes existentes disponibles por consultas
inocuas; sólo pruebas efímeras sintéticas sin red. Respaldo working tar preservado.

L400REVCLS/L400REVJOBD crean objeto nuevo y lineage `previous` con ID/hash exactos
revisados, CONFIRM(*YES), *USE actual de origen/dependencias y *CHANGE destino.
No overwrite, owner/grants copiados, cambio de source, refresh de jobs ni purge.
CLS v2/JOBD v3 requieren ancestor DefinitionRef; versiones previas conservan bytes.
Lineage es provenance, no dependencia ejecutable ni concesión de autoridad del
ancestro. Scans de catálogo completo retienen ancestros por nombre o ID, sin
exponer payload privado; descendientes unused deben eliminarse primero y todo
historial sigue retenido. Queue/class heredados no se refrescan: cambios requieren
JOBQ/QUEUEID o CLS/CLSID/CLSDIGEST explícitos revalidados; v1 sólo mediante copia
nueva con JOBQ/QUEUEID revisados. No registro/adopción de asociaciones sustitutas.

601 tests Rust, siete nuevos; **1042 checks nativos** (427 spool/lifecycle,
123 mensajes, 8 núcleo, 484 runtime/PostgreSQL 18.6 sintético), primera corrida
completa sin fallos. F4 revisiones/cancelación probado en ambas anchuras. Formato/Clippy/userspace-all-targets tests/build
locked/frozen/scanner pasaron. Primera Clippy pidió patrón de rango 1..=3;
corregido sin suppressions, log conservado. Sondas nativas/SHA/CI terminal y
recuperación final en output/validation/cloud-definition-revisions-20261009/summary.json.
Auditoría oficial fresca Rust1.99/27 de28 directas actuales, LLVM231 incompatible
con soporte LLVM22 actual documentado; sin downgrade/manifests/locks/pin cambiados.
Falla histórica de revocación sigue no atribuida por respuesta original ausente;
ninguna suite posterior verde explica su causa. No riesgo actual de bypass
observado en las comprobaciones de autoridad/owner/revisión; no certificación full.

Siguiente bloque técnico: contrato de routing y selección efectiva de entradas
sin refrescar admisiones, antes de agregados/cgroups y calendar/missed policies.
Plan F05–F13 íntegro, ningún gate/full/ISO final aceptado ni migración real.
Mantener publicación ordinaria de checkpoints verificados al mismo PR17 draft,
CI exacta y cuatro ramas; sin merge/promociones/tag/release/deploy ni cambios
operativos reales/credenciales/seguridad/permisos.

## Continuación cloud — JOBD→JOBQ por identidad, 2026-10-09

Partida a8e6849b27117dc4d2b7d6596d7d7ff832f4f692 publicada ordinariamente al mismo
PR17 OPEN/draft, sin mover permanentes ni crear ramas. CI
[37872611234](https://github.com/andrescastiglia/linux400/actions/runs/37872611234)
terminal success Tests + smoke y Build ISO exacta; recuperación bundle/GitHub,
fsck/ocho hashes y checksums verificados. La autorización vigente incluye publicar
checkpoints verificados y su CI exacta; no pausas por bloque ni merges/promociones.

Nuevo JOBD payload v2 captura queue_id persistente QSYS/*JOBQ con *USE actual;
no fallback inode, alias/ID malformado/sustituto. Display/admission y CALL verifican
la dependencia por defecto aun si JOBQ explícito apunta a otra cola autorizada.
La asociación de ejecución conserva su QueueBinding independiente vigente.
V1 no migra ni sintetiza IDs: consulta/borrado seguro siguen; envíos nuevos se
rechazan incluso dentro de otro job. Los ya admitidos sólo pueden lanzar si su
policy/hash original y binding durable prueban exactamente la cola por defecto.
Override legacy de otra cola no prueba ese default y falla sin CALL. Crear un
JOBD v2 bajo otro nombre en vez de modificar definiciones/historial retenidos.
El scan retiene JOBQ por nombre o ID v2 y por nombre conservador v1.

**594 tests Rust**, cinco nuevos, formato/Clippy/userspace-all-targets build
locked frozen/scanner pasaron; **1001 checks nativos** (386 spool/lifecycle,
123 mensajes, 8 núcleo, 484 runtime/PostgreSQL 18.6 sintético). Todas las sondas
pasaron a la primera. Auditoría oficial del bloque previo reutilizada con inputs
Cargo/locks/pin byte-idénticos: Rust1.99, 27/28 directas, excepción LLVM vigente.
Cinco unit tests importantes junto al código; fixture offline sólo con marcador
sintético y lease Scheduler exclusiva, servicio detenido, objetivo Queued único,
para modelo de payload v1/policy original/binding v4. Sin migraciones reales.
Formato/Clippy/tests/build/scanner y sondas nativas, SHA/CI/evidencia final se
registran en output/validation/cloud-jobd-queue-identities-20261009/summary.json.
Clippy inicial pidió collapsible_if, corregido sin suppressions; log preservado.
La falla histórica de revocación sigue sin respuesta original ni atribución
exacta; no se cierra por ninguna suite posterior verde. No bypass de autoridad
actual observado: el riesgo de identidad de defaults por nombre queda bloqueado
por v2 y denegación de nuevas admisiones v1. Scheduler v4/metadata v24 intactos.
Mantener F05–F13: edición versionada, colas fuera de QSYS/routing, recursos
agregados/cgroups/periodicidad y operación instalada; ningún gate/full aceptado.

## Continuación cloud — lifecycle JOBD/CLS, 2026-10-09

Partida f668fe090bc948f541ed814c343ce514edfabb51, reconciliación legacy publicada
WIP PR17. CI [37870955374](https://github.com/andrescastiglia/linux400/actions/runs/37870955374)
terminal success Tests + smoke/Build ISO exacta. Bundle legacy recuperado en clone
independiente/fsck/ocho hashes; bundle y evidencia tar/checksums preservados.

L400DSPDEF revisa ID persistente/hash del payload; L400DLTJOBD/L400DLTCLS exigen
revisión exacta, CONFIRM(*YES), *ALL actual del objeto y *CHANGE de biblioteca.
Sin identidad persistente no se admite definición ni fallback inode. Catálogo
write → mutex scheduler mantiene todas las referencias por nombre o ID del
historial durable, incluso terminal/legacy reconocido. CLS conserva dependencias
JOBD de todo el catálogo; scan incompleto/corrupto/alias impide probar ausencia.
Sólo objetos sin referencias se borran mediante journal, sin modificar scheduler,
replay/purge/overwrite/adopción. Metadata v24 con F4 confirmation *NO.

589 tests Rust, cinco nuevos, formato/Clippy/build locked frozen/scanner pasaron.
El fallo inicial de borrow temporal en fixture quedó conservado y corregido
capturando el valor del snapshot bajo mutex. La primera sonda completó el lifecycle
y luego falló por reutilizar una variable de otro test; variable específica
corregida, log preservado, sin relajar assertions. Pruebas nativas: **980** checks (365 spool/lifecycle, 123 mensajes, 8 núcleo,
484 runtime), incluyendo PostgreSQL 18.6 efímero sintético. Evidencia final
en output/validation/cloud-definition-lifecycle-20261009/summary.json;
no afirmar aceptación de gates/full por estas sondas dev. Mantener el master
completo F05–F13: referencias JOBD→JOBQ por ID/versionado, bibliotecas/routing,
recursos agregados/cgroups/periodicidad siguen pendientes. La respuesta histórica
de revocación sigue sin atribución exacta; la condición suficiente CPF3202 está
reproducida/corregida, sin evidencia de acceso posterior a revocación confirmada.
Auditoría oficial fresca: Rust1.99, 27/28 directas actuales, excepción LLVM vigente,
inputs Cargo/locks/pin byte-idénticos; no latest global ni full certificados.
Commit/bundle local listo para revisión/publicación por el padre; no nuevo push
de este bloque ni CI remota afirmada. Sin migraciones reales, promociones/merge/
tag/release/deploy ni cambios de host.

## Continuación cloud — reconciliación legacy explícita, 2026-10-09

Partida 50843b39ec87fb8d3e9c6e5eebcb6f6935998cb8, vista de consulta publicada en
PR 17 OPEN/draft. [CI 37868843166](https://github.com/andrescastiglia/linux400/actions/runs/37868843166)
success exacta Tests + smoke/Build ISO. Bundle registry y tar/checksums verificados,
clone bundle y GitHub/fsck/doce hashes; cuatro ramas remotas, permanentes sin mover.

[D05](../architecture/D05-durable-scheduler.md)/[CONSOLE](../CONSOLE.md): RCVJOB
sigue exigiendo identidad admitida y *ALL JOBQ; no bypass por objetos sustitutos.
L400DSPLEG/L400RCVLEG son extensiones explícitas distintas: propietario histórico
UID/perfil real **y** *ALL actual de QSYS regular/persistente. Otro propietario,
aunque tenga *ALL de todo el catálogo actual, no obtiene control ni revisión.
NSS/guard/recovery/cancelación y locks vigentes. REVIEW cubre registro completo y
LIBID actual; CONFIRM(*YES) y revisión exacta requeridos. Proceso registrado
vigente impide reconocer. Sólo resultado cambia a InterruptedAcknowledged; job
Interrupted, binding ausente, contexto/policy/cola/historial/PID permanecen.
Sin señales, replay, reencolado, identificación histórica inventada ni purge.
No se acepta como prueba automática de ausencia de lanzamientos, descendientes o
efectos: la revisión del operador sigue requerida, incluso NOT_CURRENT/UNRECORDED.

**584 tests Rust**, cinco nuevos. Formato/Clippy userspace-all-targets/build frozen/
scanner pasaron; sdk compartido usado por sondas con peers reales, schema v23.
Fixture offline sólo con marcador sintético y lease exclusiva de Scheduler,
servicio detenido; simula v3 sin bindings, conserva ownership/policy/sequence,
recupera Interrupted y verifica roles/revisión/cambio único/restart/nuevo dispatch.
Resultados finales/SHA/CI terminal en
output/validation/cloud-legacy-recovery-20261009/summary.json.

Fallos conservados: formatting LowerHex no implementado por output SHA-2 estable
actual; sustituido por helper digest existente, sin downgrade/deps nuevas. Fixture
Starting+PID era transición inválida; caso conocido usa Running+PID antes de crash,
manteniendo la prohibición de reconocer proceso vigente. Ningún test deshabilitado,
assertion de acceso/replay/persistencia relajada o retry escondido. Sólo cuatro
archives .a hashed obsoletos regenerables removidos para espacio, con hashes/manifest;
dos más recientes, SDK público, rlibs/binarios, fuentes/commits/bundles/evidencia
preservados. Auditoría oficial/manifests intactos, excepción LLVM/plataforma vigente.
La falla histórica inicial de revocación sigue sin atribución exacta por falta de
respuesta original; condición suficiente reproducida/corregida y trazas nuevas.

Siguiente bloque independiente: lifecycle/referencias JOBD/CLS conservando todas
las dependencias históricas y sin overwrite/purge, con IDs/hash/confirmación y
journal. Persisten bibliotecas/routing/recursos agregados/cgroups/periodicidad y todo
F05–F13; no migración real, promociones/merge/tag/release/deploy ni gates/full.

## Continuación cloud — vista autenticada de registro, 2026-10-09

Partida 9fa7c10869e4be82751878bb7ad6a383031feeaf, aislamiento de contención antes
de ampliar funciones. [CI 37867375542](https://github.com/andrescastiglia/linux400/actions/runs/37867375542)
success exacta Tests + smoke/Build ISO. Bundle revocation-contention y evidencia/
checksums verifican recuperación en clone del bundle y clone GitHub, fsck/cinco
hashes. PR 17 sigue OPEN/draft; tres permanentes intactas y única rama adicional.
La respuesta histórica ausente sigue sin atribución exacta, aunque la condición
controlada CPF3202 quedó reproducida/corregida. No se cierra por runs posteriores.

[D05](../architecture/D05-durable-scheduler.md) y [CONSOLE](../CONSOLE.md):
L400WRKSBS/L400DSPSBS muestran sólo asociaciones registradas por ID verificable,
autoridad vigente/NSS y QSYS regular. Cola visible requiere JOBQ/SBSD matching;
contador no revela colas excluidas. No contexto/cuerpo/history de jobs, cambios,
importación legacy, adopción de objetos nuevos ni reconocimiento de incertidumbre.
OBJID opcional revisado en detalle; TUI lo captura en selección/refresco, valida
schema y relación entre tablas, limpia datos al denegar/cambiar identidad y nunca
hace fallback local. F5/Enter/F12/F3/F1 mantienen navegación de consulta.
Estado/MAXACT son settings durables, no recursos ocupados. Metadata v22, sin tipos
ni policy/guard/kernel nuevos.

**579 tests Rust**, ocho nuevos; formato, Clippy userspace-all-targets, build
locked/frozen y scanner pasaron. Evidencia nativa final/SHA/CI terminal en
output/validation/cloud-batch-registry-20261009/summary.json. Fallos iniciales
conservados: fixture asumió held y ahora lo establece con HLDJOBQ; fake protocol
agregó handshake que el cliente compartido no manda; comprobación del ID quoted
se corrigió a parseo semántico exacto de SBS/OBJID. No assertion de autoridad,
reemplazo, relación o borrado de cache debilitada; ningún test deshabilitado.
Auditoría oficial Rust/directas del bloque inmediatamente anterior reutilizada
con manifests/locks/pin idénticos; no se afirma latest global de plataforma.

Siguiente bloque: reconciliación explícita de legacy sin identidad histórica y
lifecycle/referencias JOBD/CLS. Mantener RCVJOB sin bypass por *ALL de sustitutos;
ninguna consulta actual inventa identidad pasada ni prueba ausencia de efectos,
procesos desconocidos o descendientes. Routing, recursos agregados/cgroups,
periodicidad y todo F05–F13 siguen íntegros. Sin migraciones reales, promoción,
merge/tag/release/deploy ni gates/full/ISO final aceptados.

## Continuación cloud — revocación y contención, 2026-10-09

Partida 906576a3d1280f2b737431b497e10d4ff8d0a02a, PR 17 OPEN/draft y
[CI 37865406060](https://github.com/andrescastiglia/linux400/actions/runs/37865406060)
success Tests + smoke y Build ISO. Cloud retomado limpio, bundle y trece hashes
verificados en worktree y dos clones; permanentes intactas, una sola rama adicional.

Antes de ampliar funciones se aisló una condición suficiente para el fallo previo:
GRTOBJAUT/RVKOBJAUT hacía try_write una sola vez; un lector breve del catálogo
provoca CPF3202 sin ejecutar el cambio. La regresión controlada mantuvo un read
lock durante una solicitud única de revocación y falló antes del ajuste con ese
código exacto. No hubo seed aleatoria ni retry de comandos. Esto **no identifica
con certeza la respuesta histórica**: su log sólo guardó la assertion, sin código,
respuesta, seed o tiempos precisos. Originales, hashes y mtimes preservados en
output/validation/cloud-revocation-contention-20261009/historical-provenance.json;
no se reconstruyen esos datos por suposición ni se cierra el fallo por runs que pasan.

El servicio ahora arbitra hasta un segundo antes de ejecutar una sola vez el cambio
de autoridad; no repite efectos. Tras obtener exclusión revalida cancelación,
guard/recovery y autoridad vigente. Timeout CPF3202 indica no ejecución y conserva
los derechos anteriores; lock poisoned/cancelación fallan explícitamente. Tres
regresiones comprueban lector breve, contención prolongada sin mutación y revocación
de autoridad del solicitante antes de ejecutar. La última fixture inicial usó owner
con autoridad implícita y falló por esa premisa; corregida a peer NSS NOBODY no-owner,
sin debilitar la comprobación de denegación. Clippy detectó Err Response grande;
corregido a tuple estática, sin silenciar lint. Todos los logs iniciales conservados.

Riesgo observado: un cambio rechazado deja vigentes los derechos anteriores; debe
ser tratado como revocación no realizada. No hay evidencia aquí de acceso tras una
revocación **confirmada** ni de entrega indebida. Saturación/operación larga aún puede
agotar el plazo; no se promete prioridad global ni starvation-free. La sonda nativa
conserva fuente hash/argv/orden fijo, timestamp UTC y tiempos monotónicos por comando,
respuestas completas incluso negativas, UUID de aislamiento y salida del daemon.
No se usa retry para esconder contención ni se relajan assertions de revocación.

Formato, Clippy userspace-all-targets, build locked/frozen/scanner y **571 tests
Rust** pasaron. Sonda completa nativa de mensajes: **123 checks**, incluidos peer
real/espera batch/revocación/metadata denegada; 439 comandos y 461 respuestas con
tiempos guardados. Spool **300** y core inquiry **8** también pasaron. El resumen
incluye el resultado final del runtime/toolchain, sin trasladar pruebas dev a full.
Auditor oficial Rust 1.99/27 de 28 directas actualizado; excepción LLVM vigente,
sin manifests/locks/pins ni bypass de fuentes de plataforma 403.

Resultados/SHA/CI terminal y límites se registran en
output/validation/cloud-revocation-contention-20261009/summary.json. Próximos bloques
siguen siendo vista de registro de subsistemas, reconciliación legacy y lifecycle
JOBD/CLS; el alcance completo F05–F13 permanece abierto. Sin migración real,
promoción/merge/tag/release/deploy ni aceptación de gates/full.

## Continuación cloud — lifecycle JOBQ/SBSD explícito, 2026-10-09

Partida 6c1b093f59d6bfb423e4d29b7898d8bd88679b3e, identidad de asociaciones
publicada en PR 17 OPEN/draft y [CI 37863177677](https://github.com/andrescastiglia/linux400/actions/runs/37863177677)
success exacta Tests + smoke y Build ISO. Bundle identities/evidencia/checksums,
clones cloud independientes/fsck/nueve hashes verificados. develop/testing/main
sin mover, misma única rama adicional; sin trabajo concurrente ajeno.

[D05](../architecture/D05-durable-scheduler.md) y [CONSOLE](../CONSOLE.md):
L400CRTSBSD/L400CRTJOBQ crean catálogo privado journaled con ID nuevo y sin registro.
L400ADDSBSD/L400ADDJOBQE exigen IDs revisados, *ALL de objetos/*USE y *CHANGE de
biblioteca/NSS, y registran detenido/retenido con MAXACT(1..64) en decisión durable
única. L400RMVJOBQE/L400RMVSBSD retiran sólo cola retenida/subsistema detenido sin
refs; namespace queda intacto. L400DLTJOBQ/L400DLTSBSD requieren registro ausente,
ID revisado y CONFIRM(*YES), sin purge. Todas las fases bajo catálogo write →
mutex scheduler, guard y ausencia de recovery/cancelación. QBATCH/QBATCHSBS
bootstrap protegidos; sin USER/owner/path override, overwrite o adopción.

No transacción conjunta entre stores ni registro automático: recovery entre
crear/registrar o retirar/borrar conserva objeto no operativo y requiere fase
explícita revisada. Todo historial de job bloquea detach/delete, incluso terminal;
JOBD dependientes en cualquier biblioteca también bloquean por nombre legacy de
cola, conservadoramente. Payload/schema/alias inseguro impide probar ausencia;
error no revela valores privados. IDs duplicados de registry rechazados. F4 v21;
la ABI C CRTJOBQ/DLTJOBQ con runtime configurado no tiene fallback local ni tras
error; las rutas históricas unconfigured trusted no son autoridad del servicio.

**568 tests Rust**, ocho nuevos. Formato, Clippy workspace userspace-all-targets,
build frozen/scanner pasaron; el único ejemplo F4 cambiado después se formateó,
lintó y reconstruyó focalmente, reutilizando servicio/SDK intactos. **915 checks
nativos** finales: 300 spool/writers/UI/FFI/JOBD-CLS/IDs/lifecycle (57 adicionales),
123 mensajes, ocho inquiry core y 484 runtime/toolchain/PostgreSQL 18.6. Peers reales,
fases/restart, job efectivo por cola/subsistema nuevo sólo tras start/release,
historial y JOBD conservados, empty detach/delete/recreate con ID distinto,
C API socket ausente sin alterar namespace local. Capturas F4 80×24 y 132×27
inspeccionadas: OBJID/SBSID/default MAXACT presentes; F12 deja snapshot byte-idéntico.
QSYSOPR metadata/permisos byte-idénticos. Polling no contado.

Primera sonda intentó DSPCMD, no disponible por runtime; corregida para formulario
TUI F4 real, no endpoint inventado ni test deshabilitado. Fallo inicial de formato
del nuevo ejemplo conservado/corregido; ninguna assertion relajada. Primera falla
intermitente de revocación del bloque anterior sigue sin causa confirmada; logs
preservados, repetición completa actual de mensajes pasó. Auditor oficial actual
Rust 1.99/27 de 28 directas latest compatible, excepción LLVM documentada; no
manifests/locks/pin cambiados ni fuentes de plataforma 403 eludidas. No califica
paquetes de plataforma como latest ni kernel/full desde dev.

Evidencia/SHA/publicación/CI terminal en
output/validation/cloud-batch-lifecycle-20261009/summary.json; bundle previsto
/workspace/linux400-cloud-batch-lifecycle-20261009.bundle y tar/checksums asociados,
recuperación independiente cloud. Siguiente bloque: vista read-only/UI del registro
subsystems/colas y lifecycle/referencias de JOBD/CLS con IDs de dependencias;
reconciliación operacional de identidades legacy, otras bibliotecas, routing,
recursos agregados/cgroups, periodicidad, mensajes/data areas/spool/writers
operacionales y F05–F13 siguen íntegros. Sin promoción/merge17/tag/release/deploy,
migraciones reales, credenciales/permisos persistentes o gates/full/ISO final aceptados.

## Continuación cloud — JOBQ/SBSD por identidad, 2026-10-09

Partida 87ec253a0c939eb57fd6d91e63dd638714f1cfa3, PR 17 OPEN/draft,
[CI 37861354011](https://github.com/andrescastiglia/linux400/actions/runs/37861354011)
success exacta. Remotas develop/testing/main intactas y única adicional
wip/cloud-f05-writers-2026-10-08; checkout cloud sin cambios ajenos.

[D05](../architecture/D05-durable-scheduler.md): schema v4 registra IDs persistentes
JOBQ/SBSD separados de settings. SBMJOB captura vínculo en su decisión única;
NSS, tipo, alias/hardlink, xattr persistente, biblioteca y derechos vigentes se
revalidan en comandos/binding y cada CALL. No inode fallback ni refresh/adopción
al reabrir. Sustitución antes de ejecutar → LaunchError/Failed sin proceso ni
sesión. Owner conserva historia, pero correlation/wait falla y *ALL de objeto
reemplazado no otorga administración histórica. No mata retroactivamente un CALL
ya lanzado. Registro pinned no cambia IDs ni asociación, incluso tras historial
terminal. DLTOBJ/RNMOBJ genéricos siguen sin permitir JOBQ/SBSD.

v1/v2 válidos sin policy y v3 con policy opcional conservan secuencia, contexto,
estados y referencias; no inventan IDs de jobs anteriores. Bindings legacy se
rechazan. Pendiente legacy sin identidad falla antes de lanzar; intentos inciertos
permanecen Interrupted/bloqueo y no hay aún reconciliación operacional segura de
referencias ausentes. No se opera catálogo real. Startup con catálogo incompleto
se permite; batch requiere objetos e IDs válidos, sin crearlos automáticamente.

**560 tests Rust**, seis nuevos; formato, Clippy userspace-all-targets, build
locked-frozen/scanner pasaron. **858 checks nativos** finales: 243 spool/writers/
UI/FFI/JOBD-CLS/IDs (46 adicionales), 123 mensajes, ocho inquiry core y 484 runtime/
toolchain/PostgreSQL 18.6. Peers 1001/65534/0, ambas sustituciones tras restart,
no administración ni nuevas decisiones desde objeto reemplazado, Failed antes de
proceso y siguiente recovery sin replay. Fixture offline sólo cambia held con
daemon detenido y restaura IDs sintéticos; no catálogo real. QSYSOPR metadata y
permisos byte-idénticos. Polling no se cuenta.

Errores iniciales import MetadataExt/edición de script y warning Clippy corregidos;
regresión real de startup vacío/incompleto corregida sin deshabilitar tests.
Primera sonda mensajes falló revocación sin registrar respuesta completa; logger
mejorado y repetición íntegra pasó 123 checks, sin retries/filtros/permisos ni
assertions relajadas. Causa del primer fallo no confirmada; logs conservados para
seguimiento, no gate operacional aceptado. Auditor oficial revalidó Rust 1.99 y
27/28 directas latest estable; excepción LLVM y límites de plataforma intactos,
sin manifests/locks/pin cambiados. Evidencia/SHA/publicación/CI terminal y hashes
al cerrar en output/validation/cloud-batch-identities-20261008/summary.json.

Bundle previsto /workspace/linux400-cloud-batch-identities-20261009.bundle,
evidencia/checksums asociados y recuperación cloud independiente. Próximo bloque:
lifecycle coordinado JOBQ/SBSD namespace/registry con journal, refs activas e
históricas, asociaciones/recuperación/concurrencia. Sigue pendiente procedimiento
operacional para identidades legacy ausentes, recursos agregados/routing/cgroups,
periodicidad, mensajes/data areas/spool/writers operacionales y F05–F13. Kernel
policy v2.4 no cambió; sin attachment/full/gates/ISO final aceptados. Sin nuevas
ramas, promoción, merge17, tag/release/deploy o cambios persistentes del host.

## Organización permanente de ramas, 2026-10-08

Regla de Andrés incorporada en AGENTS.md y [BRANCHES](../BRANCHES.md): develop,
testing, main permanentes y como máximo una rama remota adicional con PR activo.
Verificación real: las tres existían; sus SHA permanecen respectivamente
9d4bc15345dc9cb973305532b9b30f129db8af7a,
ac330e029b297bd69efc23c33f6cfe6bd9bd7a2f y
07226f9723f18c8327e992be8f1ae3f6d02a1912. Única adicional:
wip/cloud-f05-writers-2026-10-08, PR 17 OPEN/draft/base main. No promoción,
sincronización, retarget o merge inferidos.

Retirada ordinaria exclusivamente de wip/local-recovery-2026-10-08: tip
8d6f19aba5d9be19f94f6e07edd276c061a7e49f íntegro en main, cero commits únicos,
PR 16 MERGED. Bundle completo previo, clone independiente/fsck y todos los tips
verificados; heads locales existentes conservados. Primer intento de bundle con
tracking refs inexistentes falló sin borrar nada; corregido mediante --all y
verificación de presencia de cada SHA. Respaldo previo independiente:
/workspace/linux400-cloud-branch-structure-before-20261008.bundle. Evidencia,
mapa antes/después, recuperación y CI exacta del cierre en
output/validation/cloud-branch-structure-20261008/. No force, cambios de permisos,
credenciales, tag/release/deploy ni protección. Workflows históricos de snapshots
permanentes documentados para revisión antes de cualquier promoción.

Este bloque sólo cambia instrucciones/documentación: fuentes idénticas a
ab9a7368c4a777a33e4ea8e5214252c81374d454, reutilizando pruebas 554 Rust de
7f01e14 y 812 nativas de 0440be0 con atribución original. Cierre documental
ab9a7368 tuvo CI 37860138074 success exacta. Próximo bloque sigue lifecycle
JOBQ/SBSD y asociaciones por identidad; alcance F05–F13, full y gates pendientes
se conservan íntegros. Continuar en la misma rama/PR, sin duplicación remota.

## Checkpoint documental JOBD/CLS y política v2.4, 2026-10-08

Implementación `0440be00c0400ef492ba48a4f2eaaa1cebb8393d`: **553 tests Rust y 812 checks nativos** finales; [CI 37858694513](https://github.com/andrescastiglia/linux400/actions/runs/37858694513) success exacta Tests + smoke y Build ISO. Ajuste de frontera `7f01e14a91e6ab2cee74050d884ee328625ea508`: **554 tests Rust**, formato/Clippy userspace-all-targets/build frozen/scanner y [CI 37859498331](https://github.com/andrescastiglia/linux400/actions/runs/37859498331) success exacta. Guard v2.4 rechaza loader declarado v2.3, sin calificación de attachment/proveniencia/full. Ambos bloques publicados en PR 17 OPEN/draft, con bundles/evidencia/checksums y recuperaciones independientes cloud verificadas; versiones oficiales/excepciones y manifiestos intactos documentados abajo.

Este commit sólo corrige README eBPF a contrato v2.4 y guarda CI terminal en checkpoint. Árbol de fuentes/scripts/manifests/locks idéntico a `7f01e14`; reutiliza sus binarios y checks de contrato, y conserva la atribución nativa al SHA `0440be0`, sin afirmar repetición o aceptación full. CI exacta del HEAD documental y comprobación de igualdad quedan en `output/validation/cloud-job-checkpoint-20261008/summary.json`; bundle `/workspace/linux400-cloud-job-checkpoint-20261008.bundle`, evidencia tar/checksums asociados. Clonar rama WIP desde bundle en checkout cloud nuevo y verificar SHA/fsck/hashes. Copias anteriores preservadas.

Siguiente bloque independiente: lifecycle autenticado JOBQ/SBSD, asociaciones por identidad y refs/control/recovery/concurrencia. Clases acotadas no completan recursos agregados/cgroups, routing, prioridad de ejecución/tiempos, jobs largos/periódicos, MSGF/RCVMSG/data areas, spool/writers operacionales ni F05–F13. Sin cambios de host/credenciales/permisos, catálogo real, merge 17, tag/release/deploy, instalaciones/migraciones reales o gates/full/ISO final aceptados.

## Continuación cloud — frontera de política JOBD/CLS, 2026-10-08

JOBD/CLS publicado en `0440be00c0400ef492ba48a4f2eaaa1cebb8393d`, PR 17 draft, [CI 37858694513](https://github.com/andrescastiglia/linux400/actions/runs/37858694513) success exacta tests/smoke + ISO. Bundle/evidencia/checksums de ese bloque y recuperación independiente/fsck/15 hashes verificados; checkout cloud limpio al iniciar el siguiente bloque.

Los nuevos tipos requieren distinguir el contrato de allowlist: L400_POLICY_VERSION pasa a **v2.4**. Servicio y loader compilados comparten versión; guard rechaza status v2.3 aunque identidad/catálogo/UID/estado coincidan. Test adicional comprueba ese rechazo y los dos tipos al final sin desplazar índices. Es prueba userspace de contrato, no attachment/kernel, proveniencia del binario ni aceptación full. La verificación histórica VM v2.3 se conserva y no se transfiere a v2.4. No se opera/instala loader real ni modifica configuración, credenciales o permisos.

**554 tests Rust** (un test nuevo), formato/Clippy userspace-all-targets/build frozen/scanner pasaron. Validación y SHA/CI exactas en `output/validation/cloud-job-policy-boundary-20261008/summary.json`. Pruebas del workspace incluyen ejecución nativa unitaria de límites; regresión de 812 checks de rutas JOBD/CLS/dev pertenece a `0440be0` y se reutiliza como evidencia de ese bloque, sin renombrarla como ejecución de este HEAD. Rutas dev/nativas no cambiaron en este ajuste de handshake exclusivo del guard; no se repiten sondas de producción/kernel. Auditoría oficial de Rust/direct crates del bloque inmediatamente previo se reutiliza con manifests/locks/pin idénticos y excepciones documentadas.

Bundle previsto `/workspace/linux400-cloud-job-policy-boundary-20261008.bundle` con evidencia tar/checksums; recuperar mediante clone de rama WIP, bundle verify/fsck/SHA/hashes. Pendientes JOBQ/SBSD lifecycle/asociaciones por identidad, recursos agregados/cgroups/routing y resto F05–F13 siguen íntegros. No merge 17, tag/release/deploy, migraciones reales ni gates/full/ISO final aceptados.

## Continuación cloud — JOBD y clases acotadas, 2026-10-08

Partida exacta `9506edbbcfe1e740353cf9e52d00c32846117212`, PR 17 draft publicado y [CI 37856274097](https://github.com/andrescastiglia/linux400/actions/runs/37856274097) success tests/smoke + ISO. Checkout cloud único en `wip/cloud-f05-writers-2026-10-08`, limpio al empezar, sin trabajo concurrente ajeno ni otro equipo. Publicación ordinaria y CI autorizadas; no merge 17 ni tag/release/deploy.

[D05](../architecture/D05-durable-scheduler.md): L400CRTCLS/L400DSPCLS crean/consultan *CLS privadas journaled v1; CPUSEC(1..20), MEMMB(64..2048) virtual y TIMEOUT(1..30) son extensiones Linux/400, no semántica completa CRTCLS de IBM. L400CRTJOBD/L400DSPJOBD conservan defaults de cola/prioridad/CURLIB/INLLIBL persistentes y referencia CLS por ID/SHA. *CHANGE de biblioteca destino y *USE vigente de dependencias; owner del peer/public *EXCLUDE, regular privado sin alias y máximo 32 KiB. No USER/owner, reemplazo o editor de payload. *JOBD/*CLS añadidos al final de allowlist compartido sin desplazar índices existentes; no prueba de LSM/full.

SBMJOB JOBD explícita resuelve PGM con contexto efectivo, captura defaults/CPUsec/AS/deadline y refs JOBD/CLS por nombre/ID/SHA en decisión durable única. JOBQ/JOBPTY explícitos prevalecen; identidad/grupos siguen del peer, nunca de definición. QTEMP de worker independiente. Scheduler v3 admite policy opcional; v1/v2 válidos sin policy conservan secuencia/trabajos, mientras policy en legacy y valores/versiones desconocidos se rechazan. Sólo fixtures de esquema antiguo operados; ningún catálogo real migrado. Claim/recovery/no-replay siguen vigentes. Antes de binding y cada CALL se revalidan NSS/autoridad/refs/contexto inicial; sustitución impide lanzar y produce LaunchError/Failed, sin asumir identidad histórica.

Recursos son límites por proceso hijo RLIMIT_CPU/RLIMIT_AS y deadline de CALL (incluye anidados/holds), no CPU agregada de árbol ni memoria residente/temporal, routing entry o cgroups de job. CPU excedida usa semántica Linux y no IBM hold. No elevar límites máximos preexistentes, política de jobs largos o cambios persistentes del host. La asociación de colas/subsistemas conserva contrato QSYS por nombre existente; ampliar lifecycle/IDs de esas asociaciones es siguiente bloque, sin inferir referencias operacionales completas.

Cierre local: **553 tests Rust**, cinco nuevos (tres definición/ACL/ID/SHA/alias, uno policy durable/schema/recovery, uno ejecutor real mostrando CPU/AS y deadline). Suite completa y repetición focal tras endurecer lectura/keywords, formato, Clippy userspace-all-targets y build frozen/scanner. Primeros errores de visibilidad/API digest/helper fixture conservados y corregidos. Test de revocación intentaba excluir dueño (owner conserva autoridad por contrato): corregido para usuario diferente con acceso verificable luego revocado; ninguna protección alterada ni test deshabilitado. Primera sonda nativa reutilizó cliente cerrado por restart previo: fixture corregido y repetido sin rebuild. **812 checks nativos** finales: 197 spool/writers/UI/FFI/JOBD-CLS (25 adicionales), 123 mensajes/CL/C/planes/batch/espera, ocho inquiry core y 484 runtime/toolchain/PostgreSQL. UID 1001/65534 reales prueban aislamiento, owner sin override, job retenido durable tras restart, clase reemplazada denegada antes de proceso, CPU/AS reales y deadline; QSYSOPR fixture byte-idéntico. Polling no se suma.

Sólo cachés regenerables obsoletas de archivos estáticos con hash y ejecutables con hash anteriores al público actual fueron eliminadas para evitar ENOSPC. Nuevos caches/rlibs, binarios públicos, SDK, fuentes/historia y bundles/evidencia anteriores se preservan; inventario `cache-cleanup.json`. Auditor oficial Rust 1.99.0 y 27/28 directas latest estable revalidado, excepción LLVM23/llvm-sys/Inkwell y generic-array transitivo sigue documentada; no manifests/locks cambiados ni 403 de plataforma eludidos. Evidencia final y CI exacta en `output/validation/cloud-job-definitions-20261008/summary.json`.

Bundle previsto `/workspace/linux400-cloud-job-definitions-20261008.bundle`, evidencia tar/checksums asociados; clonar `-b wip/cloud-f05-writers-2026-10-08` en checkout cloud nuevo y verificar SHA/fsck/hashes. Próximo bloque: lifecycle autenticado de JOBQ/SBSD y asociaciones por identidad con recuperación/concurrencia; recursos agregados/routing/classes por subsistema y planificación periódica siguen abiertos. MSGF/RCVMSG/tipos, data areas, writers/destinos/retención operacionales y F05–F13 íntegros. No gates/full/ISO final aceptados, instalaciones/migraciones reales o merge 17.

## Continuación cloud — lifecycle OUTQ y formulario writer, 2026-10-08

Base verificada/publicada `bdc393e0f72866c762fbea68d858ec2ded7a38bf`, PR 17 draft y CI [37853689550](https://github.com/andrescastiglia/linux400/actions/runs/37853689550) success exacta. Checkout cloud único `wip/cloud-f05-writers-2026-10-08`, sin cambios ajenos ni otro equipo. PR 17 permanece WIP; autorización de publicación ordinaria/CI no autoriza merge.

[D05C](../architecture/D05C-authenticated-spool.md): CRTOUTQ exige fixture sintético privado, peer/NSS/binding vivo, biblioteca explícita real con *CHANGE. Staging/fsync/journal publica OUTQ owner del peer, public *EXCLUDE e ID nuevo, sin reemplazar. DLTOUTQ exige OBJID revisado, CONFIRM(*YES), *ALL de OUTQ y *CHANGE de biblioteca, lock exclusivo catálogo + mutex spool; toda inscripción durable (holds, spool o writer/historial) impide borrar, sin purge/desprendimiento. DLTOBJ/RNMOBJ no cambian namespace de OUTQ. Recuperación conserva identidad y no repite cambios. No rename de OUTQ ni rutas/destinos/retención operacionales.

WRKWTR F6 abre formulario Writer/OUTQ LIB/NOMBRE/DEST opaco. Consulta ID antes de confirmar, vuelve a consultarlo y lo entrega a L400CRTWTR, que lo valida antes de abrir storage. Sólo configura Stopped. F12 cancela; revocación/sustitución/respuesta inválida purga revisión sin configuración ni start. Capturas 80×24/132×27 inspeccionadas con ID entero y efecto explícito detenido. F4 metadata v19 para contrato de servicio, distinta de CLI local histórica.

**548 tests Rust**, siete nuevos (tres lifecycle/autorización/identidad, uno recovery journal, tres UI/revalidación/cancelación), formato/Clippy userspace-all-targets/build locked-frozen/scanner; UI final repetida después del ajuste visual. Primera expectativa OBJID omitía las comillas reales del parser y fue corregida. Una ejecución intermedia heredó socket dev y falló seis command-contract tests por connection refused: log conservado; suite completa con variables runtime limpiadas pasó sin deshabilitar tests. **787 checks nativos** de binarios finales: 172 spool/writers/UI/FFI (28 adicionales), 123 mensajes/CL/C/planes/batch/espera, ocho inquiry core y 484 runtime/toolchain/PostgreSQL. Sondas con peers reales verifican lifecycle, aislamiento, ID sustituido, prohibición genérica de rename/delete, formulario detenido y recuperación; QSYSOPR fixture byte-idéntico. Polling no se suma. Evidencia `output/validation/cloud-outq-lifecycle-20261008/summary.json` registra informes finales, SHA/publicación/CI terminal y recuperación al cerrar el bloque.

Auditor oficial revalidó Rust 1.99.0 y 27/28 crates directos latest stable; excepción LLVM23/llvm-sys/Inkwell y generic-array transitivo sigue documentada en [DEPENDENCIES](../DEPENDENCIES.md), sin manifests/lock cambiados. Fuentes de plataforma previamente 403 no se eluden; paquetes de plataforma no se declaran latest ni BPF/full certificados. Sin credenciales/red/permisos persistentes del host ni datos reales.

Bundle previsto `/workspace/linux400-cloud-outq-lifecycle-20261008.bundle`, evidencia tar/checksums junto al bundle. Recuperar en checkout cloud nuevo con `git clone -b wip/cloud-f05-writers-2026-10-08 <bundle> <directorio>`, verificar bundle/fsck/SHA; copias anteriores intactas. Siguiente bloque independiente: contratos/admisión autenticada de job descriptions/classes y asociaciones/recursos según D05, conservando mensajes/data areas pendientes y alcance maestro F05–F13. Administración/recovery/transferencia operacional de writers y routing/drivers/retención reales pendientes. Ningún gate, perfil full o ISO final aceptado; no merge PR 17, tag/release/deploy/instalación/migración real.

## Continuación cloud — WRKWTR y loop sintético de sesión, 2026-10-08

Base `07226f9723f18c8327e992be8f1ae3f6d02a1912` main integrado por PR 16, checkpoint local `f6b3a3dd3b2fccfcb1c89d20670678b27bab4167`; rama nueva `wip/cloud-f05-writers-2026-10-08`, sin upstream a main ni trabajos concurrentes ajenos. Publicación de bloques verificados en nuevo PR draft autorizada; merge de ese PR no autorizado. Sin otro equipo, credenciales/red/permisos persistentes, destinos reales o migraciones.

[D05C](../architecture/D05C-authenticated-spool.md): L400STARTWTR/L400ENDWTR mantienen loop sintético vinculado a peer/sesión/canal/binding vivos. Snapshot privado no posee QTEMP ni adopta credenciales históricas; start mismo writer/sesión es idempotente, otro iniciador requiere stop. 64 workers máximos. Cada ciclo y nuevamente después de claim durable revalida conexión/stop/shutdown, NSS, biblioteca/OUTQ/ID, authority/owner, guard y binding. Efecto privado create-new y receipt existentes; complete conserva Running, idle/held no escriben snapshot. Libera locks entre ciclos 100 ms; mutex serializa solicitudes durante cada efecto acotado, sin auto-reopen. Desconexión/half-close/timeout D02 (300 s)/shutdown detienen: sin claim Stopped, tras claim Interrupted sin replay. Reopen nunca relanza/adopta.

Shutdown señala stop y cierra canales; Session Drop une sus propios workers antes de QTEMP. Supervisor global comprueba settlement durable después de unir conexiones (incluidos handles drenados en Session Drop) y propaga errores/panic/poison/Running huérfano. Prueba de fault de persistencia verifica que drenar handles no oculta incertidumbre. No es daemon operacional independiente ni keepalive oculto.

WRKWTR/L400DSPWTR tienen pantalla dedicada (GO GENERAL opción 6), opciones múltiples 1 start, 2 stop, 3 un dispatch, 5 detalle, 6 proof Delivered y 7 cancel claim. Revalida origen/estado/claim antes de acción y de confirmación; fallo/revocación/sustitución purga metadata/tanda. F5/retorno idle revalidan, render sin RPC ni fallback local. Metadata F4 v18; WORKER_SESSION/LOOP observan supervisor vivo, SESSION_ID sigue histórico, ninguno es credencial. Capturas 80×24/132×27 inspeccionadas.

Cierre: **541 tests Rust** (11 nuevos: seis loop/stop/recovery/autorización/incertidumbre y cinco UI/decoder/confirmación/caché), formato/Clippy userspace-all-targets/build locked-frozen/scanner. **759 checks nativos** de binarios finales: 144 spool/writers/UI/FFI, 123 mensajes/CL/C/planes/batch/espera, ocho inquiry core, 484 runtime/toolchain/PostgreSQL. Polling/ejecuciones repetidas no se suman. Peers 1001/65534/0 reales prueban ownership, overrides rechazados, admissions posteriores, start sin duplicados, stop controlado/close, revocación y SIGKILL sólo del daemon descartable seguido de Interrupted sin adopción; shutdown idle conserva Stopped. Lost-ack/proof y QSYSOPR fixture byte-idéntico siguen verificados. SIGKILL no califica power-loss ni destinos operacionales.

Fallos iniciales de visibilidad/API UI y contención/stop previos a claim se conservaron y corrigieron. La comprobación Running antes de joins de sesión causó carrera real en regresión: movida después de joins, suite y todas las sondas finales pasaron. ENOSPC/linker bus error/clippy/build fallidos preservados; se eliminó sólo caché incremental y archivos estáticos históricos con hash en deps (dos recientes y libl400.a público preservados), sin perder fuentes/commits/bundles/evidencia/dependencias rlib/SDK/binarios. Inventario en cache-cleanup.json. Recompilaciones posteriores respondieron a fallos/cambios reales; ninguna prueba se deshabilitó. Primera auditoría no tenía rustc en PATH: conservada; con env cloud cargado auditor oficial pasó.

Stable verificado oficialmente: Rust **1.99.0**, 27/28 crates directos latest stable, excepción LLVM23/llvm-sys/Inkwell; sin cambio de manifests/locks necesario. Compatibilidad generic-array, BPF especial y fuentes oficiales 403 mantienen límites y plan en [DEPENDENCIES](../DEPENDENCIES.md), sin eludir bloqueos ni certificar full. Evidencia final `output/validation/cloud-continuous-writers-20261008/summary.json`; SHA/PR/CI terminal y recuperación se registran ahí al publicar. Bundle `/workspace/linux400-cloud-continuous-writers-20261008.bundle`, evidencia tar y checksums junto al bundle; verificar y clonar `-b wip/cloud-f05-writers-2026-10-08` en checkout cloud nuevo. Copias previas intactas.

Siguiente bloque independiente: lifecycle autenticado de OUTQ (create/delete y referencias con jobs/spool/writers), formulario de configuración de writer sobre destino sintético y pruebas de concurrencia/recovery según contratos, sin introducir transferencia/admin recovery operacional, routing/drivers/destinos/retención reales. Job descriptions/classes, recursos/planificación periódica, MSGF/tipos/RCVMSG, data areas restantes y F05–F13 siguen en alcance completo. No merge de nuevo PR, tag/release/deploy/instalación/migración real ni gates/full/ISO final aceptados.

## Checkpoint posterior al merge PR 16, 2026-10-08

PR 16 **MERGED** mediante merge commit normal `07226f9723f18c8327e992be8f1ae3f6d02a1912` en main, árbol idéntico al HEAD probado `8d6f19aba5d9be19f94f6e07edd276c061a7e49f`. CI exacta del PR [37847397729](https://github.com/andrescastiglia/linux400/actions/runs/37847397729) **success** (tests/smoke y build ISO); CI push main [37848147330](https://github.com/andrescastiglia/linux400/actions/runs/37848147330) **success** (Build and Package ISO). Paso automático de tag/release eliminado según elección explícita SOLO MERGE; permisos, builds y artifacts ordinarios intactos. Tags/releases comparados antes y después de CI terminal: sin cambios. No instalación/migración/publicación de release ni gates/full aceptados. Run opencode de issue_comment quedó skipped, no publicación.

Base main fue reconsultada antes de integrar; sin conflictos ni reviews pendientes registradas, metadata protected false/reglas vacías. Consulta detallada 403 conservada, no eludida. Conversión draft→ready sólo para PR 16, merge con match del HEAD exacto, sin force/admin/bypass. Árbol acumulado conserva rescate y plan completo; whitespace de golden de ancho fijo es intencional y dos líneas históricas de scripts no cambiaron este bloque.

Continuación preparada en `wip/cloud-f05-writers-2026-10-08`, desde main actualizado, sin upstream a main. Este checkpoint se guarda localmente; siguiente implementación sustancial se publicará en nuevo PR draft, sin autorización de merge futuro. Pendientes del bloque anterior siguen vigentes: vista dedicada de writers y worker sintético supervisado con autoridad actual antes de cada efecto, sin adoptar automáticamente identidad histórica ni introducir destinos reales/retención. Reutilizar binarios: main y HEAD probado tienen fuentes idénticas; este checkpoint sólo modifica documentación.

Evidencia `output/validation/cloud-merge16-20261008/summary.json`, metadata PR/main/CI, inventario tags/releases, diff workflows, validación YAML/comparación exacta y bundle `/workspace/linux400-cloud-merge16-20261008.bundle` con ambas ramas. Bundle/recuperación independiente/fsck/hashes verificados; evidencia archivada y checksums junto al bundle. Copias anteriores intactas.

## Integración PR 16 autorizada — sólo merge, 2026-10-08

Andrés autorizó específicamente integrar PR 16 a main tras CI exacta, sin tag/release. Writer/UI publicado en `e1eaf401ce4b59362df3c11802bde7b1b028b2a2`, CI [37846303196](https://github.com/andrescastiglia/linux400/actions/runs/37846303196) success. Revisión de workflows encontró que branch-packaging creaba release/tag al push main: con autorización explícita se elimina solamente ese paso. Builds y artifacts ordinarios de CI se conservan, sin modificar permisos, controles o historia/releases existentes. Otros workflows no publican por el merge. Cambio de workflow/CI/merge/main exactos se registran en evidencia `output/validation/cloud-merge16-20261008/`; convertir draft a listo sólo para este merge, sin force/admin/bypass. Protección detallada dio 403 no eludido; metadata accesible main protected false y reglas vacías. Plan y límites dev/full siguen abiertos. Después de integrar, continuar en nueva rama/PR draft desde main actualizado; esta autorización no cubre merge de futuros PR.

## Continuación cloud — writer autenticado acotado y UI spool, 2026-10-08

Partida publicada `c23aa1459dbce0794c117c67810919d41e9807df` (incluye spool `13bcc3056bbe34f2a8076d19286f862fa37a7e07`), PR 16 OPEN/draft coincidente y CI [37840748528](https://github.com/andrescastiglia/linux400/actions/runs/37840748528) **success**. La reserva al padre aplicada en entrega previa era obsoleta: corregida abajo y en notas históricas; publicación normal de bloques verificados y CI exacta son parte de esta tarea autorizada, sin aprobación por bloque. El watch recibió 503 de annotations, no fallo de tests; consulta posterior confirmó terminal success. No credenciales/red/permisos cambiados ni otro equipo.

[D05C](../architecture/D05C-authenticated-spool.md): L400CRTWTR configura cola/writer en una decisión atómica; L400RUNWTR realiza un único dispatch sintético y ack/Stopped atómico; L400DSPWTR metadata; L400RECONWTR confirma DELIVERED por proof privado exacto o CANCEL sin deshacer salida. Requieren marker regular/privado/service-owned explícito, no creado por defecto. Control exige dueño UID/perfil más OUTQ *ALL vigente. Revalida NSS, ID/autoridad de cola/biblioteca, marker, guard, journal/cancelación y binding de job después del claim durable y antes del efecto lógico, bajo locks del catálogo/store. Output privado v1 create-new/no-follow 0600 con receipt/Actor efectivo/contenido, fsync previo a ack; no rutas/red/destinos reales, overwrite, replay o retención operacional. Revocación/sustitución después del claim deja Interrupted sin salida.

SpoolView configurada utiliza la sesión autenticada compartida, opciones múltiples por número/origen/cola/sesión/digest capturados; consulta vigente antes de cada acción y de confirmar cancelación. Cambios de estado durante review rechazan la cancelación. Visor verifica número/bytes/SHA, F5 y regreso a idle revalidan, error purga contenido/metadata/tanda. F6 filtra OUTQ; render no RPC por frame. Sesiones sin runtime conservan vista local; fallo configurado no selecciona fallback. Metadata F4 v17. Pantallas 80×24/132×27 capturadas/inspeccionadas. Job interactivo sin número durable se muestra como guion, sin inventarlo.

Cierre: **530 tests Rust** (14 nuevos: ocho writer/autorización/recuperación, seis UI/decoder/caché/concurrencia), formato/Clippy userspace-all-targets/build congelado/scanner. **99 checks nativos spool/writers/UI**, **123 mensajes/CL/C/UI/batch**, **8 inquiry core** y **484 runtime/toolchain/PostgreSQL**: **714 total**, sin contar polling. Peers reales 1001/65534/0 prueban ACL vigente, ownership del writer incluso frente a otro *ALL, no override, holds, efecto/Actor exactos, no overwrite/replay, nuevo daemon Interrupted y reconciliación confirmada con permisos actuales. Fixture trusted offline prepara lost-ack de writer previamente configurado por peer: no es evidencia de autenticación del efecto ni power-loss. Unidad inyecta revocación/sustitución tras claim; no endpoint remoto de test. UI real niega UID ajeno, purga por revocación y conserva Delivered ante cancelación revisada antes del dispatch concurrente. QSYSOPR de fixture conserva xattrs en regresión mensajes; ninguna configuración real operada.

Logs iniciales de borrow/query y APIs UI se conservan; ENOSPC de tests al crear incremental se conserva, se liberó sólo caché regenerable target/debug/incremental (7 GB) sin perder fuentes/commits/bundles/evidencia/artefactos finales, y cierre afectado pasó. Último ajuste visual sin semántica validado con seis tests UI y sonda nativa final; demás resultados completos reutilizados. Sin tests deshabilitados ni gates/full/kernel/instalación/ISO final aceptados. Evidencia `output/validation/cloud-authenticated-writers-20261008/summary.json`.

Auditoría stable repetida oficialmente: Rust 1.99.0, 27/28 crates directos latest stable, excepción llvm-sys/Inkwell/LLVM 23; transitivas compatibles, BPF especial y queries oficiales 403 conservan límites de [DEPENDENCIES](../DEPENDENCIES.md). No afirmar último upstream de fuentes bloqueadas, actualizar pins por suposición, agregar repositorios o eludir 403.

Preservación al cierre: `/workspace/linux400-cloud-authenticated-writers-20261008.bundle`, `/workspace/linux400-cloud-authenticated-writers-evidence-20261008.tar.gz` y SHA256SUMS; bundle/clone/fsck/hashes, recuperación GitHub independiente después de push. Recuperar `git bundle verify <bundle>` y `git clone -b wip/local-recovery-2026-10-08 <bundle> <checkout-cloud-nuevo>`. Copias anteriores intactas. SHA/publicación/CI terminal exacta constan en summary; CI por sí sola no califica ISO final.

Siguiente bloque: vista dedicada/controles de writers y ciclo continuo supervisado bajo identidad/autoridad vigentes, exclusivamente fixtures/destinos sintéticos hasta decisión expresa. Ownership transfer/admin recovery, routing/retención/drivers/exportación/impresión reales, OUTQ create/delete autenticados, MSGF/tipos/RCVMSG, data areas restantes y F05–F13 siguen completos en alcance. stdout no sustituye PRTF F07; sin destinos reales, QSYSOPR real, activaciones/migraciones operacionales, merge/tag/release/deploy.

## Regla vigente de publicación — corrección de bloqueo obsoleto

La autorización explícita cubre publicación normal de bloques verificados al PR 16 OPEN/draft y seguimiento de CI del SHA exacto. Es parte de esta tarea: no se deriva al padre ni se solicita otra aprobación por cada bloque. Las reservas históricas al padre y rechazos históricos no prueban un bloqueo actual. Ante rechazo real se registra herramienta/texto exacto y se preserva bundle, sin cambiar credenciales/red/permisos ni eludir 403.

Se publicó normalmente `c23aa1459dbce0794c117c67810919d41e9807df`, que incluye `13bcc3056bbe34f2a8076d19286f862fa37a7e07`; origin/PR 16 confirman SHA, OPEN/draft. CI [37840748528](https://github.com/andrescastiglia/linux400/actions/runs/37840748528) terminó **success** para ese SHA exacto (Tests + smoke y Build ISO); no implica gates/full/instalación/ISO final. La entrega local anterior aplicó indebidamente una restricción superada; queda corregida aquí y en las notas siguientes.

## Continuación cloud — últimas versiones estables, 2026-10-08

Base local spool `13bcc3056bbe34f2a8076d19286f862fa37a7e07`, cierre 516 tests Rust/671 checks nativos, bundle `/workspace/linux400-cloud-authenticated-spool-20261008.bundle` verificado, clone/fsck y comparación exacta de sus 15 archivos cambiados. Entrega local inicial superada por push normal confirmado a `c23aa1459dbce0794c117c67810919d41e9807df` en PR 16 OPEN/draft. La publicación de bloques verificados ya está autorizada y corresponde a esta tarea. No merge/release/deploy, otro equipo, cambios de credenciales/red/permisos persistentes ni operaciones reales.

Solicitud de Andrés por voz incorporada a AGENTS.md y [DEPENDENCIES](../DEPENDENCIES.md): Rust/crates/paquetes/dependencias en últimas stable comprobadas oficialmente, sin previews por inferencia; excepciones con motivo/plan/evidencia. Auditor reproducible `scripts/dev/audit_dependency_versions.py` consulta Rust y crates.io, contrasta declaraciones y ambos lockfiles, y no instala ni elude errores. Rust instalado/pin/Docker **1.99.0** coincide con stable oficial **2026-10-01**. 28 crates directos: 27 latest stable, llvm-sys excepción explícita. Manifests y lockfiles raíz/histórico actualizados; transitivas en últimas compatibles, ninguno prerelease. No se afirma último major global de cada transitiva.

Aya eBPF **0.2.1**: ctx.arg ahora seguro y APIs genéricas de mapas; adapta llamadas sin quitar unsafe de memoria/helpers. Host Clippy aprobado, sin validar bytecode/verifier/LSM/full. Rust stable rechaza -Z build-std y faltan linker/core BPF: excepción del build especial abierta, no instala nightly por interpretar latest. Inkwell **0.10.0** sólo soporta hasta LLVM 22; llvm-sys latest **231.0.0**/LLVM latest **23.1.3** incompatibles. Usa llvm-sys **221.1.0**/llvm22-1 y LLVM **22.1.8** del repositorio Debian ya configurado, metadata firmada refrescada; extraído sin root en `/workspace/.linux400-env/llvm22`, paquetes/hashes conservados. Backend opcional enlaza y 19 tests pasan; no acredita lowering completo y mantiene prototipos pendientes. Generic-array **0.14.9** rechazado por pin exacto crypto-common **0.1.7** a **0.14.7** en rama transitiva; no se fuerza override ni quita feature. Planes de adaptación y logs en DEPENDENCIES.

Consultas oficiales Alpine/kernel/GnuCOBOL/PostgreSQL reciben **403**; no eludidos ni pins actualizados por suposición. Falta acceso autorizado a esas fuentes para verificar último upstream/distribución. GnuCOBOL **3.2.0** instalado corresponde al candidato **3.2-3** del canal Debian firmado, no prueba de último upstream. No migración ni datos reales.

Actions oficiales verificadas en releases/manifests: checkout **v7.0.1**, cache **v6.1.0**, upload-artifact **v7.0.2**, github-script **v9.0.0**, action-gh-release **v3.0.3**. Sólo refs de dependencias cambian en cinco workflows; invariantes byte-equivalentes del resto, inputs/Node24 contrastados. No ejecuta branch protection, releases o publicación de assets. CI de estos refs debe seguirse sobre SHA exacto tras publicación autorizada; no se declara CI nuevo aprobado. OpenCode externo queda fuera de herramientas del producto.

Cierre: **516 tests Rust** default, **19** con backend opcional LLVM y **19** workspace histórico (ejecuciones diferenciadas, no nuevos tests únicos); formato/Clippy raíz/all-targets e histórico, host-Clippy eBPF, build congelado y scanner aprobados. ABI de exports históricos se adapta a Rust 2024 con unsafe(no_mangle), sin atribuir funcionalidad a sus prototipos. Sondas spool **56**, mensajes/CL/C/UI/batch **123**, inquiry core **8**; runtime/toolchain/PostgreSQL **484**, total nativo **671**, con evidencia en `output/validation/cloud-stable-dependencies-20261008/summary.json`. El reinicio cloud interrumpió la primera ejecución PostgreSQL: se conservan log parcial y los cuatro reports previos aprobados; se retiró sólo su contenedor sintético huérfano y se repitió completo PostgreSQL a exit 0/331 checks, reutilizando artefactos y sin excluir casos. Se conservan errores de tests por variables heredadas del runtime (se retiraron y reejecutó cierre), atributos legacy, LLVM faltante/libffi de enlace y warnings API Aya; ninguno se oculta ni deshabilita tests.

Preservación prevista al cierre: `/workspace/linux400-cloud-stable-dependencies-20261008.bundle`, `/workspace/linux400-cloud-stable-dependencies-evidence-20261008.tar.gz` y SHA256SUMS, con clone/fsck/hashes. Recuperar `git bundle verify <bundle>` y `git clone -b wip/local-recovery-2026-10-08 <bundle> <checkout-cloud-nuevo>`. SDK LLVM privado y cache .deb permanecen en entorno cloud; bundle no contiene toolchain o evidencia ignorada. Copias anteriores intactas.

Siguiente bloque independiente: writer autenticado con revalidación antes de cada efecto, UI spool autenticada y fixtures/destinos exclusivamente sintéticos. Routing/retención/exportación/impresión reales requieren definición expresa; OUTQ create/delete autenticados, MSGF/tipos/RCVMSG, data areas restantes y F05–F13 mantienen alcance completo. stdout no reemplaza PRTF F07. Sin aceptación G05/A05–A07/full/kernel/instalación/ISO final. Bloqueo de fuentes oficiales no impide trabajo independiente del servicio; no cambiar red ni eludir 403.

## Continuación cloud — spool autenticado y writers sintéticos, 2026-10-08

Partida verificada `5dce45f3e5c7a7edb863ef2a017b8679cde3b8c5`, PR 16 OPEN/draft coincidente. Checkout único; trabajo cloud linux400, sin otro equipo ni configuración/destinos reales. Publicado junto con dependencias en `c23aa1459dbce0794c117c67810919d41e9807df`; push normal y SHA remoto/PR verificados. No inferir de esta nota histórica una aprobación pendiente.

[D05C](../architecture/D05C-authenticated-spool.md) implementa núcleo spool privado/versionado, identidad UID/perfil/SessionId/job opcional y OUTQ estable, SHA256 e idempotencia sin resucitar cancelados. Servicio revalida NSS/biblioteca/OUTQ/ownership por operación: admisión *CHANGE, lectura propia *USE, cambios propios *CHANGE; archivos ajenos/hold de cola *ALL. L400SPOOL/WRKSPLF/DSPSPLF/hold/release/cancel y consulta/control de OUTQ; metadata F4 v16. Wrappers configurados remiten sin fallback local incluso en fallo de transporte. No importa spool local ni cambia QSYSOPR/configuración real.

Writer trusted sólo admite destino sintético explícito. Claim durable previo al efecto y receipt exacto conservado; reopen Running/Writing→Interrupted; cola incierta bloquea todos los writers. Reconcile confirma receipt o cancela, sin requeue/reprint automático. Fixture multi-proceso crea salida privada sin overwrite, pierde ack y cruza digest/claim al reconciliar sin volver a escribir. No daemon/activación remota ni prueba de impresión real/power-loss.

Cierre userspace: 516 tests Rust (12 nuevos), formato/Clippy all-targets/build congelado/scanner aprobados. Sonda spool: 56 checks, UIDs reales 1001/65534/0, rechazo de spoof/paths/overrides, aislamiento, revocación, sustitución de OUTQ, confirmación de cancel y recuperación durable; probe C verifica CPF y ausencia de fallback/filtración/mutación local al fallar transporte. Regresión mensajes/CL/C/UI/batch: 123 checks; núcleo inquiry: ocho. Runtime/toolchain/PostgreSQL: 484 checks; total nativo 671. Evidencia en `output/validation/cloud-authenticated-spool-20261008/summary.json`. Logs de primer fallo Cargo frozen por cache incompleto, borrow movido, fixture temporal liberado, dispatcher faltante y lectura errónea de handshake se conservan; corregidos sin quitar assertions ni deshabilitar tests.

Nuevo requisito de Andrés: usar últimas versiones estables de Rust/crates/paquetes/dependencias, comprobadas oficialmente. Regla durable en AGENTS.md. Rust instalado 1.99.0 coincide con stable oficial 2026-10-01. Auditoría crates identifica actualizaciones pendientes, incluidas aya-ebpf, inkwell y pin prerelease sha-crypt; se aborda como siguiente bloque coherente. Último llvm-sys 231 requiere LLVM 23, pero inkwell 0.10 publicado sólo soporta hasta LLVM 22: excepción de compatibilidad debe explicitarse y adaptarse, no fingir última integrada. Consultas oficiales Alpine/kernel/GnuCOBOL/PostgreSQL recibieron 403 en este entorno; no eludidas ni cambio de red. Evidencia URLs/versiones/errores en output/validation/cloud-authenticated-spool-20261008/.

Pendientes completos: writer autenticado con revalidación antes de cada efecto, UI spool autenticada, routing/retención/exportación/impresión y destinos reales expresamente definidos, OUTQ create/delete autenticados, MSGF/tipos/RCVMSG, data areas restantes y F05–F13. stdout no sustituye PRTF F07. Sin aceptación G05/A05–A07/full/kernel/instalación/ISO final ni merge/tag/release/deploy. Próximo bloque independiente: versiones estables y adaptación de dependencias; después continuar integración autenticada de spool/writers sintéticos.

## Continuación cloud — espera efectiva y vista WRKJOB, 2026-10-08

Partida limpia verificada en `30c6085b3f6c9b74b141c9fd60416b7148fdd1da`, publicado en PR 16 OPEN/draft; CI [37830414106](https://github.com/andrescastiglia/linux400/actions/runs/37830414106) success. Trabajo sólo cloud linux400; autorización vigente de push normal de bloques verificados, sin nueva aprobación pendiente por defecto. No se usó otro equipo ni se cambiaron credenciales/red/permisos persistentes.

El worker batch registra la espera efectiva de L400WAITMSG no inmediata, después de autorizar y validar su binding/control vivo. `.messages/waits.json` privado/versionado conserva intento, job/sesión/UID/perfil/queue ID/key y estados, sin payload. Guardia viva en memoria distingue WAITING de PENDING histórico; terminales ANSWERED/TIMEOUT/ABORTED no siguen activos. Reopen convierte Waiting en Interrupted antes de devolver store, sin adoptar/reanudar/reenviar. Fallo incierto bloquea registro/consulta hasta reapertura; límites 4096 intentos/4 MiB, sin evicción/purge. ANSWERED exige además reply durable del mensaje, incluso frente a registro JSON válido falsificado. [D05B](../architecture/D05B-inquiries.md).

L400DSPWAIT JOB(numero) consulta una observación acotada bajo identidad, visibilidad y *USE vigente de biblioteca/JOBQ/subsistema, binding y autoridad MSGQ independiente (envío para dueño, lectura para otro administrador). Cruza mensaje/queue ID/UID/perfil y no revela texto/reply. Revocación, sustitución, corrupción o incertidumbre niegan sin reparar. Metadata/F4 genérica agregada. WRKJOB tiene pestaña Wait; apertura/F5 vuelve a WRKJOB y L400DSPWAIT por sesión compartida, verifica número/SessionId y purga caché ante error. Render no hace RPC por frame; F3/Esc cierran la vista sin cancelar job/espera. No hay reenvío automático ni fallback local. [Consola](../CONSOLE.md).

Cierre: **504 tests Rust**, diez nuevos, formato/Clippy userspace-all-targets/build congelado/scanner aprobados. **123 checks nativos** mensajes/CL/C/UI/planes/batch/espera: UID 1001 append-only ve su estado sin leer cola; administrador con lectura ve sólo metadata; UID ajeno no hereda visibilidad por MSGQ; revocación de JOBQ purga UI y revocación MSGQ aborta llamada sin responder; SIGKILL sólo al daemon del contenedor descartable conserva la inquiry PENDING y recupera wait/job INTERRUPTED. Respuestas terminales y origen sobreviven a reinicio. QSYSOPR xattrs byte-idénticos en fixture. Capturas reales 80×24/132×27 renderizadas e inspeccionadas con fuente NotoSansMono existente. **615 checks nativos finales** aprobados: 484 runtime/toolchain/PostgreSQL, ocho núcleo/CL y 123 mensajes/CL/C/UI/planes/batch/espera. Publicación/CI/hash/recuperación se registran en `output/validation/cloud-job-waits-20261008/summary.json`.

Logs conservados: error inicial de inserción de metadata en tipo de slice (formato falló antes de compilar), Clippy collapsible-if corregidos y render inicial con fuente Go-Mono ausente; se usó fuente instalada sin configurar host. Tras revisión final se añadió rechazo de ANSWERED sin reply y su assertion; se ejecutó nuevamente cierre de código/tests y sondas con artefactos finales. No se quitaron assertions ni deshabilitaron tests. Los contextos unitarios son fixtures; aislamiento nativo se acredita con peers reales. Error después de reemplazo durable se inyecta sin certificar power-loss. Sin nueva cobertura instrumentada ni aceptación de gates/full/kernel/instalación/ISO final.

Preservación al cerrar: `/workspace/linux400-cloud-job-waits-20261008.bundle`, `/workspace/linux400-cloud-job-waits-evidence-20261008.tar.gz` y SHA256SUMS, verificación de bundle/clone/fsck/hashes y recuperación independiente desde GitHub. Recuperar con `git bundle verify <bundle>` y `git clone -b wip/local-recovery-2026-10-08 <bundle> <checkout-cloud-nuevo>`. Copias anteriores intactas; archivo local no equivale a transferencia externa confirmada.

**Siguiente pendiente evaluado:** núcleo durable de spool autenticado/OUTQ y writers, conservando IDs de job/sesión/cola, ownership, estados, hold/release, rutas y recuperación sin duplicar salida. El spool actual conserva backend local/FFI y no constituye ese servicio. Primero contrato/máquina de estados/almacenamiento y fixtures, después endpoints/UI revalidados; stdout no sustituye PRTF de F07. No hay decisión externa indispensable para desarrollar ese núcleo sintético. Destinos reales de impresión/exportación, retención operacional y activaciones/configuración reales requieren definición/autorización antes de adoptarse; no asumirlos ni conectar producción. Gestión/edición granular y UI administrativa, MSGF/tipos/retención/RCVMSG, espera interactiva operacional, reconciliación de workers, data areas restantes y F05–F13 siguen abiertos. No QSYSOPR real, activaciones/migraciones reales, merge/tag/release/deploy.

## Continuación cloud — correlación durable job/sesión, 2026-10-08

Partida limpia verificada en `2dff8e27b934f14fbbf1e8425ce5e649bfae16cd`, publicado en PR 16 OPEN/draft; CI [37828778741](https://github.com/andrescastiglia/linux400/actions/runs/37828778741) success. Se corrigió la interpretación que dejó el bloque anterior sólo local: push normal de bloques verificados ya estaba autorizado y no hubo rechazo de herramienta ni cambio de credenciales. Recuperación independiente GitHub/fsck/hashes y bundle anteriores verificados. Trabajo exclusivamente cloud linux400; no otro equipo ni cambios de credenciales/red/permisos persistentes.

El worker persiste número de job → SessionId/cola/contexto antes del CALL, después del claim Starting y bajo read lock de catálogo con revalidación NSS/peer, biblioteca/JOBQ/subsistema, guard kernel y journal/cancelación. SessionId tipa el token aleatorio existente de 128 bits/32 hex minúsculos; no es UUID RFC ni credencial. Registro privado independiente v1 `.scheduler/sessions.json` ligado al dev/inode del directorio; no cambia esquema v2 del scheduler ni fabrica asociaciones históricas faltantes. Retry idéntico no escribe; otro vínculo/sesión duplicada/contexto distinto falla. Fallo incierto bloquea store completo hasta reapertura; valida vínculos antes de conservar intentos como Interrupted, sin relanzar ni adoptar procesos. [D05](../architecture/D05-durable-scheduler.md).

WRKJOB/WRKUSRJOB/WRKACTJOB añaden SESSION_ID opcional conservando columnas. Visibilidad original + identidad NSS vigente + *USE actual de biblioteca/cola/subsistema; revocación oculta mediante NULL sin reescribir historia. Otros UIDs no heredan visibilidad por tener permiso MSGQ. El token no permite consultar espera privada ni leer/responder cola. Asociación histórica/PENDING no prueban espera actual. [D05B](../architecture/D05B-inquiries.md).

Cierre Rust: **494 tests**, ocho nuevos; formato, Clippy userspace/all-targets, build congelado y scanner aprobados. Sonda extendida: **101 checks nativos** mensajes/CL/C/UI/planes/batch; CL ejecutado por UID real 1001 emite inquiry cuyo FROM_JOB coincide con SESSION_ID, UID ajeno con derechos MSGQ no consulta job, revocación válida de JOBQ oculta vínculo sin rebinding, reply completa batch y daemon nuevo conserva sesión histórica. QSYSOPR xattrs byte-idénticos. Contadores no incluyen polling repetido; primer log aprobado con sondeos contados se conserva y la sonda final reutiliza los mismos artefactos sin quitar assertions. **593 checks nativos** aprobados: 484 runtime/toolchain/PostgreSQL, ocho núcleo/CL y 101 mensajes/CL/C/UI/planes/batch. Fuente/artefactos, recuperación, commit y publicación/CI se registran en `output/validation/cloud-job-sessions-20261008/summary.json`. Tests unitarios usan contexto confiable; aislamiento nativo corresponde a peers reales. Fallo después de reemplazo durable es inyección real de error, no power-loss. Sin nueva cobertura instrumentada ni aceptación de gates/full/kernel/instalación/ISO final.

Preservación al cerrar: `/workspace/linux400-cloud-job-sessions-20261008.bundle`, `/workspace/linux400-cloud-job-sessions-evidence-20261008.tar.gz` y SHA256SUMS, bundle verify/clone/fsck/hashes y recuperación independiente GitHub. Recuperar con `git bundle verify <bundle>` y `git clone -b wip/local-recovery-2026-10-08 <bundle> <checkout-cloud-nuevo>`. Copias anteriores intactas; los archivos locales no equivalen a transferencia externa confirmada.

Siguiente bloque: estado de espera efectivamente vinculado a sesión + consulta autenticada/revalidada y UI WRKJOB, sin deducirlo por inquiry PENDING ni exponer payload a quien sólo ve jobs. Conserva gestión granular de edición/revocación y UI administrativa, activación/rollback real con autorización separada, recuperación operacional de workers, mensajes/MSGF/retención, spool autenticado/writers, data areas restantes y F05–F13. Sin QSYSOPR real, activación/migración real, merge/tag/release/deploy.

## Continuación cloud — inspección de grants y propuestas operacionales, 2026-10-08

Partida limpia verificada en `6e26dd097f1ebbdb3704666282430cfa97a11be4`; PR 16 OPEN/draft y remoto coincidentes, CI [37823318576](https://github.com/andrescastiglia/linux400/actions/runs/37823318576) success. Trabajo exclusivamente cloud linux400, sin otro equipo ni cambios de credenciales/red/permisos persistentes. Se conserva WIP y el alcance maestro completo.

`L400DSPGRANT OBJ(biblioteca/MSGQ)` inspecciona grants legacy/granulares con bits, proyección conservadora y binding UID/GID actual. `L400AUTPLAN OBJ(...) OP(PREPARE|DISPLAY) PLAN(key)` prepara/consulta propuestas durables inmutables, identidad de objeto, autor, estado y hashes de snapshots. Exige *ALL actual sobre MSGQ y *USE sobre biblioteca; el plan conserva su autor original incluso frente a otro administrador. Usa identidad del peer/NSS revalidada, lock de catálogo y guard kernel/journal/cancelación. Retry equivalente no sobrescribe; corrupción/revocación niegan sin reparar. DISPLAY no crea almacenamiento ausente; manager compartido conserva lease/fallo incierto sin reapertura automática. Metadata/F4 genérica agregada. No expone apply/rollback ni editor/revocador de grants. [D03A](../architecture/D03A-granular-authorities.md).

Cierre: **486 tests Rust**, ocho nuevos; formato, Clippy userspace/all-targets, build congelado y scanner aprobados. **580 checks nativos** aprobados: 484 runtime/toolchain/PostgreSQL, ocho núcleo/CL y 88 mensajes/CL/C/UI/planes. Evidencia, recuperación y estado de publicación/CI se registran en `output/validation/cloud-authority-operations-20261008/summary.json`. La sonda extendida aprobó **88 checks** de mensajes/CL/C/UI/planes: UIDs reales 1001/65534 con entorno falsificado, otro administrador *ALL no adopta el plan, reinicio conserva propuesta, corrupción no sobrescribe y revocación administrativa válida impide consultar. Propuesta/lectura/retry conservan xattrs de autoridad byte-exactos; QSYSOPR no cambia. Contextos de unit tests son fixtures confiables; la autoridad nativa se acredita por peers reales. Se conserva fallo inicial Clippy por variable local que ocultaba helper de ruta, corregido sin deshabilitar tests. Sin nueva cobertura instrumentada ni certificación full/kernel/gates/instalación/ISO final.

Preservación al cerrar: `/workspace/linux400-cloud-authority-operations-20261008.bundle`, `/workspace/linux400-cloud-authority-operations-evidence-20261008.tar.gz` y SHA256SUMS. Recuperación: `git bundle verify <bundle>` y `git clone -b wip/local-recovery-2026-10-08 <bundle> <checkout-cloud-nuevo>`, fsck/hash y copia independiente desde GitHub cuando se publique. Copias anteriores intactas; copia local no equivale a transferencia externa confirmada.

**Siguiente dependencia:** persistir asociación tipada entre número durable de scheduler y UUID de sesión del worker antes de vista de espera WRKJOB. Actualmente inquiries guardan UUID pero jobs no registran esa relación; no inferirla por PID/nombre/entorno ni conceder lectura de MSGQ por poder consultar un job. [D05B](../architecture/D05B-inquiries.md). Preparación/inspección no completa gestión de grants: edición/revocación granular, UI administrativa dedicada, activación/rollback real autorizados, recuperación automática de workers, mensajes/MSGF/retención, spool autenticado/writers, data areas restantes y F05–F13 siguen abiertos. Sin migración real ni cambios de QSYSOPR, merge/tag/release/deploy.

## Continuación cloud — consola autenticada de operador, 2026-10-08

Partida limpia en `cf2f1c5a5d010b04e09b0ce8257ce1316c5176b9`; remoto/PR 16 OPEN/draft coincidentes y CI [37819311318](https://github.com/andrescastiglia/linux400/actions/runs/37819311318) success. Configuración cloud real revisada; no se usó otro equipo ni credenciales/red/permisos persistentes distintos. Autorización vigente de push normal de bloques verificados.

Se eligió UI de operador por depender sólo de DSPMSG/SNDRPY ya autenticados; no necesita activar migraciones ni definir derechos nuevos. DSPMSG MSGQ y MSGKEY opcional abren una vista sobre la sesión compartida; GENERAL ofrece formulario sin cola implícita. Opt 5=detalle y 6=reply, tandas en orden, entrada/preview paginable y confirmación individual. F12 continúa desde detalle o cancela toda la tanda en entrada/confirmación; Esc cancela. Revalida número y origen UID/perfil/job/texto antes de cada operación y confirma sólo PENDING. F5 conserva número y vuelve al servicio. Decoder, límites UTF-8 y ack validado impiden resultados ambiguos o truncados. Ante revocación, sustitución, concurrencia o transporte/ack incierto vacía vista/modal/input/tanda; no reconecta ni reenvía automáticamente, ni cae a archivos locales. [D05B](../architecture/D05B-inquiries.md), [consola](../CONSOLE.md).

Cierre: **478 tests Rust**, doce nuevos; formato, Clippy userspace/all-targets, build congelado y scanner aprobados. **558 checks nativos**: 484 runtime/toolchain/PostgreSQL, ocho núcleo/CL y 66 mensajes/CL/C/UI. Peer UIDs reales 1001/65534 con perfil de entorno falsificado: sólo lectura no responde, cancelación no escribe, UI despierta espera del emisor, respuesta UTF-8 exacta, sustitución de queue ID/revocación durante confirmación niegan el envío y nueva sesión recupera la decisión tras reinicio. QSYSOPR xattrs byte-idénticos en fixture. Capturas TestBackend reales 80×24 y 132×27 renderizadas/inspeccionadas. Contextos de unit tests son fixtures de protocolo; el ejercicio de autoridad corresponde a la sonda real. Log inicial Clippy conservado: tests usaban campo Request.spec inexistente, corregido a argumentos estructurados sin debilitar assertions ni deshabilitar tests.

Evidencia/publicación/CI/recuperación: `output/validation/cloud-operator-ui-20261008/summary.json`; bundle `/workspace/linux400-cloud-operator-ui-20261008.bundle`, archivo `/workspace/linux400-cloud-operator-ui-evidence-20261008.tar.gz` y SHA256SUMS al cerrar. Recuperación soportada: `git bundle verify <bundle>` y `git clone -b wip/local-recovery-2026-10-08 <bundle> <checkout-cloud-nuevo>`, fsck/hash y copia independiente desde GitHub. Copias anteriores intactas; artefactos locales no son transferencia externa confirmada.

No se modifica autoridad/cola real ni QSYSOPR; fixtures ACL/ID son sólo QSYS/FIXMSG marcado en contenedor descartable sin red. No se midió cobertura instrumentada nueva ni se acepta gate/full/kernel/instalación/ISO final. Contenido ya leído no se revoca retroactivamente en pantalla inmóvil; cada acción vuelve a comprobar autoridad y errores purgan la vista. UI de espera en WRKJOB, herramientas operacionales de grants/planes, RCVMSG/MSGF/tipos/retención, recuperación automática de workers, spool autenticado/writers y F05–F13 siguen abiertos. No hay decisión de producto o seguridad nueva necesaria para este bloque. Activación real de planes requiere autorización separada; mantener sin merge/tag/release/deploy.

## Continuación cloud — integración CL/C autenticada, 2026-10-08

Partida en `0c0e5ab778cb31cdc134e2d8432fda4afa8ddd37`, publicado en PR 16 draft; CI [37815984348](https://github.com/andrescastiglia/linux400/actions/runs/37815984348) success. Plan durable conservado en bundle, clone/fsck/hashes verificados y evidencia archivada. Autorización vigente para push normal de bloques verificados; exclusivamente cloud linux400.

Backend C de CL enlaza SNDPGMMSG(*INQ) explícito con KEYVAR y L400WAITMSG con RPY/STATE: variables limpias, número/reply/estado desde respuesta autenticada, sin fallback local ni truncación. DSPMSG/SNDRPY también van al runtime. Outputs no se envían al servicio; alias entre outputs o con entradas/parametrización inválida rechazada. ABI C `l400_result_cstring` distingue valores, NULL, ausencia, capacidad y buffer inválido, preserva CPF y exige terminador/NUL representable. Se conserva ABI de campos fijos. [D05B](../architecture/D05B-inquiries.md).

Cierre: **466 tests Rust**, seis nuevos, formato/Clippy userspace all-targets/build congelado/scanner aprobados. Sonda extendida: **47 checks nativos autenticados**, incluidos programas CL y C con UIDs reales, reply UTF-8, estado ANSWERED, sesión C vinculada pese a cambios de entorno, rechazo CL sin runtime/UID excluido y respuesta de 1100 bytes rechazada sin exponer payload parcial. La nueva variante silenciosa de keywords evita imprimir resultados antes de validar copia. Regresión final completa: **539 checks nativos** (484 runtime/toolchain/PostgreSQL, ocho núcleo/CL, 47 transporte/programas). Publicación/CI y recuperación se registran en `output/validation/cloud-cl-c-inquiries-20261008/summary.json` al cerrar. Primer intento de regresión conservado: ruta temporal GnuCOBOL inexistente; se utiliza `/workspace/.linux400-env/sysroot`, ya instalado. Fallo adicional conservado: la ABI imprimía el reply antes de validar capacidad CL; se corrigió con variante silenciosa, manteniendo ABI existente. Assertion inicial que buscaba una letra del nombre FIXMSG corregida para identificar payload repetido. Sin tests deshabilitados ni reinstalación/cambios de credenciales o permisos del host.

Límites: KEYVAR decimal Linux400 no equivale al formato binario IBM i; variables CL actuales 1024 bytes, respuesta mayor falla con CPF0006 (C dispone del límite completo del servicio). LEN general, RCVMSG, MSGF/retención/consumo, LLVM y UI/jobs siguen abiertos. No se certifica cobertura nueva instrumentada, full/kernel, instalación, gates ni ISO final. Sólo fixtures sintéticos QSYS/FIXMSG; ninguna migración real ni modificación de QSYSOPR.

Preservación al cierre: bundle `/workspace/linux400-cloud-cl-c-inquiries-20261008.bundle`, evidencia `/workspace/linux400-cloud-cl-c-inquiries-evidence-20261008.tar.gz` y SHA256SUMS; recuperación soportada con `git bundle verify <bundle>` y `git clone -b wip/local-recovery-2026-10-08 <bundle> <checkout-cloud-nuevo>`, fsck/hashes y clone independiente remoto. GitHub es copia externa comprobada; archivos locales no equivalen a transferencia externa.

Siguiente bloque independiente: gestión operacional de grants/planes y vista de espera/operador; luego spool autenticado/writers y contratos restantes de F05–F13. Plan maestro íntegro; activación real requiere autorización separada, sin merge/tag/release/deploy.

## Continuación cloud — planes durables explícitos, 2026-10-08

Partida limpia verificada en `bc1d2f14d5a265d88d76f8071c5a13ae53b2802d`, remoto/PR draft coincidentes y CI 37812529522 success. Se conserva autorización de push normal de bloques verificados y todo el alcance maestro. Sólo se usó cloud linux400; no se modificaron credenciales, red, seguridad o permisos persistentes del entorno.

`MigrationPlans` guarda propuestas inmutables/versionadas/privadas y las reabre sin activar nada. Snapshot de bytes y dev/inode, ruta relativa, autor, candidato equivalente a agregados originales y checksum se validan junto a autoridad/bindings actuales. Rechaza corrupción, duplicados, cambios/revocación, rutas fuera del catálogo, directorio/aliases inseguros, plan de otro autor/catalogo y expansión incluso con checksum recalculado. Escritura incierta bloquea el dueño hasta reopen explícito. Apply/rollback siguen usando contexto autenticado, lock y journal. Dos procesos nuevos del test cargan/aplican/revierten exclusivamente fixture marcado, dejando bytes originales iguales. No hay endpoint ni migración real; QSYSOPR intacto. [D03A](../architecture/D03A-granular-authorities.md).

Cierre: **460 tests Rust**, ocho nuevos; formato, Clippy userspace/all-targets, build congelado y scanner aprobados. **44 regresiones nativas focales**: 36 mensajes multi-UID y ocho núcleo/CL, todas aprobadas. No se presenta la regresión histórica de 484 checks como ejecución nueva: el bloque no cambia handlers de comandos ni activa almacenamiento de planes al arrancar. No se midió cobertura instrumentada ni se acepta ningún gate/full/instalación. Evidencia `output/validation/cloud-durable-migration-20261008/`; publicación/CI y recuperación se registran al cerrar.

Preservación: bundle `/workspace/linux400-cloud-durable-migration-20261008.bundle`, evidencia `/workspace/linux400-cloud-durable-migration-evidence-20261008.tar.gz` y SHA256SUMS; verificar bundle/clone/fsck/hash y push normal/HEAD/CI. Reproducción de recuperación con `git bundle verify` y `git clone -b wip/local-recovery-2026-10-08 <bundle> <checkout-cloud-nuevo>`. La copia externa comprobada de código es GitHub; archivos locales no son transferencia externa confirmada. Copias anteriores intactas.

Siguiente bloque independiente: CL/C de inquiries autenticadas y resultados en variables sin fallback local; después gestión operativa de planes/grants, espera en vistas de jobs, spool/writers y resto de F05–F13. Importación de planes a otro catálogo/transferencia de autor, herramientas de activación real y calificación full siguen pendientes. No requiere una decisión de producto para continuar integración CL/C. Activación de configuraciones reales requiere autorización separada.

## Continuación cloud — migración granular e inquiries autenticadas, 2026-10-08

La autorización explícita vigente cubre pushes normales de bloques verificados al PR 16 draft; no requiere otra aprobación del padre. Se publicó `f274d156523d2aa4a247fe73167c2fa0becd23a0`; remoto/PR confirmaron SHA y CI [37807210655](https://github.com/andrescastiglia/linux400/actions/runs/37807210655) terminó success. Esto supera la entrega local de la nota previa. Ante aviso de desconexión se verificó shell/GitHub operativo y se conservó el trabajo sin publicar, sin cambiar credenciales/red/seguridad ni usar otro equipo.

Se implementó documento granular opt-in MSGQ: AUTH version 4 con owner/UID, identidad persistente, usuarios ligados a UID/perfil, grupos GID/etiqueta, grants validados y proyección/manifest hash consistentes. Lectores/mutaciones legacy niegan metadata activa o desconocida; el evaluador tipado preserva agregados y precedencia. Perfil/UID o etiqueta/GID incongruentes aportan denegación, sin caer en PUBLIC permisivo. Migración prepara sin mutar, exige administración/bindings/metadata canónica y snapshot exacto; apply/rollback requieren contexto del broker y lock de catálogo, usan journal, revalidan bindings y rechazan cambios/revocación. Plan reversible en memoria y backup de acciones en audit; tooling durable de reconstrucción/rollback y calificación full permanecen pendientes. No hay activación remota/automática: cualquier activación real requiere autorización separada. Sólo se aplicaron fixtures temporales; QSYSOPR/configuraciones existentes intactas. [D03A](../architecture/D03A-granular-authorities.md).

Manager compartido de inquiries expone SNDPGMMSG(*INQ)/DSPMSG/SNDRPY y el canal específico L400WAITMSG. Envío devuelve sólo número/estado, sin lectura; operador responde con USE+ADD sin ALL. La espera consulta sólo reply de inquiry propia y exige UID/perfil de origen y envío todavía autorizado; no implementa RCVMSG general ni concede lectura de cola. Refresca NSS y revalida biblioteca/queue ID/autoridad por operación, retry y poll. Libera locks durante espera; WAIT 0..30 expresa PENDING/TIMEOUT/ANSWERED, revocación/parada/deadline/desconexión abortan sin borrar. Reinicio conserva número, reply y job histórico; no adopta ni reanuda procesos automáticamente. CL INFO sigue local y CL INQ no integrado sigue rechazado honestamente. Metadata schema 13/L2 parcial describe parámetros del servicio y help. [D05B](../architecture/D05B-inquiries.md).

Cierre agrupado: **452 tests Rust**, quince nuevos (diez autoridad/migración, cinco servicio), formato, Clippy userspace/all-targets, build congelado y scanner aprobados. La sonda nativa nueva registra 36 checks con UIDs reales 1001/65534 en contenedor descartable sin red: identidad frente a env falsificado, mínimo privilegio, respuesta concurrente, retries/revocación, reinicio, timeout y QSYSOPR byte-idéntico en xattrs. Las pruebas de migración usan contexto confiable de fixture; la ACL nativa se instala offline en QSYS/FIXMSG con marcador explícito, no acredita migración multi-UID real. Se verifica journal parcial inyectado, no power-loss. Regresión final completa: **528 checks nativos** (484 runtime: 24 compilación, 53 identidad/compiler/TUI/batch/data areas, nueve peer identity, 67 DDS, 331 PostgreSQL; ocho núcleo/CL; 36 transporte autenticado). Evidencia final y hashes de artefactos: `output/validation/cloud-authenticated-messages-20261008/`; publicación/CI del SHA nuevo se registran allí después del push. No se midió nueva cobertura instrumentada ni se usa CI previa como evidencia del nuevo commit.

Se conservan logs fallidos: formato hexadecimal incompatible con sha2 actual, orden de funciones Clippy, un caller de fixture sin parámetro de lock, intento de compartir Session no Sync entre threads (se crearon sesiones propias dentro de cada thread) y fixture de journal que restauraba un flat byte-idéntico (se corrigió para restaurar la versión anterior, manteniendo la assertion de denegación). No se deshabilitaron tests ni debilitaron resultados. Primera regresión de autoridad: 484 checks runtime + ocho núcleo/CL aprobados; la revisión final con manager/metadata recibe nuevo cierre nativo.

Preservación prevista al cierre: `/workspace/linux400-cloud-authenticated-messages-20261008.bundle`, `/workspace/linux400-cloud-authenticated-messages-evidence-20261008.tar.gz` y SHA256SUMS; verificación de bundle, clone/fsck/hash y push normal/HEAD/CI. Recuperar con `git bundle verify` y `git clone -b wip/local-recovery-2026-10-08 <bundle> <checkout-cloud-nuevo>`. Copias anteriores intactas; copia local no equivale a transferencia externa. GitHub es la copia externa comprobada; Library sigue sin transferencia confirmada.

Siguiente bloque independiente: gestión de grants/planes durables y endpoints operacionales de MSGQ, programa CL/C de aceptación y vistas de espera/operador, seguido de spool autenticado/writers. Conservar tipos/MSGF/retención/consumo/recovery restantes, data areas completas, F06–F13 y gates abiertos. No se certifica full/kernel, ISO final, instalación, A06/G05 ni migración real por tests dev o CI.

## Continuación cloud — contrato granular puro, 2026-10-08

Checkout inicial limpio en `4ffd82e`, remoto leído en `cb03121`; no se usó otro equipo ni se publicaron cambios remotos en este bloque. Esa reserva histórica quedó superada por la autorización explícita de publicación normal de bloques verificados; no es regla vigente. Se preservan los avances previos y PR 16 draft.

Se implementó `auth_granular`: derechos de objeto/datos versionados, envío separado de lectura/respuesta y proyección conservadora sin escalación. Mantiene la precedencia y los cuatro agregados vigentes; no conecta endpoints ni migra xattrs/permisos/QSYSOPR. Siete unit tests prueban compatibilidad exhaustiva, mínimo privilegio, revocación/EXCLUDE, grupos, decoder fail-closed y todas las proyecciones. [D03A](../architecture/D03A-granular-authorities.md) documenta formato, fuentes IBM y migración explícita propuesta; su activador todavía no existe. No se atribuye nueva aprobación del usuario ni se acepta ningún gate.

Cierre: **437 tests Rust**, siete nuevos; formato, Clippy userspace/all-targets y scanner aprobados. Ocho regresiones nativas inquiry/CL aprobadas reutilizando artefactos no afectados; no se repitieron las 484 verificaciones de runtime ni se presenta su resultado histórico como ejecución nueva. Evidencia: `output/validation/cloud-granular-contract-20261008/`. Bundle previsto `/workspace/linux400-cloud-granular-contract-20261008.bundle`, evidencia `/workspace/linux400-cloud-granular-contract-evidence-20261008.tar.gz`; recuperación mediante `git bundle verify` y `git clone -b wip/local-recovery-2026-10-08 <bundle> <checkout-cloud-nuevo>`. La copia local no equivale a una transferencia externa. Siguiente bloque: validación/bindings y planes de migración sintéticos, integración autenticada de mensajes sin fallback legacy; después espera/recuperación, spool/writers y resto del alcance maestro. La evaluación pura no cierra F05, A06/G05, kernel/full ni instalación. La nota histórica siguiente conserva el razonamiento previo y no equivale a una restricción nueva sobre desarrollo independiente.

## Revisión primaria de autoridad MSGQ — 2026-10-08

La pregunta previa CHANGE/ALL versus USE/CHANGE queda superada por el contraste IBM, sin seleccionar ninguna opción ni modificar QSYSOPR. IBM distingue agregar sin leer de responder; Linux/400 sólo representa cuatro niveles agregados. La recomendación es aprobar una extensión granular de autoridades orientada a AS/400, preservando contratos vigentes y diseñando migración/proyección/eBPF; una aproximación temporal requiere aceptación explícita de su incompatibilidad. Fundamento primario y consecuencias: [D05B](../architecture/D05B-inquiries.md). Páginas IBM Docs devolvieron 403; se usó documentación IBM Support accesible, sin elusión ni cambios de credenciales/red/seguridad.

No cambia código, permisos ni endpoints. Artefactos y evidencia de cb03121 permanecen válidos; no hay recompilación ni nuevos tests por esta corrección documental. El bloqueo real del endpoint es la representación/aprobación del contrato de autoridad, no GitHub ni herramientas cloud. No bloquea en general otros componentes F05 (p. ej. data areas o scheduler); esta revisión no declara que estén completos ni implementa un bloque adicional. Alcance maestro y gates permanecen abiertos.

## Continuación cloud — núcleo de inquiries y autoridad pendiente, 2026-10-08

Partida verificada: checkout limpio y remoto en `81f3c9c0d3e20f688fd05b5f5b2042e4b3563fcf`, PR 16 draft. No se usó otro equipo ni se descartaron cambios ajenos. Se mantiene autorización de push normal de bloques verificados y alcance maestro completo.

El plan pide respuesta del operador pero no define una autoridad separada de envío/respuesta en MSGQ. Se reportó antes de implementar permisos y se presentó elección: envío CHANGE/respuesta ALL (criterio de DTAQ) o envío USE/respuesta CHANGE (envío a colas legibles). No hay respuesta registrada ni se asumió una opción. El endpoint autenticado y espera/reanudación quedan dependientes de esa decisión; no se modificaron autoridades de QSYSOPR ni se expuso una ruta parcialmente autorizada. Contrato: [D05B](../architecture/D05B-inquiries.md).

Se completó trabajo independiente: `messaging::Store` durable de inquiries, queue ID estable suministrado por caller confiable, actor UID/perfil/job histórico, números monótonos, keys por UID/cola y respuesta única inmutable. Retry idéntico conserva origen y número incluso desde otra sesión; cambio de contenido/perfil o respuesta contradictoria falla sin mutar. Snapshot privado/versionado/acotado con lease exclusiva, validación de corrupción/IDs/keys/capacidad y bloqueo completo ante persistencia incierta. Reopen conserva pendientes/respuestas, sin relanzar procesos, responder automáticamente ni prometer efectos exactamente una vez. La identidad del caller y autorización todavía deben enlazarse en el servicio.

CL SNDPGMMSG ignoraba parámetros como MSGTYPE; ahora tipos inquiry/escape/dinámicos, destinos y duplicados no implementados producen CPF0006 sin imprimir el cuerpo como enviado. Se conservan la forma informativa simple/posicional y literal MSGTYPE(*INFO). La primera corrección detectó una regresión de la forma posicional; se corrigió conservando el test existente y se guardó el log fallido, sin deshabilitar assertions.

Cierre agrupado: **430 tests Rust**, nueve nuevos (siete núcleo, dos CL), formato, Clippy userspace/all-targets, build congelado y scanner aprobados. **492 checks nativos**: 484 regresiones previas del runtime (24 compilación, 53 identidad/compiler/TUI/batch/data areas, nueve runtime identity, 67 DDS, 331 PostgreSQL) y ocho del núcleo/CL. Los ocho prueban procesos independientes, deduplicación, lease, respuesta persistida, preservación de origen/conflictos, permisos privados y CL nativo rechazando inquiry no implementado/conservando INFO. Sus actores son fixtures confiables: NO acreditan autorización de operadores, Socket IPC de mensajes ni espera/reanudación de aplicación. La última ampliación de una assertion de keys duplicadas se revalidó con los siete tests y toda la suite, sin reconstruir binarios cuyas fuentes efectivas no cambiaron.

Evidencia: `output/validation/cloud-inquiry-core-20261008/`, con logs, resumen, prueba negativa conservada y hashes de binarios. No se midió cobertura instrumentada ni se acepta A06/G05/full/instalación. Persistencia incierta se prueba por fallo inyectado después de reemplazo real, sin certificar power-loss. Capacidad acotada rechaza sin evicción; retención/purge, tipos MSGF/MSGQ completos, espera/cancelación/timeout, integración autenticada QSYSOPR y CL/FFI/TUI siguen pendientes. Spool/writers, ampliación de data areas y F06–F13 permanecen completos en el plan.

Preservación/publicación del bloque independiente: commit coherente, bundle `/workspace/linux400-cloud-inquiry-core-20261008.bundle`, evidencia `/workspace/linux400-cloud-inquiry-core-evidence-20261008.tar.gz` y `/workspace/linux400-cloud-inquiry-core-SHA256SUMS`; se verifican clone/fsck/hash, push normal/HEAD/CI y se registra resultado en evidencia. Bundles anteriores intactos. Continuar el endpoint sólo después de resolver la política reportada. La copia externa comprobada del código sigue siendo GitHub; Library sin transferencia confirmada.

## Publicación y recuperación verificadas — data areas, 2026-10-08

El bloque F05 está publicado mediante push normal en `655c07848195c199edca0f090ef1dd453850dbb3`; PR 16 OPEN/draft y remoto confirmaron ese SHA sin force ni cambios de identidad/configuración. CI `https://github.com/andrescastiglia/linux400/actions/runs/37798062758` terminó con success en Tests + smoke y Build ISO. No implica aceptación full/instalada. Checkpoint anterior publicado `89d3c6a` conserva su CI success `37794654465`.

La copia independiente desde GitHub `/workspace/linux400-remote-recovery-check-20261008` recuperó `655c078` y verificó fsck y hashes de data_area.rs, filesystem.rs, catalog.rs y resume.md. El bundle fuente `/workspace/linux400-cloud-data-areas-20261008.bundle` incluye historia completa y pasó clone/fsck/hashes en `/workspace/linux400-data-areas-bundle-recovery-check-20261008`. La evidencia y CI están en `output/validation/cloud-data-areas-complete-check-20261008/`; los intentos fallidos previos se preservan. Al cerrar se entrega también bundle completo del checkpoint documental `/workspace/linux400-cloud-data-areas-checkpoint-20261008.bundle`, archivo de evidencia y SHA256SUMS. La actualización documental no cambia fuentes ni requiere reconstrucción local de los artefactos ya verificados; su nueva publicación/CI se registra en la evidencia.

Continuación: servicios de mensajes inquiry/respuesta con espera/cancelación y persistencia por job/cola según D05/A06; spool/writers, ampliación de data areas, scheduler/classes/job descriptions y F06–F13 mantienen alcance completo. No hay bloqueo técnico ni decisión de producto pendiente para continuar un bloque independiente; G05 y los demás gates siguen abiertos. Library sigue sin transferencia confirmada; GitHub y recuperación independiente son la copia externa comprobada del código.

## Continuación cloud — data areas autenticadas, 2026-10-08

Partida verificada: HEAD/remoto `89d3c6a382199924906a9553ed535a17c8e05236`, misma rama y PR 16 OPEN/draft. Publicación/CI de ese bloque confirmados más abajo. No había cambios ajenos concurrentes; todo el desarrollo y pruebas permanecen exclusivamente en cloud linux400. La autorización vigente cubre push normal de bloques verificados, sin merge/tag/release/deploy.

Se implementó el contrato [D05A](../architecture/D05A-data-areas.md): objeto privado `*DTAARA`, CHAR ASCII imprimible de longitud fija 1–2000 bytes, creación, actualización por rango con padding, display/retrieve estructurados, autoridades por biblioteca/objeto y journal de catálogo. Rangos, overflow, truncamiento, Unicode/control, tipos y parámetros no soportados se rechazan antes de modificar. Cada operación revalida autoridad; USE no concede CHANGE. Namespace común evita colisiones con objetos filesystem y archivos PostgreSQL. Payload versionado y validado; corrupción no se convierte en vacío ni se repara mediante CHGDTAARA. RNMOBJ conserva identidad/valor y DLTOBJ exige ALL y confirmación. Metadata schema 12 describe el subconjunto L2 parcial. Nuevo tipo añadido al contrato compartido sin mover índices previos; no se acredita diferenciación kernel del prefijo DTA ni perfil full.

Siete unit tests nuevos cubren formato/bounds/padding, corrupción y entradas inválidas, persistencia, autoridades/revocación y rename/delete confirmado. Cierre agrupado: **421 tests Rust**, formato, Clippy userspace/all-targets, build congelado y scanner aprobados. **484 checks nativos**: compilación 24, compiler/TUI/FFI/batch/data-area identity 53, runtime identity nueve, DDS 67, PostgreSQL/clientes/autoridades/catálogo/COBOL/registros/DDS/CALL/crashes 331. La sonda prueba propietarios UID 1001/0, rechazo a otro UID, valor/rangos, fallo sin pérdida y lectura del propietario tras reinicio real; la sonda estructurada PostgreSQL verifica colisiones en ambas direcciones y borrado confirmado.

Evidencia aprobada: `output/validation/cloud-data-areas-complete-check-20261008/`, con logs, SHA de binarios y evidencia de publicación/CI/recuperación del bloque anterior. Se conservan los intentos previos: entorno runtime heredado en una ejecución de tests (repetidos después de quitar sólo variables de ejecución); fixture CLI que esperaba tabla sin pedir respuesta estructurada; lectura tras reinicio con identidad administrativa sin autoridad sobre el objeto privado; y falta de limpieza de la nueva data area en el fixture que espera QTEMP vacío. Se corrigieron fixtures y lifecycle; no se deshabilitaron ni debilitaron assertions ni se concedieron autoridades adicionales. Los cambios de fixture sin cambio de fuente reutilizaron binarios; la corrección de lifecycle recibió nuevo cierre completo. No se modificaron credenciales/red/seguridad/permisos persistentes del entorno.

Límites: CHAR ASCII es sólo el primer subconjunto; quedan tipos restantes/Unicode, CLVAR y ABI tipada, locks explícitos, transacciones conjuntas con SQL, copia/integridad/backup calificados y vistas dedicadas. No se acreditan power-loss ni recuperación de una operación DTAARA incompleta mediante prueba específica de caída: se usa el journal existente y se verifica reinicio ordenado. No se midió nueva cobertura instrumentada. F05, mensajes inquiry/respuesta, spool autenticado/writers y F06–F13 permanecen abiertos; no se acepta A06/G05, full, instalación ni ISO final. No hay decisión de producto que bloquee este subconjunto o la continuación independiente de mensajes.

Preservación: commit local coherente, bundle completo `/workspace/linux400-cloud-data-areas-20261008.bundle`, evidencia `/workspace/linux400-cloud-data-areas-evidence-20261008.tar.gz` y `/workspace/linux400-cloud-data-areas-SHA256SUMS`; se verifican bundle, clone/fsck/hash y posterior push normal/HEAD/CI. Copias previas intactas. Recuperación soportada: `git clone -b wip/local-recovery-2026-10-08 /workspace/linux400-cloud-data-areas-20261008.bundle <checkout-cloud-nuevo>` después de `git bundle verify`. Library sigue sin transferencia confirmada; bundle local no equivale a copia externa. La publicación se registra en evidencia al concluir; CI previa no acredita el nuevo commit.

## Publicación verificada — vistas/controles durables, 2026-10-08

El padre confirmó que la autorización de Andrés cubre la publicación normal de bloques verificados. Se verificaron checkout limpio, remoto previo `5ae1d499` y HEAD local `89d3c6a382199924906a9553ed535a17c8e05236` antes del push normal. GitHub y PR 16 OPEN/draft confirmaron ese mismo SHA. CI `https://github.com/andrescastiglia/linux400/actions/runs/37794654465` completó con success Tests + smoke y Build ISO; no acepta instalación/full. La copia independiente `/workspace/linux400-remote-recovery-check-20261008` recuperó ese commit desde origin y pasó fsck. Bundles y checksums previos intactos. La nota anterior de entrega local queda superada sólo para ese bloque por esta publicación comprobada.

## Continuación cloud — vistas y controles durables TUI/FFI, 2026-10-08

Partida verificada en este entorno exclusivamente: rama `wip/local-recovery-2026-10-08`, HEAD publicado `5ae1d499ac0bde22a4e69f9a34f48a9dff921684`, PR 16 OPEN/draft y remoto coincidente, sin cambios concurrentes ajenos. Se conserva el alcance maestro y los commits anteriores. La publicación anterior y CI success (`37788579988`) no acreditan este bloque nuevo ni aceptación operacional.

WorkManagement autenticada consulta WRKUSRJOB USER(*ALL) con visibilidad autorizada, muestra número durable/JobQ y conserva selección/acciones por identidad (número, UID/perfil, nombre, comando y cola), sin usar PID como referencia. Hold/release/end y WRKJOB comparten la sesión; cada control revalida la identidad y END requiere confirmación. Cancelar conserva el job pendiente; el acuse de fin expresa intención y no simula salida. El filtro recorre los nombres reales de subsistemas, incluidos QBATCHSBS y subsistemas adicionales. WRKJOB obtiene metadata y DSPJOBLOG del servicio, borra caché ante rechazo y no realiza RPC por frame. La pestaña spool indica explícitamente su implementación autenticada pendiente y no lee archivos locales.

La respuesta agrega SUBSYSTEM, COMMAND y STATE conservando las ocho columnas previas. JobView valida número/UID, esquema, duplicados, enum y coherencia estado/PID antes de exponer filas: Held y RunningHeld se distinguen aunque STATUS sea HELD. Un rechazo o protocolo inválido no se transforma en lista vacía exitosa. Wrappers FFI WRKACTJOB/WRKJOB/HLDJOB/RLSJOB/ENDJOB configurados remiten al servicio, guardan CPF/resultados y no buscan registry/PID local. ENDJOB exige CONFIRM(*YES), sólo elimina ese parámetro de confirmación y conserva los demás para validación autoritativa. Error local de parsing limpia el resultado previo y fija CPF0006 sin imprimir una respuesta adicional. Una sesión FFI ya vinculada sigue autenticada aunque se retire la configuración ambiental, incluidos fallos terminales.

Cierre agrupado: **414 tests Rust**, **14 nuevos**, formato y Clippy userspace/all-targets con warnings denegados, build congelado y scanner de stubs aprobados. Integración completa: **473 checks** (compilación 24, compiler/TUI/FFI/batch identity 42, runtime identity nueve, DDS 67, PostgreSQL/clientes/autoridades/catálogo/COBOL/registros/DDS/CALL/crashes 331). Después de corregir el filtro se recompiló TUI, se repitieron los 414 tests y los 42 checks de identidad con sus artefactos finales; componentes y escenarios no afectados se reutilizan. La sonda prueba controles pendientes y cancelación con UID 1001/0, persistencia de sesión FFI, número inexistente y confirmación requerida; las pruebas reales de suspensión/fin del ejecutor permanecen en la suite del manager. No se mide nueva cobertura instrumentada ni se certifica control visual de un proceso suspendido desde la pantalla.

Evidencia aprobada: `output/validation/cloud-job-controls-release-check-20261008/`, con logs, resumen y SHA de artefactos. El intento previo fallido por salida adicional FFI permanece en `output/validation/cloud-job-controls-20261008/`; no se deshabilitaron tests ni se modificaron credenciales/red/seguridad/permisos persistentes. PostgreSQL multi-UID se ejecutó en el contexto aprobado, con contenedores descartables sin datos reales. No se usó otro equipo.

Preservación al cerrar: commit local coherente y bundle completo `/workspace/linux400-cloud-job-controls-20261008.bundle`; evidencia `/workspace/linux400-cloud-job-controls-evidence-20261008.tar.gz`; checksums `/workspace/linux400-cloud-job-controls-SHA256SUMS`. Bundles/evidencias anteriores intactos. Este bloque se entrega listo para subir: no hay nueva publicación remota en esta ejecución; la reserva histórica al padre quedó superada: publicación normal y CI son parte de la tarea autorizada. El PR permanece draft/WIP en el HEAD anterior; su CI no cubre el nuevo commit. Recuperación soportada: `git bundle verify` y `git clone -b wip/local-recovery-2026-10-08 /workspace/linux400-cloud-job-controls-20261008.bundle <checkout-cloud-nuevo>`. Una copia local no es almacenamiento externo; Library sigue sin transferencia confirmada.

Continuación independiente: mensajes inquiry/respuesta y data areas autenticadas, spool/writers por número durable, luego ampliar contratos de admisión/job descriptions/classes/cgroups/ejecución larga y reconciliación según D05. Registro PID directo separado, scheduling periódico/timezones y recorridos A05–A07 siguen pendientes. F05 y F06–F13 completos permanecen abiertos; no se aceptan G02/G05, perfil full, instalación ni ISO final desde este bloque dev.

## Continuación cloud — envío batch desde TUI, 2026-10-08

Partida publicada: `41037e5bc2166292dec03c60810d33a29a4b83f9`, PR 16 OPEN/draft. SBMJOB TUI usa ahora la sesión autenticada compartida, sin proceso CLI externo ni USER proporcionado por el formulario. El usuario está fuera del ciclo de foco; CMD vacío exige entrada explícita de CALL PGM(...), JOB y JOBQ son obligatorios. Sólo la respuesta CPF0000 acredita admisión durable. Tras éxito vuelve a la pantalla anterior y conserva el número en el mensaje de sesión. CPF de rechazo mantiene el formulario; error de transporte deja la sesión terminal y no reconecta/reenvía ni ejecuta ruta local. Se corrigió también la salida CLI local no cero que antes se presentaba como job enviado.

Seis unit tests nuevos verifican conexión compartida, omisión de USER incluso ante valor de formulario falsificado, foco/ayuda, campos obligatorios/cancelación, rechazo CPF, transporte terminal y salida CLI fallida. La sonda TUI real envía jobs por UID 1001 y 0 en el contenedor descartable: verifica identidad, número durable, independencia de sesión, cola retenida, desconexión, reinicio y resultado/log del ejecutor. El secreto fixture y programas siguen aislados; sólo las copias temporales de binarios reciben modo ejecutable.

Cierre agrupado: 400 tests Rust, formato, Clippy userspace/all-targets, build congelado y scanner aprobados; 461 checks nativos (compilación 24, compiler/TUI/batch identity 30, runtime identity nueve, DDS 67, PostgreSQL/clientes/autoridades/catálogo/COBOL/registros/DDS/CALL/crashes 331). Evidencia y SHA de artefactos: `output/validation/cloud-submit-tui-20261008/`. Se reutilizan los componentes sin cambios de fuente. No se midió cobertura instrumentada nueva ni se aceptan gates operacionales/full.

Consultas/control TUI y FFI siguen pendientes de migración al número durable; el envío vuelve al menú y no lo confunde con PID del registry histórico. Se conservan límites batch de D05 (CALL, deadline 30 s, recuperación conservadora sin retry), servicios F05 restantes y F06–F13 completos. El cierre conservará nuevo commit, bundle completo y evidencia en `/workspace/linux400-cloud-submit-tui-20261008.bundle`, `/workspace/linux400-cloud-submit-tui-evidence-20261008.tar.gz` y `/workspace/linux400-cloud-submit-tui-SHA256SUMS`, verificará push normal/HEAD del PR y acompañará su CI. Bundles anteriores intactos; Library sin transferencia confirmada.

## Publicación cloud verificada — 2026-10-08

El titular agregó acpaysa como colaborador. La API oficial del mismo executor confirmó `permissions.push: true`; checkout limpio en `41037e5bc2166292dec03c60810d33a29a4b83f9`, remoto todavía en `64ebd917` y ascendencia verificada. El push normal publicó cinco commits sin force ni cambios de credenciales/configuración. PR 16 está OPEN/draft, misma rama y mismo HEAD, e incluye `02dab39`, `f6d4530`, `6bb43c1`, `7e9cfbf`, `41037e5`. Los 403 previos quedan como evidencia histórica, superados por este acceso concedido.

CI de ese HEAD: `https://github.com/andrescastiglia/linux400/actions/runs/37786349057`, completado con success en Tests + smoke y Build ISO; no acredita aceptación instalada/full. Los bundles completos anteriores se conservan y sus checksums fueron revalidados. Library sigue sin transferencia confirmada, pero los commits están respaldados en GitHub. No se atribuye recuperación instalada ni certificación full/operacional. Continuar F05 por bloques verificados, preservando el plan maestro.

## Continuación cloud linux400 — vistas autenticadas, 2026-10-08

Partida: `7e9cfbf1ecce3ea74a7ab6e9d9e9912f29467ab8`. Bloque adicional de consultas F05: WRKUSRJOB filtra por UID autenticado por defecto y acepta USER(*CURRENT|*ALL); *ALL conserva el filtro de autoridad y no otorga acceso. Otros valores USER fallan explícitamente. WRKACTJOB muestra sólo Starting/Running/RunningHeld/Ending; WRKJOB conserva consulta individual y WRKUSRJOB mantiene historial. No se migra TUI/FFI/registry histórico ni se cierra el alcance F05.

Se agregó un unit test de usuario/estado/historial y cuatro checks nativos sobre UID reales. Cierre agrupado: 394 pruebas Rust, formato, Clippy userspace/all-targets, build congelado y scanner aprobados; integración 459 checks (24 compilación, 28 compiler/batch identity, nueve runtime identity, 67 DDS, 331 PostgreSQL). Evidencia y manifest de binarios en `output/validation/cloud-job-views-20261008/`. No se deshabilitan pruebas ni se acepta ningún gate operacional/full.

Preservación Library solicitada: se leyó la skill oficial y se descargaron sus tres helpers actuales completos a un directorio privado. Dos ejecuciones del flujo oficial fallaron antes de preparar uploads: `hosted apps tools/list request failed: network`, tanto en sandbox como en contexto aprobado. No se modificaron credenciales/red/permisos ni se cambió de ruta. No hay IDs Library ni recuperación remota verificada. Los archivos locales anteriores permanecen intactos; no se presume transferencia o restauración automática en otra tarea.

Nuevo bundle completo: `/workspace/linux400-cloud-job-views-20261008.bundle`; evidencia adicional `/workspace/linux400-cloud-job-views-evidence-20261008.tar.gz`; SHA-256 en `/workspace/linux400-cloud-job-views-SHA256SUMS`. Recuperar con `git clone -b wip/local-recovery-2026-10-08 /workspace/linux400-cloud-job-views-20261008.bundle /workspace/linux400-job-views-recovered`, previa transferencia explícita y `git bundle verify`. El cierre verifica historia completa, HEAD y árbol limpio. El push 403 por acpaysa no se reintentó.

Siguen abiertos el contrato batch operacional completo, consultas/pantallas autenticadas restantes, mensajes inquiry/respuesta, data areas, spool/writers y F06–F13. Continuar según D05 y dependencias del plan; todo permanece WIP.

## Continuación cloud linux400 — ejecutor batch autenticado, 2026-10-08

Partida de este bloque: `6bb43c1` sobre los commits locales `02dab39` y `f6d4530`; se conservó el alcance maestro completo. El daemon ahora es dueño del scheduler persistente y despacha CALL nativo mediante sesión autenticada independiente con QTEMP propio, biblioteca/lista restauradas y revalidación de identidad y autoridades de programa/cola/subsistema. El envío no admite USER proporcionado por el cliente ni referencias al QTEMP del submitter. Sólo CMD(CALL PGM(...)) está conectado en esta primera ruta; otros ejecutores se rechazan explícitamente.

Colas y subsistemas gobiernan prioridad/FIFO y cupos reales. HLD/RLSJOBQ, CHGJOBQ(MAXACT), STR/ENDSBS y CHGSBSD(MAXACT) persisten decisiones; ENDSBS detiene nuevos despachos, no termina jobs existentes. HLD/RLSJOB y ENDJOB controlan grupos propiedad del ejecutor con identidad PID/boot/start, conservando el Child sin reap hasta terminar señales/limpieza. STOP se observa antes de marcar hold; fin sólo pasa a ENDED cuando se observa exit/signal. Fallos intentan restaurar control; incertidumbre bloquea despacho. Un panic del worker detiene el dueño para recuperación. Se corrigió además la limpieza de registro fallido para no señalizar un PID después de reap.

WRKJOB/DSPJOBLOG consultan número durable y restringen visibilidad/control por propietario o *ALL de cola. WRKACTJOB/WRKUSRJOB ofrecen la lista de jobs durables autorizados, incluidos terminados. Esquema v2 migra v1, conserva pendientes/resultados y registra intentos inciertos como Interrupted. RCVJOB exige *ALL y CONFIRM(*YES), no hace retry ni certifica ausencia de efectos. Logs privados persistidos; límite explícito de respuesta. La desconexión del submitter no cancela batch.

Las pruebas se desarrollaron con el código: nueve tests de manager/executor, uno de migración v1 y uno de limpieza tras registro fallido. Acreditan procesos Linux reales, resultados/logs/QTEMP, hold/release/end, permisos, cola retenida tras reapertura, revalidación de autoridad, interrupción y worker panic. La sonda Docker verifica UID 1001 y 0, política root lógico → OS nobody, privilegios del programa, envío retenido, desconexión de submitter y reinicio real del daemon antes del despacho. No se cambiaron permisos de artefactos fuente ni configuración permanente.

Evidencia: `output/validation/cloud-batch-release-check-20261008/` conserva formato, Clippy userspace/all-targets, suite Rust, build congelado, scanner, integración nativa y manifest SHA-256 de artefactos. Cierre Rust: 393 tests aprobados (11 nuevos en este bloque); integración CL/C/COBOL 24, compiler/batch identity 24, runtime identity 9, DDS 67 y PostgreSQL con clientes/autoridades/catálogo/COBOL/registros/DDS/CALL/crashes 331: total 455. No se midió cobertura instrumentada nueva. Los logs preliminares y fallos de fixture se conservan en la evidencia adicional; no se deshabilitaron pruebas. PostgreSQL se ejecuta en contexto aprobado fuera del namespace que confunde UID Docker, sin modificar el mapa ni crear cuentas host.

Límites: permanece el deadline CALL de 30 segundos (incluido hold); faltan política de jobs largos, cgroups/classes/job descriptions, admisión/comandos completos, planificación periódica/timezones y reconciliación operacional de descendientes no registrados. Registry PID directo, FFI y pantallas de jobs TUI no se migran ni se certifican por este bloque. Mensajes inquiry/respuesta, data areas, spool autenticado/writers y F06–F13 siguen pendientes conforme al plan. No se acepta D05/G02/G05, perfil full, ISO ni ningún gate operacional desde estos tests dev.

Publicación: el padre autorizó push normal de commits verificados a la misma rama draft WIP. El único intento actual fue rechazado por GitHub con HTTP 403: `Permission to andrescastiglia/linux400.git denied to acpaysa`. No se reintentó, no se modificaron credenciales/red/seguridad ni se buscó eludirlo. Lectura posterior confirmó remoto todavía en `64ebd917fa0c9b46b78a5af0751c3e4dc38691c8`. El ajuste necesario es que la conexión GitHub utilizada por este entorno tenga identidad autorizada con escritura en ese repositorio; debe gestionarlo el usuario/padre. No hubo merge, tag, release, deploy ni publicación de paquetes.

Preservación: commits locales coherentes y bundle completo `/workspace/linux400-cloud-batch-20261008.bundle`; evidencia `/workspace/linux400-cloud-batch-evidence-20261008.tar.gz`. El cierre verifica bundle y SHA-256 y reporta HEAD exacto. Recuperación soportada en otro checkout cloud:

```sh
git bundle verify /workspace/linux400-cloud-batch-20261008.bundle
git clone -b wip/local-recovery-2026-10-08 \
  /workspace/linux400-cloud-batch-20261008.bundle /workspace/linux400-batch-recovered
```

Se conservan también el bundle y evidencia anteriores (`linux400-cloud-continuation-20261008.bundle`, `linux400-cloud-evidence-20261008.tar.gz`). No se afirma que un bundle local se restaure automáticamente en una tarea nueva: el padre debe transferir/verificar estos artefactos. Siguiente bloque: ampliar el contrato batch y vistas autenticadas según D05; continuar servicios F05 independientes (mensajes con respuesta, data areas, spool/writers) respetando dependencias y alcance F06–F13.

## Cierre cloud linux400 — integración y preservación, 2026-10-08

Bloques locales previos: `02dab39` (tandas/ayuda TUI) y `f6d4530` (núcleo durable F05). Se completó además la adaptación de fixtures multiusuario al umask restrictivo: runtime/clientes usan copias temporales readonly ejecutables; la prueba del compilador ajusta sólo copias dentro de su contenedor descartable. Los artefactos fuente siguen en modo 0700. No se modificaron usuarios, credenciales, red ni permisos persistentes.

El primer intento PostgreSQL en sandbox no distinguía UID 1 de 65534: `/proc/self/uid_map` sólo tenía `1000 0 1`. La revisión automática permitió ejecutar la misma prueba descartable fuera de ese namespace. No se cambió el mapa ni se sustituyeron identidades. Esa ejecución encontró la sonda TUI histórica que esperaba revoke con un solo Enter; se adaptó al nuevo modal comprobando que el grant se mantiene antes de confirmar y preservando las aserciones originales sobre el resultado. Se agregó prueba integrada de dos revocaciones, cancelación conjunta y objeto PF reemplazado durante la confirmación.

| Evidencia final | Resultado |
| --- | --- |
| Formato y Clippy userspace; build congelado | Aprobados en bloque F05; Clippy TUI y build de la sonda repetidos tras modificarla. |
| Suite Rust userspace | 382 aprobadas, incluidas 33 unit tests nuevos (14 TUI y 19 scheduler). |
| Compilación real CL/C/COBOL | 24 comprobaciones aprobadas. |
| Identidad del compilador / sesión entre UID | 15 / 9 comprobaciones aprobadas en contenedores aislados. |
| DDS compiler | 67 comprobaciones aprobadas. |
| PostgreSQL, clientes, autoridades, catálogo, COBOL, registros, DDS, CALL y crashes | 331 comprobaciones aprobadas fuera del namespace limitado. Incluye la tanda de autoridades TUI real. |
| Scanner de stubs | Aprobado. |

Total de integración nativa: 446 comprobaciones, consolidadas desde los componentes exitosos. El orquestador inicial falló y no se presenta como un único run exitoso; sus logs y los dos intentos PostgreSQL fallidos se conservan. Informes finales en `output/validation/cloud-integration-20261008/consolidated-summary.json`, reportes JSON por componente y logs. El manifest `native-artifacts.json` identifica los binarios preconstruidos usados por SHA-256, tamaño y modo. No se volvió a compilar código sin cambios salvo variantes de dependencias resueltas por Cargo al construir la sonda.

Reproducción: activar `env.sh`, retirar las cinco variables runtime/root/run/spool como se describe abajo y usar los comandos del checkpoint. La integración completa usa `python3 scripts/test/test_runtime_toolchain.py --bin-dir target/debug --cobol-toolchain-root /workspace/.linux400-env/sysroot --evidence-dir output/validation/<directorio-nuevo>`; requiere un contexto cloud donde el servicio vea los UID Docker distintos. En el sandbox de un solo UID, sólo los cuatro primeros componentes pueden acreditarse allí y el componente `test_runtime_database.py --clients --authorities --catalog --cobol --records --dds --call` debe ejecutarse fuera de ese namespace mediante ejecución aprobada. No recrear cuentas ni cambiar permisos del host para hacerlo.

Publicación remota nueva no ejecutada. Rama WIP preservada en commits locales. Bundle completo previsto en `/workspace/linux400-cloud-continuation-20261008.bundle`; verificar con `git bundle verify` y recuperar en otro checkout cloud con `git clone -b wip/local-recovery-2026-10-08 /workspace/linux400-cloud-continuation-20261008.bundle /workspace/linux400-recovered`. Evidencia separada en `/workspace/linux400-cloud-evidence-20261008.tar.gz`. El cierre del turno verificará bundle, SHA y árbol limpio; esa reserva histórica queda superada por la autorización vigente de publicación normal y seguimiento de CI.

Siguiente trabajo: integrar el dueño único del scheduler y executor autenticado siguiendo D05; los restantes servicios F05 y F06–F13 se conservan completos. La consola queda ampliada en las tres listas solicitadas, con el ciclo autenticado de perfiles y otras listas aún pendientes. Las pruebas PG/UID acreditan los recorridos citados del runtime; no convierten el núcleo de scheduler en servicio operacional. No se aceptaron D05/G02/G05 ni ningún gate, no se midió cobertura nueva y no se certificaron kernel/ZFS/full, backup consistente, instalación, ISO ni aceptación humana.

## Continuación cloud linux400 — base F05, 2026-10-08

Después del bloque de consola `02dab39`, se implementó `libl400::scheduler` y el contrato parcial [D05](../architecture/D05-durable-scheduler.md). Snapshot versionado y privado con exclusión de dueño, números de job monótonos, contexto persistido, prioridad/FIFO, hold/cancel pendientes y cupos por cola/subsistema. `Starting` se confirma antes del lanzamiento y consume cupo. Reinicio conserva pendientes/resultados y registra intentos inciertos como `Interrupted`; bloquea nuevos despachos hasta reconciliación explícita sin retry. Identidad de proceso: PID + boot ID + start ticks. Errores de persistencia de resultado incierto bloquean la instancia hasta reapertura.

Cierre userspace: 382 pruebas aprobadas, incluidas 19 nuevas del núcleo F05 y 14 nuevas TUI; formato, Clippy de todos los targets userspace, build congelado y scanner de stubs aprobados. Evidencia en `output/validation/cloud-f05-20261008/{scheduler-summary.json,workspace-tests.log,clippy.log,build.log,stubs.log}`. Se conserva también el primer log con una expectativa de recuperación anterior al bloqueo/reconciliación; se corrigió la aserción y pasó la suite completa, sin deshabilitar pruebas.

Docker pudo descargar la imagen PostgreSQL fijada y la imagen Ubuntu de identidad. La integración CL/C/COBOL local aprobó 24 verificaciones. El primer recorrido multiusuario falló porque el fixture compilado/copias de binarios conservó modo 0700 bajo el umask restrictivo cloud; el UID del worker no podía leer el ejecutable fixture. No se cambian permisos de artefactos fuente ni se relaja runtime/autoridades; el siguiente bloque corrige únicamente copias descartables del fixture y repite la integración.

El núcleo scheduler todavía NO está conectado con `SBMJOB`, daemon, CLI/FFI ni TUI. No lanza ni señaliza procesos; hold/end de jobs reclamados se rechaza explícitamente. Pendientes: dueño del store en servicio y executor con identidad autenticada, contexto/QTEMP, controles efectivos de procesos, comandos/colas/subsistemas/job descriptions/classes y reconciliación de workers. También siguen abiertos planificación periódica/timezones/omisiones, inquiry y respuestas, data areas, spool autenticado y writers, F06–F13 e ISO. No se aceptan D05/G02/G05 ni ningún gate desde estas pruebas dev.

## Continuación cloud linux400 — consola, 2026-10-08

Checkout limpio verificado en `64ebd917fa0c9b46b78a5af0751c3e4dc38691c8`, rama `wip/local-recovery-2026-10-08`; `git ls-remote` confirmó el mismo SHA remoto. PR 16 draft WIP es la partida publicada proporcionada por Andrés. La nota histórica de push rechazado abajo quedó superada por esa publicación; no se probó escritura ni se hizo push en esta continuación. No había builds/tests/runtime concurrentes. Docker responde, sin imágenes. Sólo se usó `/workspace/linux400` en este entorno cloud. `.agents` no contiene skills, únicamente workflows de compilación.

Bloque de consola: WRKACTJOB, WRKUSRPRF y DSPOBJAUT capturan las opciones y destinos en orden de fila. Confirmaciones individuales de fin, disable y revoke; cancelación/error/destino cambiado detiene la tanda. Los detalles continúan al cerrar y WRKJOB al volver. Refresh conserva identidad; auto-refresh no borra Opt aún no enviados ni cambia una confirmación. Ayuda y teclas corresponden al modal. El detalle de perfil ahora se presenta en el cuerpo. Rename local rechaza nombres inválidos y destinos existentes.

Validación: formato del workspace y Clippy de todos los targets TUI aprobados; 147 unit tests TUI y 27 tests de integración aprobados, incluidos 14 nuevos. Evidencia en `output/validation/cloud-console-20261008/{summary.json,tests.log,clippy.log}`. Nuevas pruebas de autoridades y perfiles usan objetos locales reales; jobs usan fixtures para navegación y comprueban que un registro ausente impida señalizar. Renderizado de modales/detalles en 80×24 y 132×27. No se acreditan tandas PostgreSQL, separación entre UID, control de procesos vivos, cobertura instrumentada ni perfil full. La validación previa de catálogos/compiladores permanece histórica y no se vuelve a atribuir a esta revisión.

Siguiente bloque: F05, empezando por contrato D05 y persistencia/recuperación del scheduler; conservar F06–F13 y todos los gates abiertos. El backend anterior de jobs todavía no tiene identidad de proceso robusta ni scheduler efectivo. Perfiles todavía utilizan operaciones locales y el ciclo autenticado/special authorities sigue pendiente. La validación previa de las demás partes no se ha repetido sin cambios de fuente.

## Checkpoint de Codex Cloud — 2026-10-08

Se retomó `wip/local-recovery-2026-10-08` en el commit recuperado `335b45a8a75e7dda9f999884fce8245c8f56945d`, conservando el checkout previo y un bundle de sus referencias. La continuación utiliza el checkout real; el lockfile recuperado permite builds congelados y ya no necesita la copia auxiliar preparada para main.

Se reprodujo sin root la falla paralela de CI: pruebas de spool, SQL y PDM compartían cambios de `L400_SPOOL_DIR`/`L400_ROOT`. Los fixtures que cambian configuración global se ejecutan ahora en procesos independientes, con sus aserciones originales. El helper exige que el escenario exacto ejecute una prueba y pase; no convierte un proceso sin pruebas en éxito. La suite general conserva ejecución paralela; no se modificaron permisos, autenticación ni lógica de spool.

WRKLIB y WRKOBJ envían todas las opciones de fila en orden. Continúan al regresar de pantallas hijas, confirman cada mutación, cancelan el resto ante error/cancelación y comprueban la selección original antes de una mutación. La identidad persistente de objetos y bibliotecas locales impide aplicar una opción al reemplazo con el mismo nombre. F5 conserva el destino seleccionado; F1 y el pie de pantalla siguen la entrada y confirmación activa. Los límites existentes de mutación de bibliotecas en el servicio se mantienen explícitos.

| Control en este entorno | Resultado |
| --- | --- |
| Build userspace congelado, formato y Clippy de todo userspace | Aprobados. |
| Suite userspace en serie | 349 pruebas aprobadas; incluye 18 nuevas de catálogo/TUI. |
| Suite unitaria TUI paralela | 133 aprobadas; cinco repeticiones adicionales con ocho hilos. |
| Compilación real mediante servicio autenticado | 24 verificaciones CL/C/COBOL aprobadas, incluido PDM/SEU. |
| Compilador DDS | 67 verificaciones aprobadas. |
| Scanner de stubs silenciosos | Aprobado. |
| Runtime `dev` | Inicio repetible, sesiones, catálogo y reinicio verificados. |

Evidencia en el entorno: `output/validation/cloud-20261008/summary.json`, logs y reportes de compilación/DDS. Las 18 pruebas nuevas operan el catálogo local mediante el contrato público de teclas y pantallas y revisan ambos tamaños de presentación. No certifican la misma tanda contra PostgreSQL ni entre distintos UID.

Docker responde, pero la descarga de la imagen PostgreSQL fijada por el repositorio agotó su timeout y no había imágenes precargadas. No se revalidaron integración PostgreSQL ni separación entre UID, perfil kernel/ZFS, cobertura instrumentada, ISO ni aceptación operacional. La integración nativa CL/C/COBOL no depende de ese contenedor y sí se ejecutó. La copia de archivos sigue sin acreditar backup consistente de PostgreSQL.

El push autorizado fue rechazado por GitHub: el proxy autentica como `acpaysa`, sin escritura sobre el repositorio. La API de PR también devolvió HTTP 403. Los commits y un bundle de continuación se conservan en el entorno; no se consideran subidos ni restaurados en una tarea nueva. La publicación Cloud y la restauración deben verificarse después de resolver el acceso y usar los controles de la interfaz.

### Siguiente bloque

Extender el mismo contrato de opciones múltiples y ayuda a trabajos, perfiles y autoridades. Después continuar F05 (scheduler persistente, colas/subsistemas efectivos, recuperación de jobs, mensajes con respuesta, data areas, spool autenticado y writers), F06/F07 y F08–F13 en el orden del plan completo. Esta entrega no cierra el bloque de consola completo ni ningún gate y no produce la ISO final.

### Reproducción de este checkpoint

```sh
cargo build --locked --workspace --exclude l400-ebpf --lib --bins --examples
cargo fmt --all --check
cargo clippy --locked --workspace --exclude l400-ebpf --all-targets -- -D warnings
cargo test --locked --workspace --exclude l400-ebpf --no-fail-fast -- --test-threads=1
cargo test --locked -p os400-tui --lib -- --test-threads=8
python3 scripts/test/test_service_compilation.py --bin-dir target/debug \
  --cobol-toolchain-root /workspace/.linux400-env/sysroot \
  --evidence output/validation/cloud-20261008/service-compilation.json
python3 scripts/test/test_dds_compiler.py --compiler target/debug/l400-dds \
  --evidence output/validation/cloud-20261008/dds-compiler.json
bash scripts/test/test_no_v1_silent_stubs.sh
```

En Cloud, activar `/workspace/.linux400-env/env.sh` y, antes de las pruebas, retirar `L400_RUNTIME_SOCKET`, `L400_RUNTIME_FD`, `L400_ROOT`, `L400_RUN_DIR` y `L400_SPOOL_DIR` de esa shell para que cada fixture utilice su servicio y datos propios. `start.sh` recrea el servicio autenticado `dev`; PostgreSQL se mantiene sin configurar. El sign-on interactivo sigue usando cuentas Linux/PAM; no se creó una credencial de operador.

## Evidencia histórica conservada

## Estado conservado

El trabajo anterior permanece en el árbol local. Al retomar no había procesos de construcción ni pruebas de Linux/400 activos. No se descartaron modificaciones anteriores.

Último bloque: continuación de PDM/SEU y spool local. PDM permite elegir cada archivo SRC accesible; conserva la selección al actualizar y detiene opciones pendientes si desaparece un miembro. SEU confirma el descarte al recargar o regresar, conserva el salto de línea final y reinicia Undo tras guardar/recargar. Spool consulta primero los atributos persistidos, respeta el directorio prioritario de WRKSPLF y conserva selección por ruta. El visor recarga con F5 y pagina según la altura disponible. La ayuda describe la operación activa; las listas sin Opt muestran selección y cursor.

Por instrucción del usuario, se agruparon cambios y se recompilaron únicamente TUI y sus ejemplos en el target nativo. Runtime, biblioteca, compiladores y eBPF se reutilizaron. Las correcciones detectadas por pruebas, Clippy y revisión visual se validaron incrementalmente. No se generaron nuevos artefactos de cobertura instrumentada.

| Control actual | Resultado |
| --- | --- |
| Formato del workspace y Clippy de TUI | Aprobados. |
| Pruebas de TUI, en serie por uso de entorno compartido | 142 aprobadas: 133 unitarias y nueve de integración/captura. |
| Integración real | 155 verificaciones con runtime nativo preconstruido. |
| Capturas | PDM, SEU, confirmación y spool en 80×24/132×27. |

Evidencia actual: `output/validation/pdm-resume-summary.json`, logs `pdm-resume-*.log` y `pdm-resume-display/`. Las pruebas de spool de este bloque acreditan el backend local y la presentación; no acreditan spool autenticado, writers ni retención operacional. La cobertura histórica siguiente corresponde a la revisión anterior.

El bloque previo validó presentación clásica y teclado de consola: acceso sin credenciales precargadas, F4/F9, banco F13–F24 y navegación con estado. Se eliminaron parámetros de prompting inventados y comandos de historial de demostración.

| Control | Resultado |
| --- | --- |
| Formato y Clippy de TUI | Aprobados. |
| Pruebas de TUI | 126 aprobadas, incluidas capturas completas, campos y navegación. |
| Integración real | 155 verificaciones de clientes, catálogo y autoridades aprobadas. |
| Capturas | Acceso, MAIN 80/132 y prompting renderizados y revisados. |
| Cobertura de líneas de TUI | 57,9%; teclado 100%; acceso 83,8%; subfile 92,7%. |

Evidencia: `output/validation/classic-summary.json`, logs `classic-*.log`, capturas en `classic-display/`. La cobertura selecciona ejecutables actuales y perfiles nuevos; excluye fuentes de ejemplos y pruebas de integración. La creación de recursos para la prueba de apagado fue adelantada para eliminar una carrera con las consultas de cancelación.

El bloque previo conserva su evidencia en `program-calls-summary.json`: CALL CL/C/COBOL en un mismo job y overrides por job/nivel, incluidos retorno con error, QTEMP y transacciones. Registró 310 pruebas Rust, 445 verificaciones de integración y nueve scripts funcionales. La cobertura global histórica de 51,2% requiere recalificación con ejecutables de una misma revisión; no se utiliza para cerrar gates.

## Continuación

El plan completo permanece abierto. Continuar la generalización de opciones múltiples y ayuda específica en las otras listas; PDM/SEU y spool ya tienen los comportamientos parciales documentados en CONSOLE.md. Priorizar después el scheduler persistente y los servicios F05: colas/subsistemas efectivos, recuperación de jobs, mensajes con respuesta, data areas, spool autenticado y writers. Completar las brechas F06/F07: journal operacional, DDS, RPG, archivos COBOL, SQL embebido, módulos, pantallas/reportes y aplicación de aceptación. F08–F13 requieren operación integrada, respaldo, mantenimiento, instalación y calificación. Mantener el alcance funcional completo.

No se generó la ISO final. Su construcción corresponde después de completar y corregir las capacidades requeridas. El smoke de copia de archivos no acredita respaldo consistente del servicio PostgreSQL.

## Artefactos y reproducción

Los binarios nativos están en `target/debug`; los instrumentados históricos, en `target/llvm-cov-target/debug`. Este bloque validó los nativos; los instrumentados necesitan reconstrucción antes de medir fuentes modificadas.

Validación actual sin cobertura adicional:

```sh
cargo test -p os400-tui --no-fail-fast -- --test-threads=1
cargo clippy -p os400-tui --all-targets -- -D warnings
python3 scripts/test/test_runtime_database.py --bin-dir target/debug \
  --clients --authorities --catalog \
  --evidence output/validation/pdm-resume-runtime.json
target/debug/examples/classic_capture output/validation/pdm-resume-display
python3 scripts/test/render_tui_capture.py output/validation/pdm-resume-display
```

Reproducción de la cobertura histórica, sólo cuando corresponda recalificarla:

```sh
python3 scripts/test/test_runtime_toolchain.py \
  --bin-dir target/llvm-cov-target/debug \
  --toolchain-bin-dir target/debug \
  --profile-dir target/llvm-cov-target \
  --cobol-toolchain-root /tmp/linux400-cobol-toolchain/root
python3 scripts/test/report_tui_coverage.py \
  --test-log output/validation/classic-coverage-tests.log \
  --bin-dir target/llvm-cov-target/debug \
  --profile-dir output/validation/classic-profile-raw \
  --output output/validation/classic-coverage.json
```

La instalación GnuCOBOL indicada es temporal; si desaparece, utilizar una instalación equivalente o el compilador del host. PostgreSQL y las pruebas de identidad requieren Docker. No reconstruir artefactos sin cambios de fuente o una necesidad de validación identificada.
