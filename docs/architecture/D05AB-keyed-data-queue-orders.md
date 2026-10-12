# D05AB — Selección multiclave de DTAQ

Continuación [D05AC](D05AC-keyed-data-queue-operator-console.md): vista TUI multiclave y recorridos cloud. La mención de vista EQ siguiente describe este checkpoint previo.

Continuación R06/F05 de D05Z/D05AA. La investigación primaria transmitida por el
padre resuelve la decisión de selección antes bloqueada. Se conserva la vista
EQ existente y el alcance maestro; no acepta G05/full ni exige interoperabilidad.

## Evidencia y adaptación

Evidencia recuperada por el padre mediante búsqueda pública, transmitida en la
continuación del2026-10-11:
[QRCVDTAQ IBM7.4](https://www.ibm.com/docs/en/i/7.4?topic=ssw_ibm_i_74%2Fapis%2Fqrcvdtaq.htm),
[RECEIVE_DATA_QUEUE](https://www.ibm.com/docs/ssw_ibm_i_74/rzajq/rzajqudfreceivedtaq.htm)
y corroboración histórica
[V5R4 obj.pdf](https://public.dhe.ibm.com/systems/power/docs/systemi/v5r4/en_US/obj.pdf).
No se reintentaron desde este entorno páginas bloqueadas ni se modificó acceso.
Se usa esa evidencia suministrada; no se afirma haber ejecutado un sistema IBM.

La selección recorre claves ascendentes y toma la menor que satisface EQ/NE/LT/
LE/GT/GE; iguales conservan FIFO. LT/LE no eligen la más cercana inferior.
Ejemplo: admitir GGG(1), XXX(2), AAA(3), GGG(4); repetir LE con umbral XXX produce
AAA(3), GGG(1), GGG(4), XXX(2). REMOVE*NO conserva esa selección sin consumir.
Key-data de IBM devuelve la clave elegida; si el caller reutiliza ese buffer debe
restaurar el umbral para repetir la consulta original.

Comparación del producto: bytes u8 sin signo en orden lexicográfico, clave fija.
No se ha demostrado equivalencia con colación IBM/EBCDIC ni Unicode lingüístico;
no se inventa. Texto sigue UTF-8, KEYHEX sigue binario exacto. Esta diferencia
expresa sigue pendiente para cualquier interoperabilidad que se requiera luego.

## Contrato implementado

KeyOrder público EQ/NE/LT/LE/GT/GE y DataQueue.receive_keyed devuelven KeyedEntry
{key,sequence,data}. Búsqueda no muta el umbral de entrada: clave elegida y umbral
separados evitan cambiar silenciosamente consulta. receive_keyed_eq conserva su
API y payload anteriores. Todos los operadores seleccionan primera clave física
ascendente válida: prefix paraEQ, recorrido ascendente para los demás, FIFO por
secuencia entre iguales. Registros corruptos encontrados fallan antes de consumo.

Mutex/lease/autoridad/cancelación/flush/CAS/poison previos se conservan. Peek
selecciona igual sin retirar; read consume sólo elegida. WAIT0–30/pinOBJID y
permisos agregados legacy permanecen. Sin exactly-once de aplicación, replay de
ACK perdido, garantía de equidad o power-loss certificado. No migración de
formato2 ni driver/BerkeleyDB nuevo. Recorrido relacional O(n), sin índice nuevo,
cuotas/global escala operacional todavía pendientes.

RCVDTAQ KEYHEX(...) KEYORDER(...) PEEK(*YES|*NO) admite las seis comparaciones.
Resultado estructurado devuelve DTAQ/ID/KEYORDER/SEARCH_KEYHEX/KEYHEX/SEQUENCE/
LENGTH/DATA_HEX/PEEK: distingue umbral y clave elegida, conserva datos binarios.
Mensaje textual legacy mantiene payload UTF-8 lossy; para conocer clave elegida
se usa resultado estructurado o API Rust. ABI CL key-data mutable general sigue
pendiente y no se afirma compatibilidad binaria con IBM.

Servicio procesa esta respuesta estructurada en contexto autenticado actual,
con validación de parámetros, autoridad, identidad y rango de espera antes de
consumir. Metadata48 enumera operadores. Vista dedicada D05AA continúa EQ:
DISPLAY/mutaciones conservan su filtro exacto e ID; el resultado de RCVDTAQ
adicional no cambia sus filas ni la elección de clave de la pantalla. No se
aplican secuencias globales crecientes a una vista multiclave que no existe.

## Pruebas

Los seis operadores contra múltiples claves desordenadas y duplicadas; peek
repetido devuelve mismo key/sequence/data y read retira esa entrada. EjemploLE
IBM completo, recuperación tras primera entrada y restauración del umbral frente
a la clave devuelta. Límites estrictos y bytes7f/80/ff prueban orden propio,
no equivalencia de colación IBM. Ocho consumidores/100 entradas: sin duplicados,
clave no coincidente intacta. Resultado estructurado conserva ambos keys.

Sonda con peers reales en Docker offline reproduce cada operador, peek/read con
clave/sequence elegidas, LE tras reinicio y regresiones de vistaEQ/UTF-8/revocación.
Los tests anteriores de operador no implementado cambian sólo su input a BAD,
que sigue inválido: la funcionalidad GE ahora está probada positivamente, no se
elimina la assertion negativa de parámetros. Resultados exactos y evidencia en
resume.md y output/validation/cloud-f05-keyed-orders-20261011. R06/G05 completo,
waiter scheduling, ABI/UI multiclave, backends y operación siguen abiertos.
