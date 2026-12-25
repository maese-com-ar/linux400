# D13E — inventario readonly de archives PTF de staging

24/10/2026. Cierra un faltante original R14/F09–F13 independiente del ensayo F09
excluido: el creador/verificador D13A/B produce archives, pero la biblioteca y
pantalla de pendientes sólo leían directorios legacy y omitían esos archives.
No es firma, inventario instalado, aplicación ni recuperación de mantenimiento.

## Recorrido implementado

`l400-ptf-create` comparte ahora una biblioteca de formato y verificación readonly.
Se reutilizan los mismos validadores de opciones, manifest canónico, headers,
inventario SHA256, límites y CRC de D13B. Se conservan las versiones tar/flate2 ya
fijadas en el workspace; no se instala ni descarga software. El escritor queda
en el binario separado, con su ruta de publicación existente sin cambios.
La biblioteca no importa ni ejecuta esa publicación ni accede a /proc.

`ptf::inventory::inspect(root)` abre un directorio explícito sin seguir su symlink,
limita el listado a128 entradas y el presupuesto comprimido a2×MAX_ARCHIVE.
Selecciona .tar.gz/.tgz y verifica cada archive entero antes de devolver sus
metadatos y digest. Ordena por ruta para una presentación estable. Conserva
nombre, origen, destino y fecha exactos del manifest; no fabrica SemVer, fechas o
versión instalada. Un ID puede aparecer en archives distintos: no se decide
aplicación por nombre ni se oculta esa ambigüedad.

El resultado separa archives de staging con integridad comprobada de entradas
rechazadas con su motivo. CRC/hash, estructura/tipo, links y datos adicionales
inválidos no se presentan como paquetes válidos. Los directorios legacy se
muestran rechazados porque no acreditan el inventario canónico, sin borrarlos ni
reinterpretar su TOML como prueba suficiente. Otros nombres de cache se omiten,
pero cuentan para el límite de listado. Cache ausente es un resultado vacío;
errores de acceso, límites o cambio de namespace no devuelven una lista parcial.
La captura comprueba estabilidad de archivo/directorio; no promete una transacción
sobre un cache con escritores hostiles del mismo UID.

`list_pending_ptfs` delega en este inspector y rechaza un cache con entradas
rechazadas, en lugar de omitirlas silenciosamente. La pantalla consume el reporte
completo para mostrar UNSIGNED o REJECTED y el motivo, con ancho de campos acotado.
No deduce APPLIED/ROLLED BACK por coincidencias de texto de un log ni muestra un
usuario QSECOFR inventado. F6/F7/Enter informan que mantenimiento no está disponible;
no abren confirmación ni lanzan l400/APYPTF. Las barreras D13C de biblioteca siguen
intactas aun con CONFIRM y con integridad/plan de versiones válidos.

Un archive correcto es **staging sin firma**. Su digest no acredita origen, autor,
trust roots, revocación, modos autorizados o permiso para instalar. Payloads y
mappings se inspeccionan como datos: no se extrae, ejecuta, instala o aplica nada.
El servidor/distribución PTF y el inventario instalado continúan sin calificar.

## Pruebas dirigidas

Los fixtures construyen archives canónicos en memoria con tar/flate2, sin invocar
el writer, su ruta /proc, extracción o scripts. El circuito positivo conserva
metadatos reales y alimenta dos edges A→B→C al plan lógico D13D; APYPTF/rollback/
check siguen rechazados y ningún destino del manifest aparece en el filesystem.
Negativos: CRC/trailing bytes, symlinks/hardlinks, directorios legacy, cache
inseguro/ausente, límites de entradas y bytes, sin resultados parciales.

Los tests del verificador compartido sólo ejecutan opciones/parser/header/longname
readonly. Los tests del writer que usan /proc **no se ejecutan**. Se compila y
revisa su binario para conservar su interfaz, sin lanzarlo. La TUI se prueba con
TestBackend y reportes en proceso, sin terminal instalada ni lectura del cache
real del host. Verifica estados explícitos, controles de ancho y que teclas de
mantenimiento sólo devuelvan indisponibilidad.

El primer build encontró un import faltante de MetadataExt al mover el helper de
stat; se corrigió antes de las pruebas. Los logs conservan ese fallo inicial y
los resultados posteriores. Ningún error anterior se atribuye a cuotas actuales.

## Frontera de imports de productores revisada

D07DS cerró imports del consumidor, pero `NativeService::invoke` recibe sólo
firma, inputs y límites; `Entry<S>` sólo estado/argumentos. Los exports y paquetes
actuales declaran `context: none` y no transportan una tabla de imports prestada
al productor. Los frames C/COBOL/RPG no tienen un contrato común para esa capacidad.
No se introduce un void*, TLS global ni otro dispatcher instalado por inferencia.

Para ese próximo desarrollo faltan definición y versionado del perfil de contexto
prestado, imports completos capturados con el productor, ámbito de Owner/job,
propagación de errores/aceptación y presupuestos/reentrada anidados. A3/E2 ya están
aprobados; no se reabre esa elección. No es una denegación nueva ni se atribuye
a F09 toda esa ingeniería: su ABI de contexto aún no está definida/implementada.
El incremento presente avanza el circuito PTF independiente con formato existente.

F09 y sus cinco archivos permanecen intactos. Sin Worker/CALL instalado, claves,
credenciales, cambios de seguridad, servicios, Db2 o pools físicos. ISO/full,
ARM64/musl y mantenimiento firmado requieren aceptación separada. Code for IBM i/
TN5250 siguen diferidos y SLS/TIMI/LIC no se declaran implementados.

Cierre local: **27 pruebas únicas PASS** (20 core PTF,5 verificador compartido,
2 del modelo/render TUI;7 nuevas y20 regresiones). Clippy estricto core --lib
--tests, biblioteca/binario del creador y TUI --lib, más formato, PASS. No se
cuentan compilaciones como ejecución del writer o calificación instalada.
