# D05AA — Vista dedicada de DTAQ keyed con selección EQ

Continuación: [D05AB](D05AB-keyed-data-queue-orders.md) implementa las comparaciones tras recibir evidencia primaria de selección ascendente. El bloqueo de orden documentado aquí es histórico; la vista permanece EQ.

Continuación R06/F05 de D05Z, WIP. No habilita nuevas comparaciones ni acredita
G05, perfil full, retención o operación general de colas.

## Verificación primaria y límite concreto

[IBM JTOpen-test DQKeyedReadTestcase](https://github.com/IBM/JTOpen-test/blob/90966901d5e4d6097ae6b3fb4ecd29fd8187fa34/src/test/DQ/DQKeyedReadTestcase.java)
y [DQKeyedPeekTestcase](https://github.com/IBM/JTOpen-test/blob/90966901d5e4d6097ae6b3fb4ecd29fd8187fa34/src/test/DQ/DQKeyedPeekTestcase.java),
consultados2026-10-11, son fuentes primarias accesibles. Read Var016–030
verifican candidatos mayor/menor/igual para NE/LT/LE/GT/GE y consumo;
Peek contrasta las mismas comparaciones sin retirar la entrada. Se inspeccionó
la suite completa: ningún Var incluye más de un dq.write. Por tanto, no
establecen selección cuando satisfacen varias claves distintas, ni orden entre
esperadores. Sólo se leyó el código; no se ejecutó esa suite contra IBM real.
URLs pinned/SHA256 y alcance en official-source.json.

Una búsqueda corta QRCVDTAQ identificó la referencia canónica
[API7.5](https://www.ibm.com/docs/en/i/7.5?topic=ssw_ibm_i_75%2Fapis%2Fqrcvdtaq.html)
y [RECEIVE_DATA_QUEUE7.4](https://www.ibm.com/docs/en/i/7.4.0?topic=services-receive-data-queue-table-function).
Ambas lecturas devolvieron403; se detuvo, sin credenciales, proxies o endpoint
alternativo. El extracto indexado no resuelve el orden. No se infiere menor,
mayor, más próxima ni primera admitida entre claves; faltan criterio de
selección multi-key y collation de bytes/arbitraje que correspondan al contrato.
NE/LT/LE/GT/GE continúan rechazadas antes de efecto; el objetivo completo sigue
vigente. UI usa igualdad binaria sustentada por D05Z, UTF-8 para texto y ninguna
exigencia de interoperabilidad/EBCDIC.

## Vista y selección

DSPDTAQ estructurado para keyed sin KEYHEX devuelve sólo atributos y cero
entradas leídas. No significa cola vacía. Metadata propia:
DTAQ,ID,COUNT,KEYLEN,KEYHEX,KEYORDER. COUNT cuenta filas de la vista; KEYHEX vacío
indica filtro no elegido, KEYORDER siempreEQ. Con KEYHEX vuelve a seleccionar
sólo esa clave y confirma su hex canónico y longitud. Metadata/filas FIFO
anteriores permanecen iguales. Salida textual legacy sin clave sigue rechazando
lectura keyed; la capacidad de atributos corresponde al formato estructurado.
Metadata de comandos47 identifica esta evolución del contrato.

La consola admite entrada directa con KEYHEX o apertura sin filtro. F8 inicia
selección de clave, valida hex y longitud exacta antes del RPC de consulta.
Caracteres inválidos/overflow marcan error y no se aceptan como un prefijo
válido; Backspace corrige o F12 descarta. Cambio de filtro descarta selección,
buffer de envío y confirmación pendientes, y vuelve a consultar con peer actual.
F12 durante edición conserva la vista anterior sin enviar/recibir.

F4 conserva el filtro en prompting; F5 y refresco opcional lo conservan. F6
requiere una clave revisada para enviar texto UTF-8 una vez; F7 confirma consumo
de la entrada más antigua de esa clave, no de la fila seleccionada. Ambos
llevan LIB/DTAQ, OBJID y KEYHEX capturados por vista validada; nunca fallback
al FIFO global. Sin clave aún elegida no hay acciones de efecto habilitadas.
Enter/5 sólo muestra la fila. F1 describe contexto/modal. Ayuda F8/F12/F21
visible en80×24 y132×27; claves largas tienen resumen explícito y campo con
conteo de dígitos/cola visible, sin truncar los bytes usados en el RPC.

Decoder acepta sólo schemas conocidos, keylen1–256, EQ, hex exacto/canónico,
conteos, orden de secuencias y límites de bytes previos. Cruza echo del filtro
con la invocación; filtro distinto/omitido, datos con filtro no elegido,
respuesta corrupta, denegación o ACK incierto vacían contenido, selección y
borradores. No reintenta envío/consumo ni reconecta para repetir un efecto.

## Evidencia

Pruebas de atributos no consumidores y filtro sin exposición de otras claves;
selección/refresh/prompting/efectos conservando KEYHEX y OBJID; entrada inválida,
cancelación, echo/schema corruptos, ACK fallido, purga y ayuda en ambos tamaños.
Sonda offline con UIDs reales1001/65534 y datos sintéticos: selección, vista,
envío citado UTF-8, cancelación, consume de cabeza aun seleccionando otra fila,
clave ajena intacta y revocación durante confirmación. Capturas80×24/132×27.
Resultados exactos en resume.md y output/validation/cloud-f05-keyed-ui-20261011.
Comparaciones/semántica restantes, data areas/ABI generales, waits operacionales,
recuperación instalada/power-loss y gates siguen pendientes; no nuevo destino.
