# D05BV — Reserva lógica de AS por perfil, 21/10/2026

Brecha original F05/F08 del inventario de jobs y recursos: los presupuestos
existentes de clase sumaban por JOBQ o SBS, pero un perfil podía iniciar trabajos
en distintas colas y subsistemas sin un límite agregado propio.

El nuevo `SCOPE(*USRPRF)` en `L400DSPBUD`/`L400CHGBUD` suma las reservas de AS
declarada de sus jobs batch en todas las colas y subsistemas. Por ejemplo, con
límite128MiB y dos jobs de clase128MiB, ambos pueden entrar durables en sus colas,
pero sólo uno obtiene un claim a la vez. El segundo queda pendiente hasta que
el primero libera capacidad. No se rechaza una cola sólo porque esté llena la
reserva; sí se rechazan antes de asignar número una clase individual mayor al
límite, una clase ausente o una identidad incompatible.

Es contabilidad de límites virtuales declarados por clase, por job. No mide RSS,
CPU ni la suma real de procesos/hijos; no implementa cgroups, cuotas físicas ni
un presupuesto de sesiones interactivas. G05 y los recursos operacionales completos
siguen abiertos. No agrega provisión de usuarios, credenciales o acceso del host.

## Identidad, control y observación

El objeto `QSYS/PERFIL` de tipo *USRPRF con ID durable debe existir y representar
una cuenta NSS actual. El operador requiere su *ALL actual y autoridad de biblioteca.
Primero revisa OBJID mediante DSPOBJD y consulta:

```
L400DSPBUD SCOPE(*USRPRF) OBJ(QSYS/PERFIL) OBJID(<ID>)
```

La tabla adicional muestra PROFILE, UID observado, OBJID y el tipo de contrato.
La tabla anterior mantiene SCOPE/OBJ/OBJID/ASMB/RESERVED_ASMB/UNCLASSIFIED/KIND.
Para cambiar debe pasar el UID revisado y confirmación explícita:

```
L400CHGBUD SCOPE(*USRPRF) OBJ(QSYS/PERFIL) OBJID(<ID>) UID(<UID>) ASMB(128) CONFIRM(*YES)
```

