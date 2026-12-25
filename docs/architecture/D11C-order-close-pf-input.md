# D11C — Órdenes PF antes del cálculo COBOL

Continuación de [D11B](D11B-order-close-persistence.md) y
[D11A](D11A-order-close-application.md). Implementación en desarrollo: no acredita
PostgreSQL, compilación COBOL/CL real ni el cierre F11/F06/F09.

## Entradas y contrato del programa

El importador DB crea ahora ORDERS con clave única BATCH/ORDID y campos SKU,
QUANTITY y PRICE decimal(8,2). La semilla explícita contiene sólo B01 con las tres
órdenes originales. ORDSTOCK conserva cien unidades iniciales por artículo. No
se adoptan instalaciones antiguas ni se migran sus PF automáticamente; el driver
continúa activándose al final de la instalación en un namespace nuevo.

En modo DB, COBOL llama a `order_load` antes de recorrer las órdenes o calcular
importes. El módulo C inicia su propia unidad de compromiso y lee exclusivamente
las filas del batch solicitado, ordenadas por ORDID, con LIMIT 4 FOR SHARE. Cero
filas o una cuarta fila fallan como unidad completa; nunca se usan los valores
del copybook como respaldo. Los modos OK/WAIT/BAD conservan el ejemplo fijo D11A.

El puente interno usa los 72 bytes DISPLAY del copybook: hasta tres filas de
24 bytes, cada una ID(4), SKU(8), cantidad(4) y precio(8, dos decimales implícitos).
Sólo publica el buffer y el contador después de validar todas las filas. El
contador permite procesar una, dos o tres órdenes; los registros sobrantes se
limpian con espacios y no se recorren. Una falla conserva ambos buffers de salida.
No cambia el C ABI del runtime ni agrega comandos o sintaxis al servicio.

Identificadores y SKU son tokens ASCII canónicos en mayúsculas, de hasta cuatro
y ocho posiciones. No se admiten duplicados de ORDID, padding ambiguo, valores
NULL/ausentes, campos sobredimensionados ni truncamiento. Cantidad: entero
positivo de 1 a 9999. Precio: de 0,00 a 999999,99 con exactamente dos decimales.
La conversión SQL texto -> DISPLAY no usa float, locale ni redondeo binario.
COBOL continúa haciendo la aritmética decimal y el impuesto del 10 %.

## Una unidad propia hasta la decisión de negocio

STRCMTCTL sigue rechazando una unidad del llamador ya activa, sin terminarla.
Las filas leídas permanecen bloqueadas FOR SHARE durante la validación y el
cálculo. `order_validate_line` comprueba cantidad/SKU contra lo cargado, y la
publicación exige el mismo batch y todas las filas validadas. Un error antes de
COMMIT, incluso al calcular o consultar ORDOUT, revierte únicamente la unidad
propia mediante `order_finish`; el CPF numérico original se conserva. Una salida
prematura sin publicar tampoco se convierte silenciosamente en un cierre exitoso.

La reserva de stock y la inserción de informe/cola de D11B usan esa misma unidad.
Un batch nuevo no puede confirmar dos descuentos gracias a su clave única;
shortage, conflicto y error revierten la unidad completa. SKU repetidos son
admitidos como líneas distintas y cada descuento sigue condicionado por stock
suficiente. El informe existente debe coincidir exactamente con los datos PF
leídos; después se confirma una unidad sin volver a descontar stock.

Antes de enviar COMMIT se abandona la propiedad local del rollback: una respuesta
incierta no provoca rollback, reconexión, retry ni spool automáticos. Después de
COMMIT se conservan las fronteras de D11B entre spool, registro de recibo y LASTRUN.
Para reparar/reintentar se requieren los inputs originales y la identidad de
cola conservados; eliminar/recrear órdenes o historial no es una reparación.

FOR SHARE protege las filas seleccionadas, no sella globalmente un batch frente
a inserciones nuevas ni coordina administradores/DDL, PostgreSQL y spool. Se usa
el aislamiento existente READ COMMITTED. El informe conserva el snapshot leído;
un cambio posterior se detecta por conflicto al reintentar. No se afirma una
transacción distribuida, entrega exactamente una vez o backup/journal/migración
coordinados. La sustitución concurrente de cola mantiene el límite D11B documentado.

## Uso y calificación pendiente

En una instalación DB nueva, B01 ya tiene datos. Para otro cierre hay que cargar
sus entradas explícitamente antes de CALL/SBMJOB; no existe una plantilla implícita:

```text
RUNSQL SQL('INSERT INTO orddemo.orders(batch,ordid,sku,quantity,price) VALUES(''B04'',''2001'',''NUT'',1,0.01)')
CALL PGM(ORDDEMO/ORDRUN) PARM(B04 DB)
```

Ese caso debe consumir una unidad de NUT e informar neto 0,01, impuesto 0,00,
total 0,01. Son resultados esperados de la batería posterior, no observaciones
PostgreSQL obtenidas en este tramo.

Chequeos ligeros ejecutados: 44 métodos del puente C con transporte simulado
PASS (incluyen y actualizan los 22 de D11B, no sumarlos como 66); C17 con
Wall/Wextra/Werror, formato del Rust editado y análisis AST de los dos scripts.
Casos: bytes DISPLAY exactos, precios cero/máximos, una/dos/tres/cuatro filas,
SKU repetido, errores de carga/cálculo/cola, buffers intactos, transacción exterior,
COMMIT incierto y recibos/rollback/reintento heredados. No son una base simulada
que acredite PostgreSQL; verifican la secuencia y los límites del puente.

La prueba nativa preparada `test_order_close_database.py` incorpora ORDERS e
identidades en su snapshot, carga explícita de B02/B03, entradas ausentes,
conflicto/reparación de precio, una orden B04 y rechazo de cuatro filas B05.
La comparación después de un reinicio externo sigue siendo sólo lectura y
requiere evidencia del mismo contrato de inputs. Esta prueba NO fue ejecutada.

Pendientes: build Rust fijado, compilación real C/CL/COBOL, servicio PostgreSQL
configurado/reinicio, carreras y cortes reales, suite userspace/TUI/Clippy/RC.
No hay cobc instalado en esta ejecución; no se descargaron toolchains. El fallo
DNS anterior del auditor oficial no se reintentó ni se cambiaron dependencias/red.
Clientes, catálogo de artículos, carga de pedidos general, pantallas/reportes e
historia/backup/migración coordinados mantienen F11 y los demás hitos parciales.
ISO instalada, ARM64/full/BPF/ZFS/cgroups/multiUID/Oracle no se presentan probados.
