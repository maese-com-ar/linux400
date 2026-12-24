# Clientes, artículos y pedidos

## Uso desde la terminal instalada

1. Ingresá en la consola como `QSECOFR`. Elegí **User tasks → Work with orders**
   o escribí `GO ORDAPP`. La opción **9** explica qué se creará. F12 cancela
   y F10 instala las fuentes, los programas y los datos de ejemplo. Si ya
   existe `ORDAPP`, la instalación se detiene. Revisá cualquier instalación
   parcial antes de intervenir.
2. Concedé al perfil del operador `*USE` sobre la biblioteca `QSYS/ORDAPP`,
   el archivo `ORDAPP/ORDDSP` y los programas `ORDAMT`, `ORDRUN`, `ORDPUT`.
   En esta aplicación de prueba, `CUSTOMER`, `ARTICLES`, `ORDHDR`, `ORDLINE`,
   `ORDMOVE` y `STOCK` requieren `*CHANGE` por las escrituras y los bloqueos
   de filas. El permiso también permite SQL directo. Usá perfiles de prueba.
   El instalador no concede permisos a terceros.
3. En la sesión del operador, elegí **1**. Escribí `RCP01`, Tab, `C1`, Tab.
   Bajá una fila hasta `TAPE` e ingresá `7`. Enter presenta el precio unitario
   de 0,10 y el total de 0,70 calculado por RPG. F1 muestra ayuda. F3 y F12
   abandonan el pedido en cualquiera de las dos pantallas.
4. Revisá el detalle y confirmá con `Y` y Enter. El programa CL llama a C para
   volver a comprobar precio y stock bajo bloqueo y confirmar una sola vez.
   Un cambio de precio exige volver a revisar el pedido. Ante una desconexión
   comprobá la cabecera, las líneas, los movimientos y el stock antes de repetir.

Las pantallas admiten 80×24 y 132×27, hasta 128 artículos activos con stock
registrado, ocho líneas por pedido y dos decimales exactos. Usá las flechas
para recorrer artículos y PgUp/PgDn para cambiar de página. La edición de
pedidos existentes sigue disponible mediante la revisión de `ORDRUN`.

## Pedido y cierre batch con reporte

Para una biblioteca nueva con PostgreSQL y el SDK instalado, ejecutar con el
socket autenticado configurado en `L400_RUNTIME_SOCKET`

```sh
l400-order-entry-demo --source-dir /opt/l400/examples/order_entry --with-search --with-report --with-forms --with-daily --install
```

Un operador da de alta el pedido y el responsable del cierre envía el batch.

```text
CALL PGM(ORDAPP/ORDRUN) PARM(RCP01 C1 0 'TAPE:7')
HLDJOBQ JOBQ(QBATCH)
SBMJOB CMD(CALL PGM(ORDAPP/ENDRUN) PARM(REPORT RCP01 1)) JOB(ORDPRINT) JOBQ(QBATCH)
RLSJOBQ JOBQ(QBATCH)
WRKSPLF OUTQ(ORDAPP/ORDOUT)
```

El alta descuenta el stock una sola vez. El cierre confirma la revisión
original, sus líneas y el total exacto junto con la solicitud en
`ORDAPP/ORDPRINT`. Tras un COMMIT confirmado se admite la salida local
en `ORDAPP/ORDOUT`. La clave de admisión vincula pedido, revisión, actor
autenticado e identidad de cola. El número de spool queda en `receipt`.
La cola nace con público excluido y sin impresora configurada.

Si se interrumpe el job, revisar `WRKJOB`, `DSPJOBLOG`, `ORDEND` y
`ORDPRINT`. Una fila confirmada con recibo vacío permite reenviar la misma
solicitud con el mismo perfil y UID para recuperar la salida. Si ya hay
recibo, el programa coteja el archivo original. Si cambian la cola, la
identidad, el contenido o la revisión, o se canceló el archivo, detenerse
y revisar la discrepancia. Un resultado de COMMIT desconocido requiere
comprobar el estado desde un job nuevo antes de decidir el reintento.
Un cierre previo mediante `CLOSE` sin solicitud de reporte conserva su
contrato original.

