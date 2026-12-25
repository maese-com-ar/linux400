# D05DG — productor JOBD calificado y selección de default

27/10/2026. R02/R05/F05 sobre `9030e6dde8a7c493963870e226d62d5ff9393325`.
Cierra una brecha del registro calificado: el productor/lector de JOBD todavía
exigía un nombre bare, y SBMJOB buscaba ese string directamente en cualquier
snapshot. No activa17 ni ejecuta publicación, admisión instalada o dispatch.

## Contrato local explícito

El payload JOBD **versión5** usa biblioteca/cola permanente exacta, ID de cola
obligatorio y referencia de clase *CLS exacta (spec/ID/digest). Conserva los mismos
atributos, rangos, libraries, prioridad y AGESTEP opcional del perfil existente.
La versión es del JSON Linux/400, distinta del registro17 y de las ABI2/3;
no representa un layout JOBD IBM ni una compatibilidad general.

Los productores bare conservan sus versiones2/4 y su interpretación QSYS. La
forma1–4 sigue rechazando una cola calificada;5 rechaza una cola sin biblioteca.
No se reetiquetan archivos antiguos ni se adivina un OBJID. Versiones desconocidas,
QTEMP, selectores/rutas, pin ausente y tipos/rangos inválidos fallan explícitamente.
El cálculo de versión de revisión conserva5 si la cola es calificada y mantiene
las reglas previas3/4 para bare, incluido el vínculo `previous` exacto.

`new_jobd` es el productor **real** extraído del comando existente, anterior a su
frontera de target/publicación. Lee tipo/ID de cola y clase del catálogo del caller,
reusa autoridades existentes de bibliotecas/objetos y valida el payload completo.
Ni flags ni hashes crean Approval: los digests aquí fijan definiciones de datos,
no acreditan seguridad/procedencia de código nativo. La publicación y revisión
por journal conservan su mecanismo existente y no se ejecutan en esta tanda.

## Consumidores conectados

El lector, `definitions::admission` y `L400DSPJOBD` aceptan la forma5 y vuelven a
comprobar pins/autoridades/clase. Admission devuelve contexto/política; no envía
un job. Identidad y raíz del caller se conservan; sólo los atributos declarados
de library list/current library forman el contexto efectivo retornado.

El selector `queue_key` está llamado desde la rama real SBMJOB antes de los
checks existentes de *USE/NSS/binding/pools y antes de asignar número de job.
Bare histórico significa QSYS. Para16 produce la key bare sólo si la biblioteca
es QSYS;17 produce la key calificada exacta. Para un default JOBD, el pin de esa
key debe coincidir con el del payload. Un override explícito conserva su contrato:
los checks reales de autoridad y binding posteriores siguen siendo obligatorios.
No hay LIBL, adopción de reemplazo, replay o segunda ruta de despacho.
Los planes single/series/cursor ya consumen esa misma queue normalizada.

La metadata del prompt create/revise permite expresar la biblioteca sin cambiar
el default bare QBATCH. La lógica de revisión/persistencia instalada se compila;
no se declara validada por el cálculo de versión aislado.

## Prueba y frontera

[Recibo](../plan/d05dg-jobd-evidence-20261027.json):41 pruebas core seleccionadas
y2 TUI,6 nuevas. Productor→payload propio de fixture→lector→contexto/política→
consulta JSON reales, homónimos APPA/APPB, selección de defaults16/17, override,
pins obsoletos, clase reemplazada, versiones/aging y rechazo USER. Un selector
válido no cambia next_number/jobs. Las fixtures no llaman publicación: sólo crean
archivos de entrada sintéticos en una raíz temporal propia, con metadata de
catálogo para comprobar los lectores. `.catalog-stage/pending/audit` quedan vacíos.
No son una vía alternativa de instalación, admisión nativa o ejecución.

No Scheduler operativo, SBMJOB instalado, Worker/CALL, main/servidor, transporte
humano, journal/recovery/historial/F09, señales o motor real. No prueba de
publicación o revisión positiva por journal, migración instalada, Db2/SDK,
ISO/full/ARM64/musl/XML. No SQL se ejecuta en las nuevas unidades de este bloque.

Quedan bootstrap/selección del runtime17, creadores/registro de routing y objetos
no-QSYS y coordinación/activación durable de todos los sidecars. Son conexiones
de código aún pendientes, además de las pruebas instaladas excluidas; no se
convierten en meros problemas de permiso por este cierre. Db2, DDS y PTF mantienen
sus insumos esenciales separados del desarrollo de namespaces.
