# D07ER — canal terminal existente y sesión SQL compartida

## Recorrido conectado en código

La entrada `serve_connection` conserva un `own_services::Job` por conexión y
presta exclusivamente su canal ya autenticado al CALL resource3. Se mantiene
el wrapper existente de solicitud/historia; no hay dispatcher alternativo.
`own_services::display::invoke` prepara un `CatalogedExchange` con un puerto
local de catálogo de sólo lectura derivado del Session autenticado: no hace
RPC anidado por el stream que espera eventos ni toma otro JobSession.
El puerto revalida namespace, identidad, autoridades existentes del comando
L400DSPDSP y del objeto, OBJID y contenido canónico en cada etapa del Exchange.

El grafo revisado completo debe declarar un único contrato de pantalla exacto.
Una aplicación *PGM/RSPGM3 guarda opcionalmente DISPLAY con layout versionado;
L400BNDSRV ACTION(*PGM) lo valida al publicar metadata. Alias, referencia,
OBJID y digest proceden de Requirements fijados, no autorizan por sí mismos.
Faltantes o discrepancias fallan antes del mapeo nativo y de enviar una pantalla.
Ninguna entrada de cliente construye Approval ni cambia admisión o autoridades.
Las definiciones instaladas de CALL/L400BNDSRV requieren revisión/bootstrap
con los parámetros nuevos; no se ejecutó ese cambio de catálogo aquí.

El cliente solicita `CALL ... DSPMODE(*CHANNEL)` explícitamente. La respuesta
normal de protocolo1 anuncia L400DSPF1_HANDOFF y una operación monotónica del
job; luego ambos extremos usan el codec DSPF1 existente, finalmente vuelven a
la respuesta normal de CALL. UID/perfil/job y ruta correlacionan la capacidad
existente: metadata y números de operación no autentican un canal nuevo.
No hay sockets, servicios, puerto, negociación TN5250 ni autenticación nuevos.

Client/RuntimeSession conserva un solo lector/escritor hasta terminar el pump.
No puede adoptar otro owner, reutilizar operación, emitir una solicitud anidada
ni reconectar ante error. El broker heredado de un programa no se convierte en
terminal. Una operación incompleta o un error de framing/IO deja el canal
terminal: la entrada no vuelve a interpretar esos bytes como comandos.
`DisplayLoan::with_completion` mantiene los registros staged hasta terminar
explícitamente el frame Closed y su flush local. Esto no es un ACK de terminal,
commit distribuido ni promesa de deshacer efectos SQL previos. CF copia datos
validados; CA, Cancel y EndOfInput conservan sus distinciones. EOF físico es
error, nunca EndOfInput sintético. No hay IO ni callbacks de cleanup en Drop.

La TUI conecta CommandLine → llamada diferida de App → RuntimeSession existente
→ renderer/key callback. Sólo DSPMODE(*CHANNEL) toma este recorrido; el CALL
legacy sin esa opción conserva su comportamiento. Los frames 24x80/27x132
requieren espacio visible y ancho de celdas coherente. F13–F24 usan la traducción
común Shift+F1–F12; Esc/Ctrl+C cancelan, Ctrl+D expresa fin de entrada. Ayuda y
validación se muestran en overlay: la siguiente tecla vuelve localmente a la
pantalla sin enviar un evento inadvertido, Esc siempre cancela.

## SQL: un único ámbito caller/callee

La ruta RUNSQL BIND y STRCMTCTL/COMMIT/ROLLBACK explícitos usan la misma facade
Session que los servicios. Si caller inició primero SQL, el host transfiere esa
facade mediante park/attach conservando scope, salud, cursores y generación;
no construye otro STATUS, conexión o driver físico por entrada nativa.
Cambio de job, biblioteca, dialecto, proveedor o salud se rechaza sin adopción.
El contrato actual soporta el puerto PostgreSQL/job ya existente; no sustituye
el objetivo Db2 ni acredita un motor real.