Los marcadores se reemplazan por lo observado; no son valores ejecutables. UID
es opcional al consultar y obligatorio al cambiar un perfil. En *JOBQ/*SBS se
rechaza UID; el contrato anterior se conserva. `ASMB(*NONE)` elimina explícitamente
el límite, conservando historia y reconciliación de intentos inciertos.

Se guarda nombre canónico, UID y OBJID sin remap ni reemplazo implícito. No se
permiten dos límites con el mismo UID o ID ni colisión con IDs JOBQ/SBS. Se valida
NSS y catálogo al controlar/consultar, al admitir SBMJOB/materializar cursores,
antes de claim y antes de cualquier efecto del worker. Alias de mayúsculas NSS
con UIDs distintos fallan. Un cambio externo de identidad bloquea nuevos claims;
no se adopta otra cuenta/objeto ni se reescribe la identidad de jobs capturados.
Restablecer ese dominio requiere recuperación revisada; el remapeo no es parte
de esta API. El lifecycle existente de *USRPRF ya impide DLTOBJ/RNMOBJ genéricos.

El lock de catálogo precede al scheduler. Un catálogo ocupado pospone claim sin
aceptarlo; un lock envenenado falla. El claim y su reserva se persisten como una
sola decisión del scheduler. Se vuelve a validar el perfil bajo el lock antes
del efecto del worker. Un error no asigna otra clase ni repite el job.

## Estados, límites y compatibilidad

Starting/Running/RunningHeld/Ending consumen la reserva; Queued/Held pendientes
no la consumen todavía. Interrupted incierto la conserva hasta reconocimiento
explícito; quitar un presupuesto no reconoce ni reproduce intentos. Las salidas
terminales liberan capacidad. No se puede reducir el límite por debajo de la
reserva activa/incierta ni introducirlo sobre intentos de costo desconocido.
Un costo pendiente anterior mayor o ausente queda bloqueado, con política original
intacta. Los límites de perfil se componen con los de cola y subsistema.

Hasta128perfiles configurados, ASMB64..1048576MiB y sumas enteras comprobadas.
Scheduler15 añade el mapa opcional de perfiles. Migra1..14 sin inventar ese mapa;
una etiqueta antigua con perfiles no vacíos se rechaza antes de escribir.
Se conservan jobs, routing, prioridad, aging, cursores y asociaciones previas.
La metadata de comandos es84 por el nuevo alcance y UID; protocolo de transporte1,
ABI C y política de kernel2.6 quedan intactos. Los25fixtures que comprobaban el
esquema actual se actualizan a84; sus negativas obsoletas se conservan.

## Evidencia y límites de aceptación

PASS1242Rust/125Python/fmt/build/Clippy estricto/terminal. Siete unidades nuevas
incluyen suma entre colas/subsistemas, otro UID sólo sintético, identidades/costos
inválidos sin cambio de bytes/número, reserva incierta y reconocimiento, composición
con cola, política pendiente inmutable, migración14 y rechazo de etiquetas viejas,
revisión NSS real y perfil reemplazado que no admite ni obtiene claim.

24checks nativos usan el UID NSS real existente en un runtime privado. El carrier
*USRPRF es una réplica sintética de catálogo para esa cuenta; no se crea un usuario
OS ni una credencial. Un CL compilado configura el límite con UID explícito y
programas C reales esperan/liberan datos mediante DTAQ. Se comprueba que ambas
colas están liberadas y sus distintos subsistemas activos antes de atribuir la
espera al presupuesto. Hold/release, fin y logs nativos prueban conservación y
liberación. La recuperación prepara Starting en un root frío propio sin proceso
ni efecto: es una frontera sintética, no un crash/powerloss físico. El reinicio
mantiene la reserva y no despacha/repite hasta RCVJOB explícito.

Tres fallos iniciales de fixture se conservan: nombre repetido CLS/JOBD, columna
OBJID supuesta y cola recién registrada aún retenida. Sus checks parciales no son
aceptación ni se suman. Final24 añade requisito de colas habilitadas y control CL.
No hubo cambio de producto por esos fallos ni repetición del core sin cambios.
Regresiones y restauraciones independientes se registran en la evidencia externa
`evidence/profile-resource-budget-20261021`; los mismos24checks con nativos
recuperados califican el respaldo y no son otros24casos funcionales.

No certifica UID ajeno real, enforcement full/ARM64/BPF/ZFS/cgroups, ISO instalada,
Oracle/PG, reboot físico, soak/carga, backup coordinado o F05–F13 completo. Cuotas
CPU/RSS/físicas por perfil, administración completa, retención y recuperación
integral siguen pendientes; no se incorpora alcance v2.

## Presupuesto y continuidad de la verificación

La limpieza inicial retiró446rmeta aislados, sus446copias de restauración y27
nativos anteriores redundantes, después de verificar archivos comprimidos y
919leases exclusivos. Ahorro neto/tmp464670720bytes;139comprimidos anteriores
intactos más un nuevo respaldo exacto de caché. Fuentes, SDK actual, depfiles,
fingerprints, historia, bases y evidencia permanecen.

La décima regresión, módulos COBOL, alcanzó33checks parciales antes de que el
guard propio320MiB detuviera y esperara su grupo. Esos33no se cuentan como suite
aprobada; las nueve suites completas anteriores conservan405checks aprobados.
El fixture `/tmp/l400-private-local-nrzb_qrm` con317145088bytes asignados queda
intacto, incluidos seis PGM compilados. No se atribuye la interrupción a GitHub
ni a cuotas externas.

Para continuar se respaldaron exactamente cuatro variantes antiguas de caché
estática Cargo, distintas por inode de los27SDK actuales. El tar.xz ocupa
47674652bytes; cada variante se restauró y verificó individualmente antes de
retirar original y copia recuperada, con lock Cargo y leases exclusivos. Se
liberaron429449216bytes, ahorro neto real381771776descontando47677440bytes asignados al comprimido. No se
promete recompilar bits históricos desde las fuentes actuales: su recuperación
exacta depende de ese archivo opcional, con SHA y manifiesto retenidos. Los141
comprimidos, fixture interrumpido, trazas y SDK27 quedaron verificados.

Se mantuvieron reservas256MiBworkspace/512MiBtmp y presupuesto80/720MiB. El
nuevo baseline conserva el fixture; el pico temporal512cabe en
`max(512,128+288+224)+80=720`: retención128, recuperación nativa288, fuente224
y contingencia80. La suite COBOL completa pasó al reanudar. Sólo se repite la
suite interrumpida; las nueve completas se reutilizan con sus logs y SHA.

PASS1085checks en25suites:34módulosC/57MSGFpolicy/32severidad/11prompt/
69límiteEntradas/75bytesDTAQ/12retención/42bindings/73capacidadDTAQ/
50módulosCOBOL/21policy/54fuentePolicy/42áreaBackup/44DTAQLIB/39módulosCL/
23selección/31audit/43proyectoFuente/29usuarios/79áreaLifecycle/42escape/
46primerMiembro/44metadataJob/32áreaLIB/61MSGFlifecycle. El fixture de usuarios
conservó un FAIL por dos aserciones positivas de tabla que aún esperaban79;
ambas ahora exigen84 y la negativa999 permanece. Sólo se repitió esa suite y
se ejecutaron las seis restantes, conservando las18completas anteriores.

RC compuesto9.773sPASS:307entradas Rust/Cargo revalidadas por SHA, core1242/125
aceptado una sola vez, Rustdocs y restantes smokes/backup/upgrade locales.
eBPF sin bpf-linker y QEMU instalado explícitamente no ejecutados. El reporte de
soporte local es degradado y no se presenta como enforcement full.