## Resumen de pedidos cerrados

La instalación completa desde F10 o la opción `--with-daily` incorpora
el programa COBOL `DAYRUN`, el módulo C `DAYBRG`, el archivo de impresora
`DAYPRT` y la cola privada `DAYOUT`. El resumen toma todos los pedidos
cerrados visibles en una consulta, entre 1 y 128. Cada pedido ocupa una
página. El total de la última página debe coincidir con las sumas SQL y
COBOL. Si el detalle, el cierre o la revisión difieren, se rechaza el lote.

```text
SBMJOB CMD(CALL PGM(ORDAPP/DAYRUN) PARM(DAILY01)) JOB(DAYCLOSE) JOBQ(QBATCH)
WRKSPLF OUTQ(ORDAPP/DAYOUT)
DSPSPLF SPLF(1)
```

Reemplazá `1` por el número de archivo mostrado. Usá una clave de 1 a
10 letras mayúsculas, dígitos o guiones bajos para cada corte. Con la
misma clave e identidad, un reintento explícito coteja el archivo original
y conserva su número y trabajo. Si el contenido cambió, se movió el
archivo o ya salió de los estados Ready o Held, revisá el trabajo y la
cola antes de solicitar otro corte.

### Conservar o exportar

En `WRKSPLF`, usá 5 para ver el contenido, 6 para copiarlo, 7 para
moverlo a otra cola u 8 para consultar y extender el plazo de retención.
F10 aplica el cambio y F12 cancela. El mismo flujo admite comandos.
Creá el destino una sola vez y sustituí `1` por el número real.

```text
CRTPF FILE(ORDAPP/DAYCOPY) FIELDS(SPLF:CHAR:20,SHA256:CHAR:64,PAYLOAD:CHAR:65536) KEY(SPLF) UNIQUE(*YES)
CHGSPLFA SPLF(1) RTNDAYS(7)
DSPSPLF SPLF(1) DETAIL(*RETENTION)
CPYSPLF SPLF(1) TOFILE(ORDAPP/DAYCOPY)
```

El archivo de destino requiere autoridad de cambio. La copia se efectúa
como una sola escritura en PostgreSQL, con número, hash y texto completo.
El número es clave única. Si hay una transacción abierta, `COMMIT` confirma
la copia y `ROLLBACK` la descarta. Ante una desconexión, verificá el número y
el hash en el destino antes de repetir. La copia queda sujeta a los permisos
y al ciclo de vida del destino. Restringí su lectura al personal autorizado.

El plazo de 1 a 3650 días de 24 horas protege el original frente a borrado
y se mantiene después del traslado, el arranque y la restauración. Un archivo
reconciliado sin entrega durante ese plazo queda `Retained`, legible y fuera
de la cola de impresión activa. Tras vencer el plazo, el borrado sigue siendo
explícito. La exportación a PF permite usar los datos desde SQL y programas.
Los escritores de prueba usan un destino sintético.

## Antecedentes del kit

D11N está calificado en Codex Cloud release: build/Rust1.99.1,1303Rust,
378offline (incluye17contratos SEARCH), C/CL/PostgreSQL17.11 real y tres
reaperturas quiescentes PASS. --with-search instala SEARCH/FINDRUN y tres LF;
preflight compilados default7 y opcional9 PASS. Ver
[D11N](../../docs/architecture/D11N-reference-lf-search.md) y su runner reproducible:

```sh
python3 scripts/test/test_order_search_local.py \
  --bin-dir /ruta/al/sdk-release \
  --postgres-bin-dir /ruta/a/postgresql/bin \
  --evidence-dir /ruta/nueva/de/evidencia
```

