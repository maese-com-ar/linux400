# D07EP — admisión explícita de servicios propios ABI3

## Tres puertas distintas

Creación del objeto, admisión administrativa y ejecución son operaciones
separadas. El primer alcance nativo admite sólo servicios propios revisados:
C ABI3 con el Approval técnico opaco existente, y Rust propio ya enlazado por
el host. Candidate no se deserializa ni descubre código del catálogo. La revisión
no se obtiene de un hash, firma, flag de cliente, nombre de fixture ni resultado
de compilación. Los adaptadores RPG/COBOL existentes no se incorporan por
inferencia a este proveedor: extender esa provisión sigue pendiente.

Provisioner toma candidatos inmutables revisados y fija namespace, referencia,
OBJID, artefacto completo, descriptor, ABI/perfil, dependencias y recursos.
La representación de un carrier se calcula sin mapear código. Cada candidato
empieza sin admitir; una observación AdmissionObservation describe una operación,
no es una credencial ni permite reconstruir su aprobación. Un proveedor nuevo
vuelve a ese estado, también tras reinicio: no hay almacén persistente de
admisiones ni restauración automática de confianza.

admit/revoke requieren Session autenticada vigente y las autoridades existentes:
USE/Read de biblioteca y ALL/Admin del objeto exacto. No agregan un rol, usuario,
credencial, autoridad adoptada ni privilegio Linux. El lock compartido coordina
la lectura del catálogo; la admisión sólo cambia un epoch atómico del proveedor.
Se revalida identidad y versión antes de esa transición. Revocar es explícito;
readmitir cambia el epoch y no revive referencias capturadas anteriormente.
El agotamiento del contador queda deshabilitado, sin wrap ni ABA.

El candidato y su administrador no dan USE/Execute al caller. Cada ejecución
conserva su propia Session, identidad/job, permisos y A3/E2. Un administrador
puede tener también derechos de creación o ejecución, pero son comprobaciones
distintas, no una transferencia de identidad al programa.

## Provisión y selección conectadas al hook

Session::with_selected_own_services resuelve el grafo completo de candidatos
admitidos antes de mapear imágenes o solicitar SQL. Exige pins, contratos de
exports, OBJID y bytes reales del catálogo, namespace y autoridad actual de cada
nodo; hasta ocho servicios, sin ciclos ni dependencias implícitas. Si Session ya
posee writer_catalog, se exige el mismo Arc. Las dependencias ausentes o sin
admitir no se sustituyen por datos del cliente ni por otro loader.

Una referencia desconocida devuelve Legacy sin ejecutar el cuerpo. Una referencia
conocida pero no admitida/incompatible/denegada devuelve error y jamás hace
fallback. Esta selección es una API del host existente, no un nuevo endpoint o
dispatcher. Tras resolver, el proveedor construye Registration viva exacta y la
entrega a with_resource_host_guarded. Un guard de epochs se comprueba antes de
preparar el host y en los puntos de entrada/aceptación del grafo existente,
incluido antes del copy-out. Si hubo revocación y posterior readmisión, el guard
anterior sigue inválido. Los permisos del objeto también se siguen revalidando.

La revisión unsafe exige además lifetimes y aliasing correctos, tipos y límites
exactos, callbacks cooperativos, ausencia de unwinding a través de C, reglas de
concurrencia/lifecycle y procedencia del toolchain/símbolos/código completo.
Un administrador no certifica automáticamente esas obligaciones. Código nativo
corre con los privilegios del proceso: la admisión no constituye un sandbox ni
interrumpe instrucciones ya en vuelo. Una revocación impide nuevas entradas y
aceptación de salida al próximo límite comprobado; no revierte efectos previos,
no promete compensación, recuperación o replay.

La residencia sigue privada por job/versión. Los estados se disponen antes de
cerrar sus imágenes. Fallos de provisión retiran explícitamente los registros ya
creados; errores/teardown incierto conservan el staging privado. No hay callbacks,
COMMIT/ROLLBACK, espera o replay de limpieza desde Drop. ABI2 no cambia.

## Referencia IBM y decisiones locales

El criterio IBM separa autoridad de creación, admisión/restore y ejecución. Una
firma acredita procedencia/integridad; no demuestra comportamiento ni seguridad
de memoria. IBM no impone universalmente firma o revisión humana: por ejemplo,
QVFYOBJRST=3 permite objetos no firmados y =5 exige firma confiable. Nuestra
primera admisión de servicios propios revisados es un límite local explícito,
no una afirmación de equivalencia general con IBM i.

Referencias oficiales aportadas/verificadas en la coordinación del proyecto:

- [CRTSRVPGM](https://www.ibm.com/docs/ssw_ibm_i_74/cl/crtsrvpgm.htm?lang=en): autoridad de creación y objeto de servicio.
- [Program](https://www.ibm.com/docs/en/i/7.5.0?topic=commands-program): ejecución y autoridades del programa.
- [Digital signatures](https://www.ibm.com/docs/en/i/7.6.0?topic=exposures-using-digital-signatures-protect-software-integrity): procedencia/integridad y verificación al restore.

El lector web de este entorno devolvió HTTP403 al abrir esas tres referencias
en esta tanda. No se reintentaron ni se atribuyen citas nuevas al contenido no
recuperado. Las conclusiones anteriores conservan la evidencia IBM comunicada
por la coordinación; no fundamentan semántica IBM adicional inventada.

## Evidencia y frontera de producto

40 casos distintos PASS:6 nuevos de admisión,24 del host/lifecycle y10 de imports
ABI2. Clippy estricto con feature C y compilación TUI PASS; formato focalizado.
No se suman repeticiones como casos nuevos.

Los fixtures llaman el proveedor, el hook y la imagen C real compilada desde
fixture.c propio revisado y su shim del proyecto, con dependencia Rust enlazada.
SQL usa un JobSession sintético finito; no motor ni datos del usuario. Los casos
comprueban no admisión implícita, ALL/Admin separado de USE, dependencias,
OBJID/bytes sustituidos, revocación/readmisión y revocación durante SQL sin salida
parcial ni repetición. Las dos Sessions de autoridad usan el UID actual permitido
con jobs distintos y se retiran derechos Admin antes de ejecutar; esto no acredita
un despliegue multi-UID. Sin afirmar ejecución nueva RPG/COBOL por tener ABI C.

**Conectado en código:** candidato revisado → admisión administrativa → resolución
y provisión exactas → Registration viva → selección del hook → lifecycle del
host. No se fabrica Approval desde metadata. El proveedor no es todavía una
herramienta administrativa instalada.

**Código/configuración instalada pendiente:** origen de revisiones técnicas del
host real y comandos/provisión administrativa; mantener el proveedor en ese host
y seleccionar esta API desde su entrada de aplicación/job; publicación de objetos
resource3 y enlace del programa al contexto; transporte terminal autenticado al
Exchange/DSPF1. serve_connection/Worker/CALL conservan su ruta anterior. La API
de selección está implementada y probada en proceso, pero esa llamada instalada
no se agregó ni se activa aquí. No se crea un dispatcher equivalente a F09.

**NOT_RUN:** provisión/seguridad/registro/runtime instalados, JobSession/motor real,
Worker/CALL, espera humana, historial/recuperación/F09/equivalentes, Db2 real,
ISO/full/ARM64/musl/XML. No instalaciones, credenciales ni cambios de host.
Db2 sigue objetivo pendiente; SLS/TIMI excluidos y Code for IBM i/TN5250 futuros.
