# D05Z — DTAQ persistente por clave: igualdad exacta

Continuación 2026-10-11: [D05AA](D05AA-keyed-data-queue-console.md) añade atributos estructurados y vista keyed dedicada con selección EQ conservada. Las limitaciones históricas de UI que siguen describen este checkpoint D05Z; comparaciones restantes aún no habilitadas.

Bloque WIP de R06/F05, continuación D05D. Mantiene el alcance maestro: no acepta
G05 ni completa el contrato general de colas, tipos/ABI, backups o perfil full.

## Evidencia primaria

[IBM JTOpen KeyedDataQueue.java, commit c781d9dc](https://github.com/IBM/JTOpen/blob/c781d9dc1604475a764ceee04368c1b03c89a85f/src/main/java/com/ibm/as400/access/KeyedDataQueue.java),
consultado el 2026-10-11, sustenta longitud de clave 1–256 bytes, FIFO para
colas keyed, igualdad como comparación por defecto, read consumidor y peek
no consumidor. Declara otras comparaciones, pero delega selección al servidor:
no prueba por sí solo su orden entre claves ni prioridades entre esperadores.
SHA de fuente/consulta en official-source.json. IBM Docs QRCVDTAQ/QSNDDTAQ
no fue accesible por web; no se eludió acceso. Este bloque sólo implementa EQ.

No exige interoperabilidad/EBCDIC: payload CL sigue UTF-8 y KEYHEX codifica
bytes exactos. No rellena/trunca claves; es un subset binario explícito.
WAIT infinito, collation, comparaciones NE/LT/LE/GT/GE, waiter scheduling,
comportamiento IBM completo ante IPL/caídas y autoridades granulares específicas
quedan pendientes de referencia primaria suficiente e implementación.

## Comandos y formato

CRTDTAQ DTAQ(LIB/Q) SEQ(*KEYED) KEYLEN(1..256) crea sólo una cola nueva sled.
SEQ(*FIFO) conserva el comportamiento previo; no conversión en sitio ni fallback
si backend seleccionado es BerkeleyDB. LIFO y opciones restantes no se simulan.
Keyed usa formato de datos2 y atributo protegido user.l400.dtaq.keylen; FIFO
permanece en1. Apertura actual rechaza formato desconocido o combinación
inconsistente antes de efectos. Metadata de clave se instala antes de catalogar;
creación incompleta keyed no puede abrirse como FIFO por el binario actual.

SNDDTAQ ... KEYHEX(00ff) MSG('texto ✓') admite payload de1–64512 bytes en API
binaria; frames/límites CL siguen vigentes. RCVDTAQ ... KEYHEX(00ff)
KEYORDER(EQ) WAIT(0..30) consume una entrada. PEEK(*YES), extensión explícita,
observa sin consumo y requiere *USE; send/read consumidor exigen *CHANGE.
DSPDTAQ ... KEYHEX(00ff) devuelve la vista bounded no consumidora del mismo key;
campos SEQUENCE/LENGTH/DATA_HEX existentes conservan bytes. Sin clave, keyed
rechaza APIs FIFO/display; con clave, FIFO rechaza reinterpretación.
OBJID opcional conserva revisión de identidad y WAIT(0) en comandos con pin.
Espera vuelve a validar permisos de biblioteca y objeto en cada intento,
atiende cancelación y no bloquea el mutex durante pausa. No promete equidad.

Metadata46 expone parámetros y límites. No incorpora ABI CL binaria general ni
pantalla keyed dedicada: el visor FIFO no conserva KEYHEX entre sus acciones y
no debe usarse para operar este subset. Comandos de sesión autenticada sirven
para la validación; UI completa permanece en F05/F04.

## Persistencia y concurrencia

Registros sled tienen clave física key fijo + secuencia u64 big-endian. EQ
escanea sólo el prefijo exacto y ordena iguales por secuencia de admisión.
No ofrece orden observable entre claves distintas. Mutex compartido entre
handles de la misma ruta serializa generación/admisión/flush y vistas;
recepción usa compare-and-swap para evitar consumo duplicado. La lease sled
impide abrir otro proceso simultáneo; peers concurrentes se atienden por el
servicio compartido, no por bases privadas de cliente. Alias/direct paths
fuera del contrato autenticado no califican enforcement full.

Insert/remove se confirman con flush antes de respuesta. Error incierto de
persistencia envenena los handles vivos compartidos y rechaza lecturas/efectos,
sin retry automático ni reapertura para ocultarlo. Tras cerrar todos los
handles y recuperación explícita se observa el estado persistido; una respuesta
perdida no vuelve a enviar ni restaura lo consumido. No exactly-once de
aplicación, ACK durable de receptor ni power-loss certificado.

Vista exige límites de entradas/bytes; rebasa límites => error completo sin
truncar. Payload/longitud de clave o registro corrupto se rechazan. Cuotas
globales, retención, migración, transacciones con otros objetos y BerkeleyDB
keyed siguen en plan. Binarios históricos ignoraban formato y no sirven para
acceder a nuevas colas keyed; no se promete downgrade seguro a esos binarios.

## Pruebas

Igualdad binaria, payload con NUL, claves distintas, FIFO de iguales, peek
repetido, consumo/reapertura, 8 consumidores/100 entradas sin duplicados,
espera por clave correcta, cancelación, límites, metadata cambiada, API FIFO
rechazada, fallo inyectado tras flush y poison compartido sin replay.
Comandos: parámetros/hex/longitudes inválidos, comparación no implementada,
revocación con peek permitido y efectos denegados. Sonda Docker cached offline
con UIDs reales1001/65534: KEYHEX, read/peek, revocación y reinicio.
Resultados exactos/evidencia/espacio en resume.md y
output/validation/cloud-f05-keyed-eq-20261011; sin push/Actions ni datos reales.
