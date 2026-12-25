# D07DT — imports acíclicos en productores nativos propios

24/10/2026. R08/R09/F07. Primer bloque funcional del diseño técnico conservador:
productores Rust propios, ya compilados y enlazados con el host, se llaman entre
sí con un contexto tipado prestado, pins completos y presupuesto compartido.
No modifica políticas AUTL, permisos del host ni instala un servicio/runtime.

## Perfil explícito y asociación del código

El contenedor de datos conserva su framing L400SERVICE1. Un **descriptor2** usa
ABI `l400-service-borrowed-imports-v1` y contexto `borrowed-imports-v1` en todos
sus exports. El perfil1 contiene imports explícitos: alias local, referencia
LIB/SRVPGM, OBJID, digest de artefacto y Export completo (nombre/símbolo/versión,
tipos/modos/orden/retorno/contexto). Esa receta canónica forma parte del payload;
cambiar un import cambia la identidad del artefacto.32imports/productor,32KiB
de perfil; sin QTEMP, búsqueda, first-match, dependencias binarias externas o
credenciales en el plan. Los escalares/copy-out usan el contrato existente.

`imports::registry` asocia el descriptor/receta/payload con una tabla exacta de
funciones Rust ya enlazadas y una factory propia. El host afirma que revisó esa
asociación. El hash fija datos, **no prueba procedencia** ni permite ejecutar
bytes del catálogo. No se carga código dinámico ni de terceros. Es una frontera
Rust del mismo host/crate/toolchain, no C ABI ni compatibilidad binaria IBM/ILE.

Las rutas ordinarias `Registry::new`, `Binder::bind` e `invoke` permanecen para
descriptor1/context:none y rechazan el perfil prestado. Descriptor y contexto
deben coincidir: no se pasa un puntero extra a una entrada vieja ni se acepta un
perfil nuevo como leaf sin presupuesto. C/COBOL/RPG anteriores no cambian su ABI.

## Enlace y ownership

`Graph::link` recibe referencias prestadas a Binder, Owner autenticado existente,
Job y lock de catálogo. Comprueba pertenencia del job y recorre la clausura del
grafo completo antes de llamar una factory. Cada nodo debe tener registro propio
exacto, perfil prestado y pin vigente; cada import debe coincidir con un export
completo. Rechaza ciclos incluso entre exports del mismo proveedor, identidades
ambiguas entre referencias y más de8nodos (hasta256edges declarados).

Las instancias se construyen con el manager A3/E2 existente. No crea otra sesión
ni hereda permisos del padre: cada objeto/biblioteca se reautoriza con el mismo
Owner/NSS. Antes de revelar cada resultado/error normal de una factory se revisa también
la clausura completa del grafo, conservando efectos previos. La residencia es por job y versión; dos rutas a la misma hoja usan el
mismo estado. Otro job tiene otro estado. Construcción no es transaccional:
una carrera, capacidad o error posterior puede dejar instancias previas; el host
debe reclamarlas/cerrarlas explícitamente, sin replay o reversión implícita.

La función productora recibe `&mut S`, `&mut Arguments` y `&mut Context` con vidas
prestadas, sin globals/TLS, raw pointers, acceso mutable al grafo, reset de presupuesto
o adopción de identidad. Sólo puede resolver aliases declarados. No retiene el
dispatcher en S. Esto es un contrato de código propio cooperativo, no sandbox de
Rust unsafe/C ni demostración de seguridad para proveedores arbitrarios.

## Entrada, aceptación y concurrencia

Todo el root invoke conserva el lock compartido de catálogo. Cada llamada comprueba
pins/autoridades y estado de cierre de todos los nodos; invoke/accept del callee
conservan su guard exclusivo normal. El nuevo check_binding revisa tickets,
pertenencia, cierre e imagen sin bloquear el estado de un ancestro ya prestado;
no sustituye el guard exclusivo del callee o de su copy-out.

El productor conserva su préstamo mientras llama a otra instancia distinta.
No se liberan/reemplazan estados para simular reentrada. Además de rechazar DAG
cíclico, el stack de invocación impide volver a un nodo activo. Contención sigue
siendo Busy, sin esperas/reintentos. Grafo prestado por invocación/hilo; el manager
conserva las reglas existentes de exclusión y cierre.

