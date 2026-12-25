# DTAQ: vista autenticada y efectos revisados

Metadata60: [D05AL](D05AL-fifo-binary-waits.md) adds cooperative binary FIFO
WAIT0..30 with per-attempt authority/identity checks and catalog release. The
reviewed OBJID UI path below remains WAIT0-only.

Bloque WIP F05. No completa colas operacionales, mensajería keyed, migración de
ACLs ni perfil full. La consola DSPDTAQ usa exclusivamente SessionContext y el
servicio autenticado; no abre sled del cliente ni vuelve a almacenamiento local
ante un error. Navegación conserva DTAQ/LIB de la invocación y F4 solicita sus
parámetros mediante el prompt existente.

DSPDTAQ estructurado devuelve metadata `DTAQ,ID,COUNT` y filas
`SEQUENCE,LENGTH,DATA_HEX`. Conserva bytes exactos y orden FIFO; el texto legacy
del resultado permanece disponible. La lectura no consume y rechaza completa
una vista superior a1024 entradas/128KiB de payload. El límite de frame del
transporte sigue vigente: una serialización demasiado grande falla, no se
trunca. El lector sled cuenta antes de copiar; BerkeleyDB opcional materializa
su lectura interna antes de aplicar estos límites. No se promete snapshot
transaccional de la cola frente a productores/consumidores concurrentes.

La consola valida tablas/columnas/conteo/orden/longitudes/hex e identidad estable.
Escapa controles para mostrarlos y conserva selección por secuencia. F5 vuelve
a validar con el mismo peer; F21 activa opcionalmente actualización cada5s y
espera mientras hay entrada o confirmación. Sin esa opción no hay RPC por frame.
Error, revocación, respuesta inválida o desconexión vacían mensajes, identidad y
entrada pendiente; no se intenta reconectar/repetir ni usar otro backend.

F6 permite texto UTF-8 imprimible hasta2048 bytes; Enter envía una vez. F7 exige
confirmación para consumir **la cabeza FIFO actual**, nunca la fila seleccionada.
F12 cancela sin efectos. Ambos envían `OBJID` de la vista revisada: el servicio
revalida autoridad vigente e ID antes del efecto. RCVDTAQ con OBJID sólo permite
WAIT(0). El receive histórico sin pin mantiene su contrato acotado previo.
Un ACK fallido vacía caché e indica efecto no confirmado; no presume rollback ni
repite automáticamente un efecto que pudo haber ocurrido. El mensaje recibido
legacy es texto UTF-8 con conversión lossy; sólo la vista DATA_HEX es binary-exact.

Metadata de comandos33 añade OBJID opcional en SNDDTAQ/RCVDTAQ y distingue
parámetros DSPDTAQ de los de envío. El protocolo general no cambia de versión.
Los objetos sin ID válido se rechazan; no se les inventa identidad ni se migra
el catálogo para satisfacer una vista. Autoridades agregadas existentes siguen
vigentes; no hay nuevas concesiones ni granularidad de recepción inventada.

Pruebas del bloque cubren límites/bytes/no consumo, autoridad sólo lectura y
revocación, identidad reemplazada y WAIT no admitido, decoder fail-closed,
cancelaciones sin RPC de efecto, envío citado/pin y consumo confirmado una vez,
selección por secuencia, purga de caché y ACK perdido sin replay. La sonda nativa
`test_authenticated_messages.py --data-queue-ui` usa peers reales en contenedor
sin red con objetos sintéticos; captura80×24/132×27 y prueba revocación/reemplazo
entre vista y Enter. Los resultados concretos se registran al cerrar el bloque
en resume.md; no se aceptan gates por la mera existencia de estas pruebas.
