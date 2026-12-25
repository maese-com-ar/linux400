# D11B — Stock y recuperación explícita del cierre de órdenes

Nota de continuación: [D11C](D11C-order-close-pf-input.md) reemplaza las entradas
fijas del modo DB por ORDERS y abre la unidad antes del cálculo. Este documento
conserva el contrato y la evidencia histórica del primer bloque D11B.

Continuación en desarrollo de [D11A](D11A-order-close-application.md), sobre
`6fb11a9fae1abcc7cd9301b6fa3fd02fc1c2c11f`. No es un cierre de F11/F06/F09.
El dataset de tres órdenes sigue en el copybook; este bloque integra stock
persistente y un registro de informes pendientes, sin cambiar el protocolo,
CMD87, C ABI, dependencias, workflows o servicios del host.

## Instalación y transacciones

El importador acepta `--install --database`. Antes de crear ORDDEMO consulta
`SELECT 1` mediante la sesión autenticada. Sin el PostgreSQL configurado falla;
no configura ni arranca una base alternativa. Crea los PF únicos ORDSTOCK
(SKU/QUANTITY, cien unidades sintéticas por artículo) y ORDCLOSE
(BATCH/PAYLOAD/RECEIPT/QUEUEID) antes de compilar y activar ORDRUN. Una instalación
parcial queda para inspección, sin adopción, reemplazo, rollback o retry automático.
El modo predeterminado y los modos OK/WAIT/BAD conservan el recorrido D11A.

`CALL PGM(ORDDEMO/ORDRUN) PARM(B01 DB)` calcula primero el informe decimal en
COBOL. El módulo C conserva las tres líneas validadas, consulta la identidad de
ORDOUT e inicia su propia unidad de compromiso. Una transacción ya activa del
llamador se rechaza sin terminarla. Para un batch nuevo inserta el informe y la
identidad de cola y descuenta cada SKU con actualización condicionada por stock
suficiente, en orden de SKU. Error o fila ausente revierte toda esa unidad y
conserva el CPF original, incluso si el rollback no se confirma.

La clave única BATCH impide confirmar dos unidades para el mismo cierre. Un
competidor puede fallar por conflicto/timeout; no se reintenta automáticamente.
Un batch existente requiere informe exacto e identidad de cola coincidentes y
omite las actualizaciones de stock. No se acepta cambiar entradas bajo un batch
ya confirmado. Los SKU repetidos se descuentan secuencialmente dentro de la misma
transacción; el conjunto continúa acotado a tres líneas.

## Fronteras de recuperación

COMMIT debe responder con éxito antes de pedir spool. Un resultado incierto se
propaga sin rollback, reconexión, retry ni publicación. El operador debe consultar
ORDCLOSE y stock antes de decidir un reintento explícito con los mismos datos.

Tras COMMIT, el marcador `ORDER_DB_COMMITTED` deja visible que el negocio ya
puede estar confirmado aunque falle la salida. Si RECEIPT está vacío se admite
spool con clave `order-close-db-<batch>`; la clave queda separada de D11A. La
respuesta debe pertenecer a la cola seleccionada y tener estado Ready/Held/Delivered.
Después se registra el número de spool mediante una actualización condicionada
por batch, contenido, identidad de cola y recibo vacío/idéntico. Finalmente se
actualiza LASTRUN, que es un puntero orientativo, no la fuente de verdad de stock.

Si RECEIPT ya existe, se consulta ese número y se comprueban contenido y estado;
no se admite un informe sustituto. Un recibo ausente, cancelado, inválido o con
contenido cambiado falla. Un fallo al guardar el recibo o LASTRUN conserva los
efectos parciales para reparación y reintento explícitos, sin nuevo descuento.

Cambiar la identidad de ORDOUT entre ejecuciones se rechaza antes de publicar.
Una sustitución concurrente entre la consulta y la admisión puede producir un
spool parcial: se detecta por el QUEUE_ID devuelto y no se registra como cierre
correcto. El módulo no mantiene un bloqueo global entre PostgreSQL y spool. No
hay transacción distribuida, entrega exactamente una vez, backup coordinado,
replay de journal ni garantía frente a administración concurrente del namespace.
Eliminar/recrear los PF de negocio pierde su historial: no es una reparación.

## Validación y batería posterior

Chequeo ligero: `python3 scripts/test/test_order_close_persistence_contract.py -v`.
Compila únicamente service.c más un doble del transporte ABI, con C17 y
`-Wall -Wextra -Werror`. Sus 22 casos comprueban secuencia y límites: transacción
del llamador, stock insuficiente, SQL/rollback fallido, COMMIT incierto, contenido
exacto/quoting, cola reemplazada, recibos pendientes/retenidos/cancelados y errores
parciales de spool/recibo/control. **No ejecuta PostgreSQL ni acredita su atomicidad.**

Queda preparado `scripts/test/test_order_close_database.py` para un runtime
dedicado ya configurado y una instalación DB nueva. No crea bases, contenedores,
cuentas ni inicia/detiene servicios. Rechaza antes de mutar si encuentra stock,
ledger, control o spool distintos de la semilla nueva. Prueba CALL nativo,
descuento/reintento, transacción exterior, shortage tras descontar otro SKU,
reparación, fallo de control y cancelación. Conserva parciales y evidencia; no
ofrece limpieza ni retry. `--verify-restart <evidencia PASS>` compara sólo lecturas
tras un reinicio gestionado externamente: stock/ledger/spool/control e identidades
de programas, PF y productores deben permanecer iguales, sin replay.

**Pendientes, no ejecutados en este tramo:** build Rust y compilación real
CL/C/COBOL, ambos recorridos D11A/D11B contra servicio autenticado, persistencia
PostgreSQL y reinicio, carreras de batch, cortes en las fronteras COMMIT/spool/
recibo, batería userspace con TUI/Clippy/RC. También siguen abiertos entradas de
órdenes PF/SQL, clientes/artículos/pedidos completos, backup/migración/replay
coordinados, multiUID, ARM64/full/BPF/ZFS/cgroups, ISO instalada/IPL/soak/powerloss.
