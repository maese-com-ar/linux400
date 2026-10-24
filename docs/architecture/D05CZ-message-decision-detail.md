# D05CZ — origen y decisiones capturados de un mensaje vigente

24/10/2026, R06/F05 y consola R01/F08. Incremento de consulta de mensajes, no
cierre del log operacional integral ni del historial/recovery F09.

## Delimitación verificada antes de editar

D05BC/D05BD ya implementaban severidad0..99, selección por tipo/atención/umbral,
DSPMSG/RCVMSG y criterios de la consola. Rehacer eso no aportaba una capacidad.
El modelo messaging::Inquiry también guardaba Source, Reply.actor y
Acknowledgement.actor; la consulta DSPMSG de9 columnas no los exponía. El operador
podía ver texto/respuesta y estado, pero no distinguir quién respondió/confirmó
ni identificar la definición que originó el mensaje. Ése es el hueco cerrado.

Crear un journal paralelo o extender/reconstruir el historial operacional cruzaría
la frontera excluida; no se hace por otro nombre. Este bloque sólo proyecta datos
**ya capturados en un mensaje vivo de la cola**. No escribe, cambia formatos,
consulta recibos retirados, reejecuta, recupera ni introduce un append de eventos.
Los cinco archivos F09 permanecen intactos y sus ensayos no se ejecutan.

## Contrato funcional

`L400DSPMDE MSGQ(library/queue) MSGKEY(n)` requiere número positivo canónico;
parámetros extra se rechazan. Metadata CMD93 y F4 describen el mismo contrato.
El endpoint revalida *USE del CMD, identidad NSS, biblioteca/cola, identidad de
cola y la operación Read existente bajo lock de catálogo. No concede un rol,
credencial o permiso. El guard existente se consulta cuando está presente.

Bajo un único lock del store obtiene exclusivamente get(n), comprueba su queue_id
y devuelve dos tablas del mismo snapshot:

1. La fila vigente con las9 columnas de DSPMSG, sin cambiar ese comando previo.
2. Decisiones SEND, REPLY si existe y ACK si existe; número, tipo del mensaje,
   MESSAGE_SEV, UID/perfil/job del actor capturado, fuente INLINE/MSGF/
   MSGF_ARGUMENTS e IDs MSGF/mensaje capturados. No incluye keys de idempotencia,
   argumentos separados ni lee la definición actual como sustituta de la original.

MESSAGE_SEV pertenece al mensaje original, **no** asigna severidad a la respuesta
ni a la confirmación. Sólo ACK puede tener KNOWN_ACK_MS, en epoch milliseconds,
si ya estaba registrado. SEND/REPLY no tienen tiempo capturado; NULL significa
sin dato. Un ACK legacy sin fecha conserva NULL. Orden SEND/REPLY/ACK refleja
las decisiones presentes del modelo, no una cronología reconstruida completa.

Un número ausente, retirado o de otra encarnación de cola se rechaza; no se busca
en retired ni en logs para completar el resultado. El error no incorpora contenido
privado. La consulta tampoco inicia esperas, workers, programas o servicios.

## Operador

En DSPMSG, opción5 abre el detalle normal; **F8=Decisions** consulta una vez el
endpoint autenticado. Valida ambas tablas, número/origen, selección vigente,
severidad/tipo, actores, fuente, decisiones compatibles con el estado y ausencia
de tiempos inventados. Muestra fuente y actores en el detalle paginable.
F5 descarta esa proyección antes de mostrar el estado recargado; cada error purga
filas, modal, tanda y decisiones. No reintenta ni cae a un archivo local.

No se modifica la semántica de enviar, responder, confirmar o retirar mensajes.
La definición MSGF capturada puede diferir de la actual: se informa su ID original
sin afirmar disponibilidad, autoridad o contenido de la definición actual.

## Evidencia aislada y límites

La prueba del servicio usa roots/colas privados, NSS/autoridades reales y funciones
Manager sin execute_request global ni historiador interactivo. Resolución MSGF y
SNDPGMMSG usan la ruta existente sobre una definición sintética de formato3.
Ese fixture no califica CRTMSGF: su intento inicial falló por infraestructura de
catálogo no inicializada y se preservó el fallo; no se invocó filesystem::recover
ni se agregó infraestructura de recuperación para acomodarlo.

Pruebas de UI usan protocolo Unix privado y TestBackend/en proceso, sin runtime
instalado, red TCP, host o procesos de producto. Datos de actores adicionales son
sintéticos en esos fixtures de presentación. No se valida multiUID real por ello.

PASS43 Rust distintos/8 nuevos:5 servicio,35 UI y3 metadata. Clippy estricto
core/TUI,rustfmt y check de TUI/binario PASS; sólo calificación aislada.

Retención, backup/journal, schema9 de mensajes, ABI, pools y D1/Db2 quedan sin
cambios. Pools no se reabren, Db2 sigue pendiente de insumos, F09 permanece
excluido. No se ejecuta aceptación instalada/ISO/ARM64/full/reinicio ni se crean
backups en Space. SLS/TIMI fuera; Code for IBM i100% y TN5250 futuros diferidos.

El log operacional integral sigue parcial, y no queda habilitado por esta consulta.
Siguiente trabajo sustantivo requiere contrastar otra vez contrato/dependencias:
no repetir severidad/filtros ya terminados ni extender esta vista para simular un
historiador. Se conserva el [corte original de desarrollo](D05CY-pool-console-reconciliation.md#corte-de-desarrollo-original-después-de-este-bloque).
