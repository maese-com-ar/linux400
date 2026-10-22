# Cierre de órdenes: aplicación de referencia parcial

Este kit de desarrollo conecta fuentes catalogadas, C, COBOL, CL, batch y spool
autenticado. En los modos fijos procesa tres órdenes sintéticas del copybook `orders.cpy`: WIDGET
3 × 19,99; TAPE 7 × 0,10; NUT 2 × 1,25. El resultado independiente esperado es
neto **63,17**, impuesto positivo del 10 % redondeado **6,32**, total **69,49**.
COBOL usa aritmética decimal y el módulo C valida y publica el informe.

Se necesita un runtime de desarrollo configurado y autenticado, con sus
compiladores C/CL/GnuCOBOL y biblioteca nativa disponibles. `BIN` representa
el directorio de binarios de ese SDK. Desde la raíz del repositorio:

```sh
BIN/l400-order-close-demo --source-dir examples/order_close
BIN/l400-order-close-demo --source-dir examples/order_close --install
```

El primer comando valida las cuatro fuentes sin conectarse ni crear objetos.
El segundo usa exclusivamente el servicio configurado: crea `ORDDEMO`, importa
los miembros ORDSVC/ORDERS/CLOSE/RUN en ORDSRC mediante revisiones, crea ORDOUT,
LASTRUN y GO, compila el módulo C y el programa COBOL con el copybook explícito,
y activa el driver CL ORDRUN al final. No adopta una biblioteca existente ni
sobrescribe objetos. Un error muestra comando y CPF; si ya hubo cambios, hay que
inspeccionar los objetos parciales antes de decidir una reparación. No hay
rollback automático, reintento del instalador ni instalación en rootfs/ISO.

En la sesión autenticada, el recorrido básico es:

```text
SBMJOB CMD(CALL PGM(ORDDEMO/ORDRUN) PARM(B01 OK)) JOB(ORDCLOSE)
WRKACTJOB
DSPJOBLOG JOB(<número del job>)
WRKSPLF OUTQ(ORDDEMO/ORDOUT)
DSPSPLF SPLF(<número del informe>)
RTVDTAARA DTAARA(ORDDEMO/LASTRUN)
```

LASTRUN es un CHAR de 64 posiciones que contiene `B01:<número del informe>`, con
espacios finales. Para observar un job pendiente se puede mantener QBATCH con
HLDJOBQ, someter el programa con `PARM(B01 WAIT)`, liberar la cola con RLSJOBQ y
enviar `SNDDTAQ DTAQ(ORDDEMO/GO) MSG('GO')` durante la espera acotada de diez
segundos. El ensayo automatizado conserva ese job tras reiniciar su daemon privado.
`PARM(B01 BAD)` introduce una cantidad inválida antes de publicar; modos distintos
de OK/WAIT/BAD/DB fallan con CPF0006. Un llamador CL puede manejar ese CPF con MONMSG.

El informe se publica por L400SPOOL, con clave `order-close-B01`; los mensajes de
stdout son trazas, no el informe. Repetir explícitamente el mismo batch con los
mismos datos y el mismo espacio de objetos reutiliza el recibo existente y
conserva el job productor original. Un contenido distinto para esa clave, un
informe cancelado o un estado incierto se rechazan. No se debe reutilizar la clave
para un cierre nuevo ni borrar/recrear la biblioteca para obtener otra identidad.

La publicación del informe precede a la actualización de LASTRUN. Si esa segunda
operación falla, el job queda Failed y su log conserva un recibo de efecto parcial.
Tras reparar explícitamente el objeto de control, se puede someter de nuevo el
mismo batch: se reutiliza el informe y después se actualiza LASTRUN. Esto no ofrece
una transacción global ni entrega exactamente una vez. El fixture prueba también
entrega sintética explícita, reintento después de entregar y ausencia de replay
al reiniciar. El instalador nunca habilita el marcador de writer sintético ni
configura destinos externos.

Prueba nativa en una raíz privada con fixtures sintéticos:

```sh
python3 scripts/test/test_order_close_application.py \
  --bin-dir /ruta/al/sdk \
  --cobol-toolchain-root /ruta/al/sysroot \
  --source-dir examples/order_close \
  --evidence /ruta/a/evidencia.json
```

El recorrido predeterminado con copybook no actualiza stock. El modo DB siguiente
agrega órdenes, stock y registro pendiente PF/SQL; el copybook aporta su layout.
Tampoco implementa RPG, DSPF/PRTF o ILE general. El resultado local no certifica
PostgreSQL actual, multiusuario real, impresión externa, ARM64 protegido o ISO
instalada con persistencia/IPL. Véanse [D11A](../../docs/architecture/D11A-order-close-application.md)
y el [mapa de hitos](../../docs/plan/f05-f13-milestone-map-20261021.md).

## Modo DB en desarrollo: órdenes, stock e informes pendientes

Requiere el PostgreSQL ya configurado del runtime y un namespace ORDDEMO nuevo:

```sh
BIN/l400-order-close-demo --source-dir examples/order_close --install --database
```

El importador comprueba acceso SQL antes de crear objetos, crea los PF ORDERS,
ORDSTOCK y ORDCLOSE, siembra las tres órdenes B01 y cien unidades sintéticas de
cada artículo. No adopta la
instalación D11A existente ni configura una base alternativa. En esa instalación:

