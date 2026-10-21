# D05BW — Concurrencia batch agregada por perfil, 21/10/2026

El límite de AS declarada de D05BV no permite expresar por separado cuántos
intentos batch de un perfil pueden estar activos entre colas y subsistemas.
Este incremento completa esa parte de las políticas agregadas de F05/F08 con
un tope explícito de intentos, compuesto con AS, JOBQ y SBS.

`L400CHGBUD SCOPE(*USRPRF)` conserva los requisitos de identidad NSS, UID y
OBJID revisados, *ALL actual y confirmación. `MAXACTIVE(1..1024)` configura
el tope; `MAXACTIVE(*NONE)` quita sólo ese tope y `*KEEP` u omisión lo conserva
al modificar AS. Un perfil nuevo queda sin tope de cantidad hasta configurarlo.
`ASMB(*NONE)` retira el presupuesto completo y requiere MAXACTIVE omitido o
*KEEP; no se mezcla ese retiro con otro cambio de cantidad.
Los prompts genéricos envían los defaults también para JOBQ/SBS: por eso
MAXACTIVE(*KEEP) es un no-op compatible en esos alcances. Otros valores y UID
se rechazan allí; no aparece un segundo límite de cantidad para cola/subsistema.

Por ejemplo, con UID e ID observados, `ASMB(512) MAXACTIVE(1)` permite que dos
jobs de clase128MiB entren en distintas colas, pero sólo uno obtiene claim.
`ASMB(512) MAXACTIVE(*NONE)` quita el tope de cantidad; la suma de AS sigue
limitada a512MiB. Los cambios exigen `CONFIRM(*YES)` y no cambian el costo de
jobs que ya estaban pendientes.

La segunda tabla de `L400DSPBUD` conserva sus cuatro columnas anteriores y
agrega MAXACTIVE y RESERVED_JOBS. La primera tabla permanece igual. La cantidad
cuenta Starting, Running, RunningHeld, Ending e Interrupted incierto, incluso
si queda AS disponible. Queued/Held pendientes no reservan; al alcanzar el tope
se acepta el job durable en cola y se pospone su claim. La transición a Starting
reserva cantidad y AS en la misma escritura del scheduler. Terminar libera;
una duda de ejecución conserva la reserva hasta reconocimiento explícito.

No se puede reducir por debajo de las reservas activas o inciertas. Un error
conserva bytes, identidad y política de los jobs pendientes; ningún control
implica replay ni reemplazo de cuenta/objeto. Mantiene las comprobaciones de
identidad al admitir, materializar, obtener claim y antes del efecto del worker.

Scheduler16 agrega un campo opcional de cantidad, por defecto ausente. Migra
1..15; los perfiles de15 mantienen UID/OBJID/AS sin inventar un tope. Etiquetas
anteriores a16 con un tope nuevo no vacío se rechazan antes de escribir.
Metadata85 describe el parámetro opcional. Transporte1, ABI C y policy2.6 se
conservan. No es una cuota de procesos/hilos, CPU, RSS o kernel; no incluye
sesiones interactivas ni crea usuarios o permisos del host.

El diseño y presupuesto quedaron registrados antes de editar. La limpieza
retiró sólo27nativos recuperados D05BV y dos bundles temporales extraídos de
la misma base comprimida en restauraciones anteriores:407633920bytes reales.
Los29archivos tenían leases exclusivos antes del primer unlink y sus bytes,
modos y SHA coincidían con miembros de comprimidos protegidos. No se creó otra
copia completa. Los repositorios restaurados conservan objetos, código, refs e
historia propios y pasaron fsck antes y después, sin alternates/shallow/commondir.
Para volver a usar su URL temporal de fetch hay que reextraer el miembro exacto
history.bundle; el comprimido base necesario permanece intacto.

Se preservaron143comprimidos, bases, cadenas y evidencia, incluido el fixture
COBOL interrumpido anterior. Reservas workspace256MiB y tmp512MiB; presupuesto
80/720 financiado antes del código. No hay reintentos GitHub, otros entornos,
producción, credenciales nuevas, cambios de seguridad, gastos, merge o deploy.

Las pruebas y recuperación independientes se documentan en la evidencia del
cierre. Otro UID de core y la frontera fría Starting son sintéticos. Cuentas
ajenas reales, cgroups/full/ARM64, ISO instalada, Oracle/PG, powerloss, carga
sostenida y recuperación integral permanecen sin ejecutar en esta tanda.

El core final pasó con1247Rust,125Python, fmt, build offline, Clippy estricto y
terminal. Cinco unidades nuevas cubren cantidad entre colas/SBS con AS libre,
otro UID sintético, control keep/clear y reducción atómica, estados activos/
held/ending/inciertos y reconocimiento, migración de perfiles15 y rechazo de
etiqueta vieja con cantidad. La unidad de servicio usa identidad NSS actual,
revisión UID/ID y controles inválidos sin escritura.

Los33checks nativos pasaron en runtime privado con el UID NSS existente y un
carrier *USRPRF sintético. CL compilado configura el tope; programas C esperan
por DTAQ en dos colas liberadas de distintos subsistemas activos. Con AS512 y
clases128, MAXACTIVE1 bloquea al segundo; omitir el parámetro conserva el tope,
hold conserva el slot y quitarlo permite dos. Reducir mientras hay dos falla,
finalizar libera y un Starting frío sintético conserva un slot hasta RCVJOB.
Se mantiene la comprobación del circuito AS anterior. Prompt genérico JOBQ con
*KEEP pasa sin modificar la política de perfil. No hay otro usuario OS ni un
crash físico; los casos no aceptan multiusuario/full/ISO.

Se preservó el primer FAIL de Clippy por un mut innecesario en un test, corregido
sin allowances. Después del primer core se revisó la compatibilidad de defaults
F4 y cambió el guard de servicio para aceptar *KEEP como no-op en JOBQ/SBS.
Ese cambio justificó reejecutar el core final; no se suman ambos conteos. El
circuito nativo33 pasó con el guard final. No se modificó Rust desde ese gate.

PASS1085comprobaciones en25suites de regresión y RC compuesto11.029s.
El core final se reutilizó con307entradas verificadas; Rustdocs y restantes
smokes/backup/upgrade se ejecutaron. eBPF sin bpf-linker e instalación QEMU
quedaron no ejecutados y el reporte de soporte es degradado.

Se preserva un FAIL de preparación de la suite FIRST: ADDPFM recibió CPF3202
por catálogo ocupado antes de ejecutar. La rama exclusiva try_write del servicio
retorna esa respuesta sin entrar a execute; se verificó su código/SHA y el fin
del fixture propio. Sólo esa suite se reintentó una vez, sin cambios, en un
root nuevo, y pasó46checks; las21suites completas anteriores se reutilizaron.
Las tres restantes pasaron. No se reintentó un efecto incierto ni se atribuye
el incidente a cuota remota; el log y evidencia fallidos permanecen.

Se recuperaron27artefactos nativos desde ZIP más la base BH requerida; bytes,
modos y SHA verificados. El mismo circuito33 pasó contra ese SDK independiente
en29.829s, sólo para calificar el respaldo. La recuperación de fuentes y los
143comprimidos previos se detallan en los manifiestos de cierre, sin retirar
ninguna base o delta de cadena.