El runner usa procesos propios y una base nueva por socket Unix privado, sin
Docker, /proc, instalación o configuración de servicios del host. Congela siete
artefactos, compara LF con SQL y guarda once páginas/casos antes de reaperturas
orderly/runtimecrash/databasecrash. Al pasar elimina su fixture. Los cortes esperan
cierre durable de sesiones: no certifican el crash durante publicación de historial,
transacciones en vuelo, potencia, migración, ISO/full o debug. La versión17.11
Cloud no sustituye la evidencia18.6 de D11M.

Resultado vigente D11M:32controles C/CL/PostgreSQL,11carreras,18cortes y
tres reaperturas reales PASS con SDK release/UID1000; RC all PASS1303Rust/166,363s, sin instalación.
Las notas de D11G–K inferiores conservan los resultados históricos de cada bloque. Usa el runtime
autenticado y sus PF/SQL; no crea un backend alternativo. ORDAPP inicia el modelo
de clientes/artículos/pedidos/stock/movimientos. ORDDEMO y el cierre D11F permanecen
como circuito calificado independiente; no se debe enviar este inventario al
cierre ORDDEMO ni descontarlo otra vez.

El instalador nuevo l400-order-entry-demo requiere --source-dir examples/order_entry.
Sin --install sólo lee/valida siete fuentes y sus hashes. --install exige PostgreSQL
configurado, `L400_RUNTIME_SOCKET` y ORDAPP ausente. Rechaza canales de job
heredados: usa un job propio para el preflight de unidad vacía y las operaciones
PF/LF/SQL, y otro job dedicado a publicación de catálogo. Crea ocho PF (maestros con REV, stock, movimientos de recepción y cuatro PF
de pedidos/estado terminal), importa C/CL y activa ORDRUN al final. No adopta
bibliotecas, reemplaza objetos o reintenta instalaciones parciales. Un fallo
conserva los objetos parciales para inspección; no hay rollback global del instalador.

## Operación del kit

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
movimientos retenidos no se reutilizan aunque falte su cabecera.

El argumento opcional de precio en `TAPE:7@0.10` fija la cotización esperada
en el alta o la edición. Sin él, el programa toma el precio vigente al ejecutar.
La forma con precio requiere dos decimales y la misma escala que el maestro.

## Chequeos

26 métodos C17 con RPC simulado ejecutan el programa real en DSO pequeño; no son
prueba de rollback/durabilidad PostgreSQL. El probe preparado
scripts/test/test_order_entry_database.py exige ORDAPP recién instalado en un
runtime PG dedicado y compara alta/edición/reprecio/stock/movimientos/rollback,
revisión repetida y unidad exterior. --verify-restart es sólo lectura y exige
peer nuevo. No inicia ni configura servicios; todavía NO EJECUTADO. Rust del
instalador sólo tiene formato/sintaxis, sin build/check ni invocación real del CL.

## Maestros y recepción de stock D11H, implementados sin calificar

```text
CALL PGM(ORDAPP/MASTRUN) PARM(C C3 0 'Customer three' Y 0.00)
CALL PGM(ORDAPP/MASTRUN) PARM(A BOLT 0 'Reference bolt' Y 2.35)
CALL PGM(ORDAPP/RECEIVE) PARM(R01 BOLT 10)
CALL PGM(ORDAPP/ORDRUN) PARM(O3 C3 0 'BOLT:2')
CALL PGM(ORDAPP/MASTRUN) PARM(A BOLT 1 'Reference bolt' N 2.40)
```

MASTRUN admite C(customer) o A(article), ID, revisión esperada, nombre, activoY/N
y precio. REV0 exige alta nueva; una edición comprueba su revisión bloqueada y
la incrementa. El nombre es ASCII imprimible de1–64 bytes (apóstrofes escapados),
no soporte Unicode general. C exige precio0.00; A admite DEC8:2 exacto no negativo.
El alta A crea STOCK0 dentro de la misma unidad; las ediciones nunca fijan stock.
Activar/desactivar conserva la identidad y las referencias; no hay borrado físico.
Los pedidos nuevos/ediciones requieren maestros activos. Una edición de maestro
no repricia pedidos ya guardados: se reprician al editar explícitamente el pedido.

