# D07DY — imágenes y paquete nativo C del perfil prestado

25/10/2026. Bloque finito R08/R09/F07 después de
[D07DX](D07DX-mixed-borrowed-graph.md). Completa construcción y uso en proceso de
imágenes **C ABI2** propias con `borrowed-imports-v1`. No generaliza el loader a
código arbitrario ni presenta COBOL/RPG/Rust dinámicos del perfil como terminados.

## Construcción y transporte nativos

`compiler::service::borrowed::compile_c` captura fuente/descriptor/perfil y produce
un ELF relocatable del host. El contrato exige descriptor2, exports completos,
imports fijados y Plan de estado explícito. C11/PIC/freestanding/sin builtins y
warnings como errores; el header forzado declara la entrada de tres argumentos
y los callbacks init/dispose. El enlace parcial exige todas las definiciones.
Los includes y el workspace son responsabilidad del host de build de confianza;
no se ejecuta un programa resultante durante compilación.

`Package` usa `L400CBPKG1`: Artifact con descriptor completo, receta JSON canónica
version1 y módulo exacto. Fija productor, digest de fuente y módulo, perfil y
layout; rechaza versión/esquema/descriptor/ET_REL inconsistentes. El digest de
fuente corresponde al archivo capturado; no autentica includes ni toolchain.
El módulo fija los bytes resultantes y su procedencia sigue requiriendo revisión.

`build` genera wrappers ABI2 con el host prestado como tercer argumento y un
prefijo de estado `repr(C)` explícito. Nunca castea una entrada ABI1. Embebe el
Manifest exacto en `.l400.service` y exporta sólo init, dispose y wrappers del
contrato. Enlaza una imagen compartida C freestanding sin dependencias externas.
La validación ELF exige metadata/símbolos/origen/arquitectura del perfil;
rechaza NEEDED, init/fini/TLS, imports dinámicos, relocaciones y permisos W+X.
Es un subconjunto estructural local, no prueba de seguridad de código C.

`Bundle` usa `L400CBIMAGE1`: receipt canónico, paquete y ELF final exactos, total
<=16MiB. Decodifica y verifica framing, bounds, schema, package/module/image
hashes y Manifest sin cargar código. Los decoders del paquete/imagen anterior
rechazan este perfil. El paquete de grafo D07DX continúa siendo transporte de
registros; este Bundle añade construcción y transporte nativos por nodo C.

## Admisión, ejecución y cierre

`image::borrowed::Approval` sólo se construye mediante una afirmación unsafe del
host sobre fuente/includes y salida reales propios revisados. Un hash, receipt,
paquete, catálogo o nombre de productor no otorga aprobación. No hay búsqueda de
binarios, aprobación automática o adopción de identidad/contexto SQL.

Antes del mapping se verifica la correspondencia exacta paquete/receipt/imagen y
el carrier mixto completo, incluidos sus límites anidados. Sólo entonces el
mapper existente captura bytes en una carpeta privada controlada, carga la imagen
y comprueba cada símbolo con su dirección/origen exactos. Ese mapper se comparte
con C/COBOL/RPG anteriores, manteniendo su política de runtime y cierre.

`Image::registry` compone el adaptador C ABI2 tipado con `mixed::State`. El payload
fija receipt final y paquete; una imagen o Plan distinto cambia la versión del
estado. El grafo autentica la selección, OBJID/digest/export completo antes de
factories, y revalida A3 en entrada/aceptación. El presupuesto de imports y el
estado E2 siguen siendo únicos por job/versión. No hay reset, globals implícitos,
reentrada/ciclos ni presupuesto nuevo por imagen.

Se reutilizan allocation, init/dispose, leases activos, drain, quarantine y unload
explícitos. Cada entrada mantiene un lease mientras llama imports. No se puede
cerrar mientras existan instancias; después de retirarlas, el host extrae el
`Provider` tipado y llama `dispose`. Drop no ejecuta limpieza nativa. Init/dispose
fallidos conservan quarantine sin replay/rollback; no hay interrupción de código
nativo o aislamiento frente a productores arbitrarios.

## Evidencia y frontera restante

Dos fuentes C propias se compilan, empaquetan, enlazan y cargan realmente en
fixtures privados. Root importa POST dos veces en la otra imagen: resultados4/8,
contador2/4, estado separado en otro job y retiro/cierre de ambas. El recorrido
acepta6 unidades/3 llamadas/5 niveles; presupuestos menores, capacidad y error
nativo no copian salida y conservan los efectos medidos. El mismo leaf se construye
en carpetas frescas con Bundle idéntico para este fixture (no reproducibilidad
general de todo compilador/fuente).

Un root Rust propio verifica revocación/reemplazo después de las llamadas C:
la salida queda intacta y el job pasa a cierre. No se restaura autoridad para
reingresarlo; se inspeccionan sólo sus buffers propios retirados, con contadores
1/2, y se dispone explícitamente. Otros negativos cubren bytes/schema/bounds,
ABI anterior, aprobación distinta antes del mapping, imports externos,
initializers y errores init/dispose. Quarantine no se presenta como cierre limpio.

59 pruebas únicas PASS (9 nuevas/50 regresiones), con2 casos manuales ignorados
(un generador y abandono deliberado de runtime). Regresiones incluyen C anterior,
imágenes gestionadas COBOL/RPG y consumidores de directorio, binder, grafo y
C prestado. Clippy estricto expandido y formato PASS; recibo D07DY con comandos,
resultados, hashes y check TUI. No se ejecutó toda la batería del producto.

Falta código para imágenes/empaquetado **prestados COBOL/RPG/Rust** y comandos/
configuración del perfil; sus adaptadores estáticos siguen disponibles. Los
contextos SQL/DDS no se infieren de este host. Integración instalada y aceptación
siguen separadas. F09/cinco archivos, AUTL y registro17/sidecars intactos; sin
Worker/CALL instalado, nuevas credenciales, políticas del host o servicios.
Db2, pools físicos, ISO/full/ARM64/musl/reinicio/XML no quedan calificados. El aviso
libcob libxml212/runtime209 se conserva durante las regresiones gestionadas.
Code for IBM i/TN5250 futuros y SLS/TIMI/LIC excluidos mantienen su estado.
