# Cierre de órdenes: aplicación de referencia parcial

Este kit de desarrollo conecta fuentes catalogadas, C, COBOL, CL, batch y spool
autenticado. Procesa tres órdenes sintéticas del copybook `orders.cpy`: WIDGET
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
de OK/WAIT/BAD fallan con CPF0006. Un llamador CL puede manejar ese CPF con MONMSG.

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

El conjunto fijo del copybook no es una base de negocio PF/SQL ni actualiza stock.
Tampoco implementa RPG, DSPF/PRTF o ILE general. El resultado local no certifica
PostgreSQL actual, multiusuario real, impresión externa, ARM64 protegido o ISO
instalada con persistencia/IPL. Véanse [D11A](../../docs/architecture/D11A-order-close-application.md)
y el [mapa de hitos](../../docs/plan/f05-f13-milestone-map-20261021.md).
