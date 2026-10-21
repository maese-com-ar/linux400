# D05BX — Sondeo batch sin bloqueo innecesario de catálogo,21/10/2026

El circuito original F05/F08 de scheduling y recursos tomaba un read lock del
catálogo en cada sondeo, aun vacío, retenido o sin capacidad. Esa adquisición
podía competir con cambios exclusivos de fuentes/objetos sin existir un job
para iniciar. D05BW observó una respuesta CPF3202 antes del efecto en preparación
de fuentes; la contención legítima del servicio se conserva como contrato.

El scheduler ahora expone un chequeo previo de trabajo, sólo lectura. Comparte
el mismo iterador de elegibilidad con claim: estado, fecha UTC, JOBQ/SBS activos,
slots y límites agregados de AS/cantidad por perfil. Para saber si hay trabajo
consume sólo hasta el primer candidato; no arma otra lista completa. El claim
real conserva la colección completa para prioridad/FIFO y aging.

Sin candidato ni vencimientos pendientes, el tick no consulta catálogo. Se
conserva la barrera de intentos inciertos. Los vencimientos omitidos, incluso
Held, sí requieren una pasada de mantenimiento: el chequeo no cancela nada y
el claim ejecuta la transición durable original. Fechas futuras se posponen.
No se crea número, crédito de aging, asociación ni reserva en el chequeo.

El lock del scheduler del chequeo se libera antes de pedir catálogo. El claim
recalcula con reloj fresco y comprueba límites e identidades bajo el orden
catalog→store original. El resultado previo no autoriza ejecución ni congela
capacidad, usuario o catálogo. Un cambio concurrente puede posponer el trabajo
o hacerlo fallar antes del efecto. Cursores ya tenían este patrón y no cambian.
La salud de workers se comprueba y los joins fallidos siguen bloqueando.

La identidad de un perfil sin trabajo despachable se revisa al volver a admitir,
controlar, materializar o despachar. La prueba anterior de perfil reemplazado
se fortaleció: ahora incluye un job real pendiente de clase64 antes del cambio
de ID, para recorrer el camino positivo del chequeo y rechazar el claim sin
escribir ni adoptar el reemplazo. No se trata un resultado de chequeo viejo
como permiso. No se modifica metadata85, scheduler16, transporte1, C ABI o
policy2.6 ni se introducen reintentos automáticos de comandos.

Se reprodujo el defecto antes de modificar producto: dos tests fallaron porque
un tick vacío o con perfil lleno accedía al catálogo privado envenenado. Sólo
se envenena un RwLock de fixture mediante catch_unwind, sin tocar locks del host.
Los casos exigen que un candidato real sí encuentre el error antes de claim;
las pruebas de fuentes/UID usan el NSS actual existente y catálogo privado.

La preparación del presupuesto recuperó573976576bytes/tmp de27nativos BW ya
calificados y cinco bundles temporales extraídos en restauraciones terminadas.
Los32archivos coincidían por SHA/bytes/modos con sus comprimidos protegidos y
tenían leases exclusivos antes del primer unlink. Los clones conservan código,
objetos Git, refs/config e historia y fsck antes/después. Reusar su URL temporal
de fetch requiere reextraer history.bundle desde la base comprimida intacta.
No se retiró ninguna base/delta comprimida ni evidencia única.

Workspace requería otra medida: una variante antigua Cargo estática, con un
solo enlace y distinta del SDK actual, se guardó en tar.xz exacto, se restauró
y verificó y sólo entonces se retiraron original y duplicado recuperado con
leases exclusivos y locks Cargo.270708736bytes netos de workspace; el tar.xz
tiene29216376bytes y ocupa29216768en tmp. Ahorro neto/tmp544759808bytes tras esa
copia. Se conservan las otras estáticas antiguas, SDK27, fuentes, historia,
depfiles, fingerprints y evidencia. Los bits compilados históricos se recuperan
desde ese archivo opcional; no se presume compilación idéntica con fuentes
actuales.146comprimidos protegidos antes de los incrementos finales.

Reservas workspace256MiB/tmp512MiB intactas y presupuesto80/720 financiado antes
del código. Sin /proc denegado, cambios de permisos, señales ajenas ni limpieza
global. No GitHub/Andrex/producción/credenciales o accesos nuevos/gastos/merge/
tags/deploy/CI manual. No aceptación ISO, ARM64, kernel full, cgroups o multiUID.

El core final pasó con1252Rust/125Python, fmt, build offline, Clippy estricto y
terminal. Cinco unidades nuevas cubren dos regresiones de acceso al catálogo,
lectura sin aging/número, capacidad e incertidumbre, y calendario futuro/vencido/
Held sin mutación previa. El claim positivo con catálogo inválido y el perfil
reemplazado con job pendiente siguen fallando sin escritura/ejecución.

35checks nativos pasan con UID NSS existente, carrier *USRPRF privado y C/CL/DTAQ.
Se conservan límites AS/cantidad, hold/clear, reserva incierta y reconocimiento.
Los dos nuevos casos agregan24miembros en raíz descartable: scheduler vacío y
ventana fría con reserva incierta sin proceso. El primer caso mezcló mutaciones
con C activo; Cwait devolvió falloExit12, sin error RPC específico registrado,
y el siguiente job falló asociación por catálogo ocupado. Logs/estados se
conservan y no se afirma resolver esa contención real; se aisló el nuevo caso
sin ampliar timeouts ni reintentar efectos inciertos. Ningún fallo se atribuye
a cuota. Cuentas ajenas/crash físicos/full/ISO siguen sin aceptar.

PASS442checks/10regresiones:46selecciónFIRST/43proyecto/34módulosC/39CL/50COBOL/
44metadataJob/21policy/57MSGFpolicy/79dataarea/29usuarios. RC compuesto9.771sPASS:
307entradas core revalidadas y reutilizadas, Rustdocs y restantes smokes locales.
eBPF sin bpf-linker e instalación QEMU no ejecutados; soporte degradado.
La primera versión del core pasó antes del refinamiento al iterador perezoso;
el core final se reejecutó por ese cambio de Rust, no se suman ambos conteos.

El SDK27 se recuperó desde incremento ZIP más baseBH, con bytes/modos/SHA
verificados. El mismo35 pasó contra esa restauración en30.212s, sólo para
calificar respaldo, sin casos adicionales. La recuperación independiente de
fuentes y conservación de cadenas se documentan en los manifiestos del cierre.
