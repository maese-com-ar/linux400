# Pedidos: primer incremento de la aplicación original §8/A04

Código en desarrollo, todavía sin calificación Rust/CL/PostgreSQL. Usa el runtime
autenticado y sus PF/SQL; no crea un backend alternativo. ORDAPP inicia el modelo
de clientes/artículos/pedidos/stock/movimientos. ORDDEMO y el cierre D11F permanecen
como circuito calificado independiente; no se debe enviar este inventario al
cierre ORDDEMO ni descontarlo otra vez.

El instalador nuevo l400-order-entry-demo requiere --source-dir examples/order_entry.
Sin --install sólo lee/valida dos fuentes y sus hashes. --install exige PostgreSQL
configurado, preflight de unidad propia vacía y ORDAPP ausente. Crea maestros,
stock y tres PF de negocio vacíos, importa C/CL y activa ORDRUN al final. No adopta
bibliotecas, reemplaza objetos o reintenta instalaciones parciales. Un fallo
conserva los objetos parciales para inspección; no hay rollback global del instalador.

## Operación prevista, pendiente de ejecutar nativamente

```text
CALL PGM(ORDAPP/ORDRUN) PARM(O1 C1 0 'TAPE:7,NUT:2')
CALL PGM(ORDAPP/ORDRUN) PARM(O1 C2 1 'WIDGET:1,NUT:3')
RUNSQL SQL('SELECT * FROM ordapp.ordhdr')
RUNSQL SQL('SELECT * FROM ordapp.ordmove ORDER BY oid,rev,sku')
DSPPFM FILE(ORDAPP/STOCK)
```

Revisión0 solicita alta; revisión positiva exige una cabecera OPEN con esa revisión.
Cada edición confirmada incrementa REV. Un reintento con la revisión anterior falla
antes de reaplicar; no se declara éxito idempotente ni se reconecta/reintenta un
COMMIT incierto. OID/CID/SKU son tokens ASCII de1–10 caracteres A–Z/0–9/_. ITEMS
contiene1–8 SKU distintos, con cantidades enteras canónicas1–2147483647. Se admite
padding final de argumentos CHAR del driver CL, no espacios internos ni SQL libre.

El precio proviene de ARTICLES activo y el cliente debe estar activo. Cada edición
repricia explícitamente sus líneas con los precios actuales; se guardan snapshots
PRICE/AMOUNT y NET, sin float, impuestos, monedas o facturación. Precio DEC8:2;
importes/neto DEC18:2, overflow rechazado antes de escrituras. Las cantidades de
stock disponibles permanecen entre0 y2147483647. Ejemplo inicial: O1 NET3.20,
NUT98/TAPE93/WIDGET100; la edición mostrada produce NET23.74, NUT97/TAPE100/WIDGET99.

Cabecera/detalle, ajustes de stock y movimientos de cantidad no nulos se confirman
en una unidad propia. La unión de SKU viejos/nuevos se actualiza en orden ASCII
común: una línea retirada devuelve stock y una nueva consume; una cantidad sin
cambio no genera movimiento. El stock se modifica con predicados atómicos de
rango y se comprueba el detalle borrado/insertado. Sólo se usa ROLLBACK de la unidad
propia; se conserva CPF y el diagnóstico SQL anterior. Una unidad exterior se
rechaza sin terminarla. COMMIT no confirmado y caída de salida posterior exigen
consultar REV/detalle/stock/movimientos antes de decidir una reparación explícita.

CUSTOMER/ARTICLES/STOCK/ORDHDR/ORDLINE/ORDMOVE son PF tipados del mismo catálogo.
No se añaden FKs/triggers ni autoridad nueva: referencias/reglas de negocio las
valida este programa. Las modificaciones SQL/nativas autorizadas por fuera de la
operación pueden romperlas; el programa detecta estados actuales inconsistentes,
no ofrece auditoría criptográfica ni impide esas escrituras. Identificadores con
movimientos retenidos no se reutilizan aunque falte su cabecera. Falta gestión
completa de maestros/cancelación, concurrencia PG real del nuevo modelo, interfaz
RPG/DSPF/subfile, batch COBOL/PRTF y recovery coordinado; A04/F11 siguen abiertos.

## Chequeos

26 métodos C17 con RPC simulado ejecutan el programa real en DSO pequeño; no son
prueba de rollback/durabilidad PostgreSQL. El probe preparado
scripts/test/test_order_entry_database.py exige ORDAPP recién instalado en un
runtime PG dedicado y compara alta/edición/reprecio/stock/movimientos/rollback,
revisión repetida y unidad exterior. --verify-restart es sólo lectura y exige
peer nuevo. No inicia ni configura servicios; todavía NO EJECUTADO. Rust del
instalador sólo tiene formato/sintaxis, sin build/check ni invocación real del CL.