RECEIVE admite ID de recepción y SKU, tokens1–10, más cantidad positiva INT.
Requiere artículo activo. STKMOVE(RID único,SKU,QTY,BALANCE) se admite antes de
incrementar stock; el resultado y el incremento se confirman juntos. Repetir RID
falla antes de aplicar, no declara éxito idempotente. Un choque único entre dos
recepciones concurrentes debe fallar/revertir; falta probarlo nativamente. Los
predicados impiden exceder INT_MAX. No hay ajuste negativo/reversión/borrado ni
registro de proveedores/contabilidad: es la entrada de stock mínima para usar un
artículo nuevo. ORDMOVE registra salidas/devoluciones de pedidos; STKMOVE conserva
recepciones históricas, no el balance corriente tras futuros pedidos. Las semillas
stock100 son datos iniciales sintéticos reproducibles, no recepciones auditadas.

Mismas reglas de unidad propia, CPF, rollback y COMMIT incierto que ORDRUN.
Sólo comandos SQL internos sobre runtime autenticado; no se toca autoridad ni
servicios. Escritores SQL/nativos externos autorizados pueden violar las reglas:
no se añaden FKs/triggers o seguridad adicional. No se migra/adopta un ORDAPP
anterior; el kit actualizado exige instalación nueva y falla si ya existe.

21 métodos C/RPC de maestros/recepción PASS, más26 de pedidos. No equivalen a47
controles PG. El probe preparado v2 incluye revisiones de maestros, recepción,
duplicado/overflow, alta de pedido con nuevo SKU, desactivación/reactivación y
unidad exterior, con snapshot de los siete PF y13 objetos tras peer nuevo.
NO ejecutado. Build Rust, CL real, PG, concurrencia y reinicio quedan pendientes.

## Cancelación y cierre de estado D11I, implementados sin calificar

```text
CALL PGM(ORDAPP/ENDRUN) PARM(CANCEL O1 3)
CALL PGM(ORDAPP/ENDRUN) PARM(CANCEL O1 3)
CALL PGM(ORDAPP/ENDRUN) PARM(CLOSE O3 2)
```

ENDRUN requiere acción CANCEL/CLOSE, OID y revisión OPEN positiva esperada.
CANCEL devuelve todas las cantidades actuales en orden SKU, registra ORDMOVE de
cantidad anterior a0 con delta positivo, y cambia a CANCELED con REV+1. Conserva
líneas/precios/NET originales como historial; no representan reserva vigente ni
venta de una orden cancelada. CLOSE cambia a CLOSED con REV+1, conservando stock,
líneas y movimientos: las existencias ya se descontaron al crear/editar. No es
el batch COBOL/PRTF ni el cierre ORDDEMO/D11F.

Ambas acciones registran ORDEND(OID único,ACTION,BASE,REV,CID,NET,LINES) junto a
su decisión en la misma unidad. Repetir exactamente acción/OID/revisión OPEN
original comprueba cabecera, detalle y registro; CANCEL además comprueba las
cantidades de sus movimientos retenidos. Sólo después informa REPLAY(YES), sin
INSERT/UPDATE/DELETE. El balance histórico de una devolución no tiene que ser
el stock corriente tras otros pedidos/recepciones. Acción opuesta, revisión
nueva/obsoleta, registro ausente/cambiado o estado desconocido fallan sin reaplicar.
ORDRUN ya rechaza ediciones de estados distintos de OPEN; no hay reapertura.

