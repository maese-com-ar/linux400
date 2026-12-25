# D07DW — productores COBOL con contexto prestado

25/10/2026 (inicio24/10). R08/R09/F07, continuación de
[D07DT](D07DT-borrowed-producer-imports.md),
[D07DU](D07DU-rpg-borrowed-imports.md) y
[D07DV](D07DV-c-borrowed-imports.md).
Generación y ejecución de módulos GnuCOBOL propios con imports acíclicos, estado
explícito por job/versión y el presupuesto/guardas A3/E2 existentes. Sin runtime
instalado, binarios arbitrarios o compatibilidad ABI IBM/ILE general.

## Entrada, frames y fuentes generadas

`FrameLayout::borrowed_sources` genera copybooks y shim C para un programa
**IS INITIAL** con tres argumentos BY REFERENCE: estado, frame completo y campo
POINTER del host prestado. El host acredita esa asociación con código propio ya
enlazado; el generador no inspecciona un binario para demostrar IS INITIAL. No
se castea la entrada o el host legado. La API anterior `sources` conserva sus
bytes para context:none y rechaza el perfil nuevo.

El frame del perfil usa L400COBSVC2, firma completa L400EXPORT1 y el record de
texto L400TXT1 existente. Se mantienen escalares, modos y orden exactos;
anchos individuales<=255 y frame<=65536. No se presenta como representación
packed/zoned de IBM. Los programas pueden usar COMP-3 internamente. Los headers
C del shim tienen un guard específico del tipo de host COBOL; no comparten guard
con un host C de otra representación. Los headers C anteriores no cambian.

`Import::cobol_borrowed_copybooks` genera un frame de trabajo, host POINTER,
alias explícito/longitudes y párrafo CALL estático al callback de frame. Alias e
inputs se copian a memoria privada antes de ejecutar. El callback sólo admite
la declaración exacta fijada en el perfil. Decodifica firma y tipos, invoca el
grafo y prepara el frame completo dentro de la aceptación del callee. No hay
escritura hasta validar toda la respuesta y codificación; un error deja intactos
todos los bytes del frame. No hay una copia tardía después de aceptar buffers C.
Los parámetros VALUE permanecen inmutables; copy-out/copy-in-out no son aliases
vivos al estado del caller.

`l400_service_cobol_borrowed_v1.h` define un host ABI2 explícito, distinto del
host C y del COBOL ABI1. Su contexto de stack y callbacks viven sólo durante
esa entrada síncrona en el hilo del runtime. Los campos BY REFERENCE de longitud
y unidades son BINARY-LONG/BINARY-DOUBLE UNSIGNED nativos y alineados. No se
retienen/forjan punteros ni se adopta identidad, SQL o credenciales. El contrato
unsafe exige spans válidos y código propio revisado; no es aislamiento de memoria
frente a código C/COBOL arbitrario.

## Runtime, residencia y presupuesto

El registro verifica exports, módulos y declaraciones de imports contra el
perfil completo antes de factories. El grafo mantiene pins LIB/nombre, OBJID,
digest y Export; no búsqueda ni ciclos. La receta fija estado inicial, mapa de
módulos, payload y perfil. Los hashes verifican integridad, no procedencia del
código. Sólo se registran shims/módulos propios enlazados explícitamente.

Cada instancia conserva NativeState y Lease del `Runtime` existente. Antes y
después de la entrada se valida el descriptor del estado y su record tipado,
incluso cuando el módulo devuelve error. Corrupción marca la instancia inutilizable;
no hay reset, replay o rollback automático. Reclamación/cierre son explícitos.
Otro job obtiene bytes iniciales propios. IS INITIAL reinicializa working-storage
local; el estado persistente del servicio reside sólo en el enlace explícito E2.

El `CallGuard` del runtime permanece activo durante el programa: permite módulos
distintos anidados, rechaza el módulo ya activo y respeta hilo/generación/cierre.
No hay init/tidy desde shims, callbacks o Drop. `Runtime::close` empieza drain y
conserva propiedad mientras haya módulos/leases; el host destruye instancias y
cierra explícitamente. Las reglas del runtime previo no se amplían.

El shim carga una unidad y abre/cierra su frame local; el copybook WORK permite
cargar trabajo cooperativo y el callback de import contabiliza el scope externo.
Todo comparte el Budget del root, junto a las llamadas de servicio. Capturar
status9 por agotamiento o alias no declarado no permite publicar éxito. El
límite no mide CPU ni instrumenta automáticamente COBOL arbitrario: el programa
propio debe cargar el trabajo de sus bucles/cuerpos. No cambia cgroups o el host.

A3/E2 revalida el grafo en entrada/aceptación, conserva exclusión por instancia y
retiene respuestas/errores privados tras revocación o reemplazo. No interrumpe
código nativo ni revierte efectos anteriores.

## Evidencia ejecutada y pendientes

Tres módulos propios (raíz, POST y READ) compilados con GnuCOBOL y shims C reales
se enlazan al test host. La raíz importa POST dos veces: suma exacta COMP-3
superior a2^53, resultados .05/.07, contador2/4 y local1 en cada llamada; otro
job inicia separado. El flujo completo usa11unidades/3llamadas/5niveles. Límites
menores dejan efectos previos verificables y salida externa intacta.

Negativos: frame/firma inválidos, VALUE alterado, error después de efectos,
capacidad, rechazo capturado, estado corrupto con rechazo posterior, pins/tablas,
autoridades y reemplazo observado. El consumidor COBOL compara el frame completo
antes/después de un CALL fallido. Se prueban guard de módulo, leases retenidos,
drain y cierre real de libcob;24 fuentes generadas son reproducibles byte a byte.
Regresiones de COBOL anterior, C, RPG y grafo verifican la frontera previa.

50 pruebas únicas PASS (10 nuevas/40 regresiones),4 generadores manuales
ignorados. Clippy estricto expandido, formato y check TUI PASS. El recibo D07DW
contiene comandos, resultados y hashes de los artefactos propios.
Se conserva el aviso conocido de libcob: compilado con libxml2.12 y runtime2.9.
No se cambian bibliotecas y **XML no queda calificado** por estas pruebas.

Código aún pendiente: asociación explícita de estado/productores C/RPG/COBOL para
un mismo grafo, empaquetado/comandos/configuración del perfil prestado y sus
contextos SQL/DDS. No se infiere integración multilenguaje general porque cada
adaptador aislado funcione. F09/cinco archivos, AUTL y registro17/sidecars intactos.
No Worker/CALL instalado, Db2, pools físicos, ISO/full/ARM64/musl/reinicio. Code for
IBM i/TN5250 futuros y SLS/TIMI/LIC excluidos conservan su estado.
