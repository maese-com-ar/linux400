# D05AC — Operadores DTAQ en consola y aceptación cloud acotada

Continuación R06/F05 de D05AA/D05AB. Reutiliza selección IBM ya verificada por
el padre: menor clave calificante, FIFO entre iguales. No nueva política de
consumo, colación o concurrencia; no G05/full aceptado. UTF-8 y comparación
binaria del producto mantienen el límite explícito de D05AB.

## Vista y selección

F8 edita clave de búsqueda; Tab/Shift-Tab eligen EQ/NE/LT/LE/GT/GE. Enter valida
longitud/hex exactos y vuelve a consultar sin consumir. F12 descarta la edición.
F4/F5/refresco conservan umbral y operador. Cambiar selección borra fila,
borrador y confirmación anteriores. Sin clave elegida no hay efectos.

DSPDTAQ estructurado admite KEYORDER; metadata keyed conserva KEYLEN/KEYHEX/
KEYORDER como longitud, umbral y operador. Para EQ mantiene filas anteriores;
para relacionales añade KEYHEX por entrada con clave real. Filas se ordenan
por clave y secuencia entre iguales: la secuencia global puede descender al
pasar a otra clave y no se reordena para ocultarlo. Vista acota conjuntamente
clave+payload a128KiB y1024entradas, rechaza completa al superar límites.

Decoder valida schemas, hex, longitud, operador, echo de filtro y predicado de
cada clave; orden de pares clave/secuencia y secuencias únicas. No admite una
clave fuera del filtro, forma incompleta, orden inverso o respuesta de otra
selección. FIFO y EQ conservan interfaces anteriores. Metadata49 marca extensión.

## Efectos y confirmación

F7 muestra candidata observada en vista (clave real) y consulta original. Enter
consume **primera calificante actual**, no fila seleccionada: no congela cola ni
promete consumir exactamente la candidata de una vista anterior. La mínima
puede cambiar entre vista y Enter; el core reevalúa bajo mutex. Recibo devuelve
clave realmente consumida y mantiene el umbral original, incluso si candidata
cambió. Se prueba esa carrera con nueva clave inferior antes de confirmación.

F6 continúa enviando a clave exacta de búsqueda; el operador sólo determina
consulta/recepción. No se infiere una clave de envío de la candidata actual.
Permisos, OBJID revisado y espera0 se revalidan antes del efecto. La respuesta
estructurada de receive se valida contra biblioteca/ID/operador/umbral, clave
calificante, secuencia, longitud/datos y consumo. ACK ausente/corrupto para
relacional es resultado incierto: purga y no retry. EQ conserva compatibilidad
con ACK legacy sin tabla; las tablas presentes también se validan.

Revocación o sustitución de identidad durante confirmación niega sin consumir;
error purga vista/borradores/selección. No reconexión para repetir ni rollback
supuesto. Candidate actual distinta, pero aún calificante, no es error: ésa es
selección definida, se informa su clave en recibo. No exactly-once de aplicación,
retención, equidad, power-loss ni interoperabilidad IBM implícitos.

## Evidencia y alcance

Pruebas unitarias: vista relacional sin consumo, límites conjuntos, secuencias
no globalmente crecientes, predicados/schemas/orden inválidos, elección Tab,
umbral constante tras recibir otra clave, cancelación y recibo incoherente
sin replay. Sonda offline real UID1001/65534, inputs sintéticos: seis operadores
por F8, selección de otra fila sin retarget, duplicados, repeticiónLE conservando
umbral, nueva candidata antes de Enter, revocación, ID sustituido, reinicio y
recorridos EQ previos. Capturas80×24/132×27; no sistema IBM/producción.
Resultados en resume.md y output/validation/cloud-f05-keyed-tui-orders-20261011.
Matriz: [aceptación cloud DTAQ](../plan/f05-dtaq-cloud-acceptance-20261011.md).

R06 completo sigue incluyendo ABI mutable general, formatos/backends/migración,
quotas/transacciones/backup, espera y operación general, colación equivalente si
se exige luego, instalación/full y QA externa. F05 además conserva scheduler,
program queues/mensajería/logs, data areas y spool completos. No sólo aceptación
externa pendiente ni se convierte esta matriz en gate.