Una devolución exige stock existente y espacio hasta INT_MAX; error en cualquier
SKU revierte también los SKU anteriores y ORDEND. CLOSE/replay sólo leen stock
válido. No se repricia ni se exige maestro activo para finalizar una orden ya
aceptada; desactivar un maestro no impide liberar sus existencias. Los precios,
revisiones y filas anteriores se validan antes de decidir. La salida posterior
a COMMIT no determina ausencia de efecto. Un COMMIT incierto no se reconecta ni
reintenta automáticamente: inspeccionar ORDEND/cabecera/detalle/movimientos y,
si corresponde, repetir explícitamente la misma acción/base. No se crea auditoría
contra escrituras SQL/nativas externas autorizadas, ni se promete exactly-once de
transporte con un mock.

El kit nuevo tiene siete fuentes (3C/4CL), ocho PF y16 objetos. Instalación sólo
en namespace nuevo, sin adoptar/migrar uno anterior. El probe lifecycle-v3 conserva
maestros, recepciones, estados terminales y snapshot/IDs; no acepta evidencias v1/v2.

## Calificación consolidada preparada, NO ejecutada

72 métodos ligeros C/RPC PASS en conjunto:26 pedidos,21 maestros/recepción y25
terminales. Formato Rust, C17 y AST/guards CLI PASS; no typecheck ni PG real.
`test_runtime_database.py --call --order-entry --evidence NUEVO.json` conecta el
instalador y probe a su laboratorio PG descartable existente y a sus reaperturas
orderly/runtime-kill/PG-kill. Exige --call y evidencia nueva; nunca reintenta una
fase fallida. El probe comprueba devoluciones, cierre sin doble descuento, replay,
revisión/acción opuestas, rechazo de edición terminal, unidad exterior y rollback
tras overflow del segundo SKU, seguido de reparación de datos sintéticos explícita.
Ese comando NO se ejecutó aquí. D11J añade probes reales de concurrencia/cortes preparados, aún no ejecutados.

Al liberar LCC: recursos/toolchains, build targeted jobs1 y gates rápidos obligatorios,
kit nuevo/probe secuencial/reaperturas, casos concurrentes/cortes D11J preparados por ejecutar,
cortes COMMIT y regresiones D11F/RC. No iniciar pantallas ni recovery más amplio
antes de consolidar este checkpoint; no push hasta gates. A04/F11 siguen abiertos.

## Probes D11J preparados, NO ejecutados

Once carreras y18 cortes de workers antes de enviar COMMIT / después de retorno
confirmado antes del ack de aplicación;40 jobs en namespace ORDPROBE nuevo. No
corte in-flight, pérdida de ack de transporte o powerloss. Fuentes de negocio
exactas d143528 permanecen intactas; C generados sin compilar. PASS30 validadores
Python de evidencia sintética, no ejecución real de esos casos.

El wrapper --order-entry-faults --order-entry-candidate SHA exige --order-entry;
creará únicamente objetos batch de laboratorio y registrará hashes públicos del
candidato. Procesos/backends/locks reales, efecto único, todos los snapshots/IDs/
jobs/logs y peer nuevo en cada reapertura son condiciones obligatorias de PASS.
Una reconexión al mismo proceso se rechaza. Esperar que RENT libere la franja,
compilar/gates y seguir [D11J](../../docs/architecture/D11J-reference-fault-preparation.md).
No se ejecutó ese wrapper ni se modificaron servicios/seguridad; sin push.

## Estado nativo D11K y franja

[Checkpoint D11K](../../docs/architecture/D11K-native-order-integration.md): build,
Clippy,1303Rust RC y323offline PASS;32controles nativos secuenciales; un prefijo
11carreras/16cortes real, sin matriz/reapertura completas. Las notas anteriores
D11G/H/I/J conservan lo observado en su fecha, no describen el build vigente.
Contrato de faults ahora v2: identidad/XID/control dentro de la barrera; snapshots
íntegros antes/después. La nueva captura de arranque conserva WRKJOB/logs incluso
si READY=0; no tiene aún validación nativa completa. No ampliar tiempos para
aceptar una muestra sin procesos activos. No es corte durante COMMIT.

