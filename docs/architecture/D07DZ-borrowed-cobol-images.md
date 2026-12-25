# D07DZ — imágenes nativas COBOL con contexto prestado

25/10/2026. Continuación de [D07DY](D07DY-borrowed-c-images.md) y del contrato
prestado [D07DW](D07DW-cobol-borrowed-imports.md). Bloque finito de construcción,
paquete y consumo de imágenes GnuCOBOL propias en proceso; sin Worker/CALL o
integración instalada, binarios arbitrarios ni compatibilidad IBM/ILE general.

## Construcción explícita y artefactos

`compiler::service::borrowed::cobol` exige descriptor2, perfil prestado completo,
DDS/formato/valores iniciales de estado y tablas ordenadas export→prefix→módulo e
import→prefix. Valida firmas y frames existentes, alias, módulos/prefixes únicos
y colisiones de nombres de archivos generados. Reutiliza `FrameLayout` y
`StateLayout`; no inventa un layout de estado o representación packed externa.

Captura fuente/plan y genera copybooks de estado/export/import y shims ABI2.
Compila con GnuCOBOL/C existentes, PIC y warnings como errores, en directorios
frescos propios. El enlace parcial exige todos los módulos y exports. El host
revisa que los programas propios sean IS INITIAL y respeten estado/host prestados;
no se deduce esa propiedad analizando cualquier objeto ni se ejecuta el módulo
durante compilación. El digest de fuente cubre el archivo capturado; includes,
compilador y procedencia requieren revisión, no los autentica un hash.

El paquete `L400COBBPKG1` contiene descriptor, receta JSON canónica version1,
plan completo y objeto ELF del host con digests de fuente/módulo. El Bundle
`L400COBBIMAGE1` reúne paquete, receipt e imagen final, total<=16MiB. Sus decoders
rechazan bounds, versiones, schema, digests o perfiles inconsistentes sin cargar
código. Los decoders C prestado y anterior no aceptan este formato.

El build de imagen genera init/dispose del record inicial, wrappers de tres
argumentos y un puente C local para WORK/CALL BY REFERENCE. Ese puente usa el
host **COBOL ABI2** explícito: no castea C ABI2 o ABI1, no busca callbacks por nombre
en el proceso y no conserva punteros. El host Rust existente valida el frame
completo y acepta sus copias una sola vez bajo el guard A3. Los helpers quedan
locales a la imagen; las dependencias dinámicas son las del runtime aprobado.

La metadata exacta `.l400.service` fija descriptor/perfil, paquete, módulo,
layout y requisitos dinámicos. Dos pasadas de enlace fijan la lista real de
imports/NEEDED/weak y exigen que no cambie al incluir metadata. Se comparte la
inspección gestionada existente: sólo su inicializador GnuCOBOL conocido,
relocaciones y exports admitidos, sin paths de búsqueda, TLS COBOL, IFUNC o
permisos W+X. No es verificación de seguridad de código nativo arbitrario.

## Runtime, estado y cierre

La aprobación unsafe corresponde a fuentes/shims y salida reales propios
revisados. Además se exige aprobación del cierre de módulos **ya residentes** y
un `Runtime`/Core libcob existente con ops verificadas; no hay carga implícita de
SDK/bibliotecas, init/tidy desde wrappers ni adopción de identidad/SQL.

El registro fija receipt, digest del cierre de runtime y generación Core, además
del paquete/receta de estado/módulos. Un nuevo scope produce otra versión de
artefacto aunque el ELF coincida. Carrier, pins y límites anidados se validan
antes del mapping; origen y dirección de símbolos se verifican y se revalida el
runtime después. No se obtiene autoridad de un receipt o de un nombre de productor.

Cada instancia E2 posee allocation y Lease del Core existente. La entrada conserva
lease activo de imagen y guard de módulo durante todo el programa/imports. Valida
el record antes/después incluso al devolver error. La lectura usa la allocation
propia y comprueba el prefijo data/length antes de crear una slice, sin confiar en
un puntero/longitud nativos modificados. Corrupción pone la imagen en quarantine;
no hay reset, replay, rollback ni limpieza extranjera en Drop.

WORK/CALL, scopes locales y grafo comparten presupuesto cooperativo; no es límite
de CPU ni interrupción nativa. A3/E2 y pins LIB/nombre/OBJID/digest/export siguen
en binder/manager. Una revocación o reemplazo retiene salida y error privados y
lleva el job a cierre; no se restaura autoridad para volver a entrar.

Tras retirar los estados el host dispone cada `Provider` explícitamente. Drain
rechaza entradas nuevas y espera instancias/llamadas; el Runtime conserva propiedad
mientras haya leases. El cierre de la imagen es **lógico**: `RTLD_NODELETE` mantiene
su código residente hasta terminar el proceso, como el perfil gestionado anterior.
No se promete unload físico, reversión o reutilización segura de una instancia
corrupta. Los errores locales no se presentan como equivalencias CPF nuevas.

## Evidencia y límites

Fixtures reutilizan los programas propios prestados ROOT/POST/READ y generan sus
bindings con el compilador nuevo. Dos imágenes reales ejecutan el grafo: suma
COMP-3 exacta superior a2^53 (.05/.07), contadores2/4, locales1 por entrada y otro
job con estado inicial separado. Recorrido completo:11unidades/3llamadas/5niveles.
Los límites menores, alias/frame inválidos, VALUE alterado, error después de
actualizar estado y capacidad insuficiente conservan efectos y no copian salida
ni frame parcialmente. No se ejecutó un motor SQL o contexto DDS.

Un módulo ya activo impide la entrada anidada antes del cuerpo; los guards/leases
se liberan al fallar. Un driver Rust propio prueba revocación/reemplazo después
del trabajo COBOL; sólo se inspeccionan records retirados y sus efectos1/2. Se
validan generación de runtime, aprobación incompleta/diferente antes de mapping,
cierre/drain y no init del host durante build. La corrupción deliberada del record
se comprueba en un test aislado que sale normalmente: quarantine conserva el lease
y evita tidy/dispose/replay. No hay señales, terminación forzada, recuperación de
historial o ensayo F09.

78 pruebas únicas PASS (9 nuevas/69 regresiones), incluyendo el caso de
quarantine ejecutado aparte;3 casos manuales no ejecutados. Regresiones de imágenes
C prestadas, C/COBOL/RPG anteriores, consumidores de directorio, productores
prestados C/COBOL, binder y grafo. Clippy estricto expandido, formato y check TUI PASS;
comandos, resultados y hashes en el recibo D07DZ. No batería completa
del producto ni aceptación instalada.

Faltan imágenes/empaquetado **prestados RPG/Rust**, comandos/configuración y
contratos explícitos de contextos SQL/DDS. Los adaptadores estáticos y las
imágenes gestionadas anteriores siguen siendo componentes separados.
F09/cinco archivos, AUTL y registro17/sidecars intactos. No aceptación instalada,
Db2, pools físicos, ISO/full/ARM64/musl/reinicio/XML. Se conserva el aviso conocido
libxml212/runtime209 sin cambiar bibliotecas. Code for IBM i/TN5250 futuros y
SLS/TIMI/LIC excluidos mantienen su estado. Desarrollo local; GitHub no se reintentó
sin acceso renovado después del401 registrado en D07DY.