El caller externo usa aliases validados de cursor que sólo resuelven sus handles
opacos. Los cursores tipados nativos y los renderizados externos comparten el
contador y el límite de64, pero no se pueden adoptar mutuamente. OPEN vincula
parámetros/NULL una vez; FETCH exige forma y límites fijados; transacción acabada
invalida ambos tipos WITHOUT HOLD. Tanto caller como callee pueden controlar
explícitamente la transacción compartida. No hay COMMIT/ROLLBACK/CLOSE automático
al retornar, recreación tras incertidumbre, compensación ni replay. SQLSTATE,
origen y efecto se conservan; los intentos posteriores a incertidumbre son
NotSent y no consultan de nuevo el backend.

SQL textual de control transaccional se reconoce explícitamente. Una consulta
textual de resultado no tipado después de ligar la facade se rechaza: debe usar
BIND con esquema/límites. STRSQL y operaciones PF/LF/contexto todavía no tienen
adapter compartido y permanecen rechazados durante ese ámbito; no deben usar
un segundo camino al motor. No se infiere dinámicamente una forma de filas que
el contrato no proporciona.

## Referencia y decisiones locales mínimas

Se conserva la semántica IBM ya verificada en
[D07ED](D07ED-borrowed-caller-resources.md): ACTGRP(*CALLER) presta recursos del
ámbito existente; compartir grupo no crea por sí mismo ODP compartido; dentro
de una misma definición de compromiso el COMMIT del callee puede confirmar
trabajo del caller. RETURN no termina ese ámbito. Fuentes primarias conservadas:
[SG24-5402-01, cap4](https://www.redbooks.ibm.com/redbooks/pdfs/sg245402.pdf) y
[SG24-6503-03, §6.7.1](https://www.redbooks.ibm.com/redbooks/pdfs/sg246503.pdf).
No se reintentaron fuentes denegadas ni se atribuye contenido nuevo a ellas.

El layout version1 (tamaño, formato, subfile opcional, máximo de eventos), el
handoff sobre protocolo1, el overlay de ayuda y el rechazo de SQL sin esquema
son decisiones locales conservadoras de este contrato. No implementan DDS
condicionado/SFLCTL general, TN5250, activation groups/ODP/ILE ni ABI IBM general.
ABI2 y A3/E2 permanecen separados: estado por job/versión, revalidación a la
entrada y antes de copy-out, sin revocación retroactiva de efectos.

## Implementación, evidencia y límites

Las conexiones reales de entrada/catálogo/cliente/TUI están escritas y compiladas;
la ejecución de este bloque se limita a eventos finitos en canales de bytes en
memoria, modelos canónicos construidos en proceso, procedimientos Rust propios,
Session/Exchange reales y un driver/puerto SQL explícitamente sintético. El flujo
combinado realiza consulta → pantalla → edición → CF/CA/Cancel/EndOfInput;
revocación tardía retiene copy-out sin repetir SQL. El fallo del flush final
retiene registros y bloquea reanudación del canal. TestBackend califica el
renderer y teclas; no se ejecuta la espera humana de App.

No se ejecutan serve_connection, wrapper de solicitudes/historia, publicación
journaled, Worker/CALL instalados, JobSession/motor real, espera humana, señales,
caídas, recuperación, replay o F09/equivalentes. No cambios de host, permisos,
credenciales, autenticación, software o infraestructura. El conjunto revisado
específico del embedding y la provisión residente RPG/COBOL siguen código/insumos
pendientes separados de sus loaders aislados. Db2 requiere SDK/hash/términos y
compatibilidad por verificar; no se descargó ni se aceptaron términos.
ISO/full/ARM64/musl/XML y aceptación instalada siguen NOT_RUN. AUTL/registro17
intactos; SLS/TIMI excluidos; Code for IBM i y TN5250 diferidos a futuro.

PASS:122 casos distintos/17 nuevos:21 de transporte,5 del recorrido compartido,
60 de Session SQL,3 de TUI,14 de admisión,9 de lifecycle y10 de ABI2.
El caso lifecycle con creación CRTDSPF journaled se excluyó expresamente.
Los errores iniciales de visibilidad/fixtures, el alias de tipo de completion
y una expectativa previa de la puerta SQL se corrigieron. Un lint mecánico
preexistente de String en un test TUI modificado también quedó corregido.

La calificación final y recuperación incremental se registran en el checkpoint
D07ER y sus recibos. Formato focalizado; sin calificar ni reformatear el árbol
global. Conservación de la reserva256MiB del workspace,512MiB de /tmp y cadena
exacta previa; sólo se retiran artefactos regenerables propios al cerrar.