Franja liberada a LCC al cerrar este checkpoint; nuevo ensayo en próxima franja,
sin publicar ni presentar aplicación/ISO/F11 terminadas.

## Resultado nativo vigente D11M

[D11M](../../docs/architecture/D11M-release-order-qualification.md): wrapper original
completo PASS102,135s en fixture nuevo, SDK release congelado.11 carreras/18 cortes
y tres peers nuevos con negocio/IDs/40jobs/logs exactos. READY0,0134–0,0807s;
ningún límite/check desactivado. Debug85MB mostró coste de checksum previo al
spawn que excedió startup8s: esa limitación sigue registrada, no es un fix debug.
Los cortes son antes/después de COMMIT confirmado, nunca en vuelo. RC all PASS1303Rust/166,363s, sin instalación; sin push. F11/A04 generales, búsqueda/pantallas/COBOL/PRTF/recovery global
y aceptación instalada siguen pendientes. No iniciar alcance nuevo antes de revisión.

## Búsqueda LF D11N — implementada en fuentes, no calificada

Instalación optativa --with-search, sólo namespace ORDAPP nuevo: nueve fuentes,
ocho PF/tres LF/21objetos. Sin el flag se mantiene el kit de siete fuentes.
Ayuda del instalador actualizada en código; su binario y C/CL nuevos aún requieren
compilación coordinada. No migra un ORDAPP D11M existente.

Uso previsto tras calificación:

```text
CALL PGM(ORDAPP/FINDRUN) PARM(C 'Reference customer one' '' 10)
CALL PGM(ORDAPP/FINDRUN) PARM(A 'Reference nut' '' 10)
CALL PGM(ORDAPP/FINDRUN) PARM(O C1 '' 10)
CALL PGM(ORDAPP/FINDRUN) PARM(O C1 O1 10)
```

C/A seleccionan NAME exacto; O selecciona CID exacto. AFTER vacío inicia el grupo;
un ID lo reanuda mediante SETGT, sin exigir que ese ID todavía exista. LIMIT1–20.
Conserva nombres duplicados y devuelve inactivos/estados terminales, sin filtrar
ni alterar stock. ORDSEARCH_ROW/PAGE contienen JSON y continuación por último
ID emitido sólo si MORE=true. Se verifica CLOSE antes de publicar una página.
No es búsqueda por prefijo, snapshot entre páginas ni pantalla DSPF/subfile.
Respeta unidad/autoridades/overrides existentes; un cursor OASEARCH previo no se
adopta ni cierra. Si OPEN/CLOSE es incierto se detiene sin retry. Validar REV de
nuevo mediante los escritores antes de modificar un resultado leído.

Pruebas ejecutadas:70Python puros+4guards/help, formato/AST/bounds/diff. Contratos
C nativos y PG/reaperturas preparados, no corridos. Para futura integración usar
runtime dedicado nuevo, instalar --with-search y el probe con --prepare-fixture;
--verify-restart sólo compara un PASS previo desde un proceso nuevo. No ejecutar
pruebas C/discovery ni builds sin franja. Sin nueva aceptación F11/ISO/full/RPG.

## Presentación de resultados guardados

El [formateador de páginas](../../docs/ordapp-search-view.md) muestra la búsqueda
ORDAPP como tabla de clientes, artículos o pedidos, con importes exactos y
continuación por ID. Acepta líneas ORDSEARCH o el JSON de respuesta capturado.

```sh
python3 scripts/test/order_entry_search_support.py \
  --type C --key Same --limit 20 < salida.txt
```

Usar los mismos tipo, clave, límite y AFTER de la consulta guardada. La vista
indica el siguiente ID y muestra el CALL correspondiente como texto, o el final
del grupo. Para otra página, pasar su captura y `--after <ID>`. `--help` contiene
las opciones; el protocolo mantiene igualdad de grupo y continuación exclusiva.