```text
SBMJOB CMD(CALL PGM(ORDDEMO/ORDRUN) PARM(B01 DB)) JOB(ORDCLOSE)
RUNSQL SQL('SELECT sku,quantity FROM orddemo.ordstock ORDER BY sku')
RUNSQL SQL('SELECT batch,receipt,queueid FROM orddemo.ordclose ORDER BY batch')
```

El primer cierre debe dejar WIDGET=97, TAPE=93, NUT=98. Antes del cálculo COBOL
se leen entre una y tres filas del batch en ORDERS, sin fallback al copybook.
La cuarta fila o un batch vacío fallan como conjunto completo. Cantidades y precios
se convierten a DISPLAY exacto; el cálculo decimal permanece en COBOL. La lectura,
el informe pendiente y los descuentos pertenecen a una misma transacción.
La salida se publica después
de COMMIT, se registra el recibo y luego LASTRUN. Repetir B01 con los mismos datos
debe completar salida/control sin descontar otra vez. Un informe distinto bajo
el mismo batch o una cola reemplazada falla. Si COMMIT o transporte quedan
inciertos, inspeccionar primero; no hay reconexión ni retry automáticos.

Para otro batch hay que cargar sus entradas explícitamente, por ejemplo:

```text
RUNSQL SQL('INSERT INTO orddemo.orders(batch,ordid,sku,quantity,price) VALUES(''B04'',''2001'',''NUT'',1,0.01)')
CALL PGM(ORDDEMO/ORDRUN) PARM(B04 DB)
```

No se deben eliminar o cambiar las entradas de un batch confirmado para reparar
su salida. El reintento exige el mismo contenido; un cambio se rechaza como conflicto.

La implementación tiene44 chequeos del puente con transporte simulado.
[D11E](../../docs/architecture/D11E-andrex-native-integration.md) ejecutó17 controles
secuenciales con C/CL/COBOL y PostgreSQL18.6, más tres reaperturas reales de snapshots
idénticos. Concurrencia y RC completo siguen sin aprobarse. Sólo un laboratorio
sintético explícito (incluido su contrato de spool), nunca datos operativos:

```sh
python3 scripts/test/test_order_close_database.py \
  --runtime-socket /ruta/al/runtime.sock --evidence /ruta/a/db.json
# Opcional en el ensayo inicial: añadir --concurrency con dos slots batch libres.
# Requiere observar ambos jobs nativos solapados; no modifica cuotas o timeouts.
# Después de un reinicio autorizado del runtime dedicado, comprobar sin mutar:
python3 scripts/test/test_order_close_database.py \
  --runtime-socket /ruta/al/runtime.sock --verify-restart /ruta/a/db.json \
  --evidence /ruta/a/restart.json
```

El test conserva objetos parciales y no inicia/detiene servicios. El ledger es
historia de negocio; borrarlo/recrearlo no es una reparación. No hay transacción
global DB/spool/control ni backup coordinado. Véase [D11B](../../docs/architecture/D11B-order-close-persistence.md)
para las fronteras de fallo. [D11C](../../docs/architecture/D11C-order-close-pf-input.md)
detalla inputs, bloqueos, límites y las pruebas preparadas aún pendientes.

La evidencia de reinicio exige ahora un peer SO_PEERCRED con PID distinto y el
mismo UID/GID, además del snapshot idéntico. Reconectar al mismo proceso falla;
esto no acredita reboot/IPL ni reinicio de PostgreSQL. `--concurrency` no se puede
combinar con `--verify-restart`: son fases distintas. La comparación secuencial ya se ejecutó en D11E; la concurrencia sigue sin
aprobarse. [D11D](../../docs/architecture/D11D-order-close-recovery-evidence.md)
detalla los criterios y el orden de calificación; sus 41 pruebas offline sólo
validan los observadores/oráculos, sin ejecutar runtime o base de datos.

El wrapper de laboratorio `test_runtime_database.py --cobol --call --order-close`
crea su propia raíz/contenedor PG aislados y compara reaperturas. No configura
un servicio operativo. `--order-close-concurrency` exige además el caso concurrente
pendiente, sin convertir su FAIL en PASS secuencial. Se conservan los intentos
fallidos; no ampliar timeouts ni reintentar un cierre incierto automáticamente.

[D11F](../../docs/architecture/D11F-concurrency-batch-rc.md) califica también la
carrera DB en laboratorio: ambos workers anuncian backends distintos y el
observador demuestra su bloqueo PostgreSQL en el lock propio antes de liberarlo.
Exige efecto único, productor retenido y reapertura de ambos jobs. Se conservan
los límites existentes y la evidencia de fallos anteriores. El puente C conserva
el diagnóstico SQLSTATE antes del rollback; no modifica CPF ni añade retry.
El test inicial de concurrencia necesita sus objetos privados adicionales
RACESRC/RACECALL/RACERDY/RACEGO en un namespace nuevo, nunca operativo.

```sh
python3 scripts/test/test_runtime_database.py --bin-dir "$BIN" \
  --cobol --call --order-close --order-close-concurrency \
  --evidence "$NEW_EVIDENCE"
```

Los reportes de reinicio concurrente nuevos exigen proof native-gate-pg-lock-v1;
no adoptan pruebas antiguas basadas sólo en etiquetas Running. RC y el caso batch1s
pasaron en D11F; ISO instalada y recuperación global siguen fuera de ese resultado.