La respuesta se valida íntegra y se mantiene en staging privado. Bajo accept del
callee se comprueba de nuevo todo el grafo y el presupuesto antes del callback
de aceptación infalible. No hay check fallible después de copiar una respuesta
aceptada. El root sólo publica bytes completos; capacidad insuficiente deja el
buffer externo intacto. El callback es código de confianza para copiar/aceptar;
no promete rollback de operaciones arbitrarias del callback.

También se revalida antes de revelar errores del proveedor. Revocar un objeto
retiene respuesta/diagnóstico, sin interrumpir instrucciones nativas ni deshacer
efectos del root, intermedios o hijos. Reemplazo observado invalida ese grafo y
ticket; restaurar los bytes/ID no lo revive. Se necesita lifecycle/relink explícito.

## Presupuesto compartido, no control físico

Limits permite1..1000000 unidades de trabajo,1..4096 llamadas y profundidad1..8.
Hay un Budget por root invoke, compartido por toda la pila y ramas; cada llamada
carga una unidad y una llamada, y los cuerpos propios cargan trabajo mediante
Context::work(unidades positivas). Una llamada posterior desde otra raíz recibe
su propio presupuesto: no es cuota global del job ni control físico del host.

Agotar trabajo/llamadas/profundidad o intentar un import no declarado deja el
presupuesto rechazado. Capturar ese error y devolver un éxito no publica salida.
No hay reset por nodo, reconexión, ampliación o refund de unidades. El ejemplo
nativo completo consume exactamente13unidades,5llamadas y3niveles; presupuestos
menores fallan con efectos previos conservados. Trabajo es **cooperativo**: no mide
CPU, interrumpe código no cooperativo ni cambia cgroups/RLIMIT del host. Factories
pertenecen al contrato de construcción previo, no al presupuesto del invoke.

## Evidencia y próximos códigos ausentes

Tres cuerpos Rust nativos propios (fuente incluida/revisada y compilada realmente)
ejecutan raíz→intermedio→hoja y raíz→la misma hoja. Verifican valores3/6, copias
formales, residencia compartida/separación entre jobs y cierre explícito; no son
mocks del resultado ni un intérprete del código. Negativos: pins/exports/ciclos/
registros ausentes antes de factories, presupuestos compartidos exactos y fallidos,
errores capturados, revocación tardía en éxito/error y constructor, reemplazo observado, contratos,
locks y capacidad sin salida parcial. Cambios de autoridad son sólo metadata de
fixtures privados con NSS existente, sin grants del host o credenciales nuevas.

PASS40 pruebas distintas (9nuevas +11binder anterior +20residencia A3/E2), Clippy
estricto con feature native-service-managed-image-tests y rustfmt. Esa feature
sólo se compila/linta en este gate; no se repiten ensayos de loaders instalados.
Check TUI PASS, registrado en el mismo recibo. Primer build falló por ruta de módulo de fixture,
corregida antes de las pruebas; no fue rechazo del servicio.

Faltan emisión/adaptadores C/COBOL/RPG de este perfil y su presupuesto/contexto
prestados; acceso a SQL/DDS y contextos instalados no se incorpora por inferencia.
No comandos/registro de configuración, linker general, artefactos externos,
Session/Worker/CALL instalados ni compatibilidad ABI IBM general.

Registro17 sigue siendo componente frío: sidecars y migración instalada pendientes.
F09/cinco archivos intactos y ensayo detenido; no se ejecuta ni reemplaza. AUTL,
cuotas/caducidad de recibos, Db2, pools físicos/PTF y host sin cambios. No aceptación
ISO/full/ARM64/musl/reinicio. Code for IBM i/TN5250 futuros; SLS/TIMI/LIC excluidos.

Reproducción conservada: el caso de constructor con error privado tras revocar
una dependencia falló antes del guard de clausura completa. El cambio revisa todos
los pins tanto en éxito como error antes de entregar el resultado de bind; el
fixture corregido verifica supresión del diagnóstico y estado previo retenido.
