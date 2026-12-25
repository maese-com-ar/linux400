# D07EQ — conexiones reales de entrada y catálogo resource3

## Entrada conectada en código

El proveedor no queda detrás de cfg(test). Service::with_reviewed_own_services
recibe ReviewedServices con candidatos C propios revisados o Rust propio enlazado,
lo fija al root/namespace del servicio y lo comparte con las conexiones y el
Manager batch. No lee Approval desde un archivo, firma, hash ni flag de cliente.
Configurar candidatos tampoco los admite. El proveedor nuevo conserva epoch0
hasta la acción administrativa explícita con autoridades existentes.

El recorrido normal de código queda conectado así:

1. Service::run pasa el proveedor en Managers a serve_connection. Éste lo asocia
   a la Session autenticada y conserva un own_services::Job local al thread
   durante todo el ciclo de solicitudes.
2. La entrada execute_request_with_resources conserva el mismo wrapper de historia
   existente y llama execute_request_inner. Su rama CALL selecciona RSPGM3 antes
   del ELF legacy. No se agrega otro socket, endpoint o dispatcher sin historia.
3. own_services::select captura *PGM/RSPGM3 y autoridades con el lector de catálogo
   existente; Program fija OBJID/artefacto/export completo del servicio root.
   execute_call verifica comando CALL, contexto batch, Arc del catálogo y versión
   del programa antes de devolver salida. Datos corruptos/denegados no vuelven al
   camino ELF. Un ELF legacy sigue su camino original cuando el job no posee ya
   una residencia resource3.
4. Job::invoke comprueba el pin completo contra el candidato revisado, rechaza
   contexto DSPF sin transporte instalado y conecta Provisioner::start a la
   Registration y RunningJob del hook existente. El mismo Host, residencia,
   facade SQL, cursores, generación, salud y estado permanecen entre solicitudes.
   No se reconstruyen al regresar cada CALL. A3/E2 y epochs se conservan.
5. serve_connection cierra el contexto explícitamente al terminar el ciclo; el
   worker batch recibe el mismo proveedor y el Arc del catálogo, y su ejecución
   de comando conserva el contexto hasta el cierre explícito de ese job. Los
   snapshots de writers reciben proveedor=None, no residencia ni leases.

El holder local no es Send y no vive en globals/thread-local ni dentro de Session.
RunningJob presta Session sólo durante una entrada. Referencias, proveedor y
catálogo no se pueden sustituir silenciosamente durante la residencia. Un job
ya enlazado acepta sus CALL, inspección metadata DSPPGM/DSPSRVPGM y acciones de
admisión; rechaza las demás rutas SQL, contexto y publicación, que todavía no
comparten esa facade. Retorno/error no genera COMMIT/ROLLBACK ni replay. El cierre
sigue disponiendo estados antes de imágenes. Abandono/teardown incierto conserva
ancestría privada y marca inutilizable; Drop no ejecuta callbacks ni limpieza SQL.

Esta entrada es un adaptador local de aplicación a un export de servicio nativo,
con parámetros textuales tipados y Reply JSON del contrato existente. No convierte
un ET_REL en un ELF ejecutable ni declara un ABI general de programas IBM i. El
catálogo *PGM lleva atributo RSPGM3 explícito, separado del *PGM ELF anterior.
Los límites de work/calls/depth son cooperativos; no son enforcement físico de CPU.

## Identidad del proceso y límites de código nativo

Antes y después de cada invocación se consultan UID/GID reales, efectivos y
guardados, y los grupos suplementarios reales. Deben coincidir con el caller
existente. No hay setuid/setgid/initgroups ni adopción de otra identidad. Un
daemon con UID distinto no puede ejecutar esta entrada en proceso para el peer:
falla cerrado antes del mapping. No se transforma la ruta child/Worker en una
alternativa a esa negativa ni se cambian sus credenciales.

La coincidencia no es un sandbox: la revisión unsafe sigue obligada a comprobar
procedencia completa, fuentes/shims, toolchain, ABI/tipos, lifetimes/aliasing,
callbacks y budgets cooperativos, ausencia de unwinding C y uso de capacidades
ambientales del proceso. La firma/hash no prueba esto. La admisión administrativa
no fabrica ese Approval ni amplía autoridades del caller. El criterio IBM y sus
tres puertas se conservan en [D07EP](D07EP-own-service-admission.md); IBM no exige
universalmente firma o revisión humana. No se reintentan las referencias403.

## Publicación y provisión explícitas

srv400c resources catalog-image --input IMAGE --config CONFIG --output METADATA
emite para C el carrier SRVRES3 canónico, inspeccionando la imagen sin mapearla.
La salida es un archivo nuevo; no modifica xattrs, no cataloga, admite o ejecuta.
No sobreescribe un destino y no publica salida si la expectativa es incompatible.

La ruta existente CRTSRVPGM FROMFILE reconoce *FILE/SRVRES3 y publica los bytes
como *SRVPGM/SRVRES3 sin reemplazo. Reutiliza lector/fingerprint, autoridades de
fuente y CHANGE/Add de biblioteca, comando compilado, rechazo de nombres de datos
ocupados y create_catalog_payload. La metadata puede publicarse antes de revisión:
por sí sola no admite un solo byte ejecutable. El ingreso de ese *FILE al catálogo
continúa bajo la provisión de archivos autorizada del host; la CLI no abre un
acceso nuevo de escritura al root privado.

DSPSRVPGM muestra lenguaje, exports, OBJID y hashes del nuevo formato. L400BNDSRV
mantiene *CHECK y añade, únicamente para SRVRES3:

- ACTION(*ADMIT) / ACTION(*REVOKE): CONTRACT exacto, candidato revisado configurado,
  Session fresca, lectura de biblioteca y autoridades existentes ALL/Admin del
  objeto; epoch del proveedor, sin persistencia/restauración automática de trust.
- ACTION(*PGM) PGM(LIB/NAME) EXPORT(NAME): crea metadata RSPGM3 nueva, fijando el
  servicio actual y contrato completo. Exige también el comando CRTPGM y
  CHANGE/Add de biblioteca destino. Crear la entrada no admite ni ejecuta código.

DSPPGM DETAIL(*BINDING) reconoce RSPGM3 y muestra ese pin estático/budget, sin adoptar
el estado ni buscar proveedores. Conserva la autoridad ALL previa de esa consulta.
Los lectores/directorios ABI2 rechazan SRVRES3 como paquete ABI2: no cambia su ABI.
Se actualiza contenido de metadata de CRTSRVPGM/L400BNDSRV, conservando schema101:
la estructura de schema no cambió. Sus definiciones instaladas deberán revisarse
con el mecanismo existente; no hay bootstrap/reparación automática en esta tanda.
No se invalida globalmente el catálogo de comandos por otro número de schema.

El suministro de revisión es una API tipada del embedding de confianza:
ReviewedService::c recibe Approval opaco, bundle y configuración exactos;
ReviewedServices::new agrupa esos candidatos y Service::with_reviewed_own_services
los conecta a la entrada real. El binario genérico l400-runtime no tiene un flag
"trusted" ni convierte un archivo de configuración en aprobación. Sigue faltando
integrar el conjunto específico de revisiones propias en un host de despliegue
confiable; sin él las entradas RSPGM3 fallan cerradas. Esto es un insumo de código
revisado del host, no una credencial a crear ni una elección de diseño al usuario.

## Evidencia y trabajo restante

52 casos distintos PASS:14 de admisión/entrada,24 del host,10 de imports ABI2 y4
de CLI. Nueve son nuevos. Clippy estricto (lib, srv400c, l400-runtime y tests) y
compilación TUI PASS; formato limitado a lo propio, sin aprobar formato global.
No se suman repeticiones como casos nuevos.

Pruebas aisladas usan las funciones reales de selección, codec, proveedor, acción
administrativa y contexto local, con C propio compilado/cargado y dependencia
Rust enlazada. Dos invocaciones conservan contador1→2 y un STATUS único; otro job
comienza1. Pins/firmas/catálogo incompatibles fallan sin SQL/factories. No se cambia
la identidad Unix del test: los negativos mutan únicamente metadata sintética.
La CLI produce metadata desde una imagen C propia, sin cargarla. Las funciones
serve_connection, execute_request, worker, call::execute y publicación journaled
se compilan/revisan, pero no se invocan en los tests seleccionados.

**Código conectado:** proveedor tipado → servicio/conexión y worker → rama CALL
real → selección RSPGM3 → contexto persistente por job → provisión revisada/hook,
y rutas de publicación/admisión/consulta del catálogo. No sólo un helper de tests.

**Código pendiente:** suministro del conjunto específico revisado en el embedding
del host; provisión managed RPG/COBOL con sus aprobaciones de runtime residentes,
y en COBOL generación/thread/Runtime/Lease y cierre coordinado de libcob. No se
reutiliza la aprobación C por compartir un loader. catálogo/CLI de C no acredita
esa provisión managed. Falta también el transporte terminal autenticado al
Exchange/DSPF1, que causa rechazo explícito de programas con requisito display.
Las demás rutas de SQL/metadata mutante mientras hay residencia siguen rechazadas
hasta integrarse con la misma facade. La migración/admisión instalada y pruebas
multiusuario quedan separadas; no se fabrican políticas o accesos nuevos.

**NOT_RUN:** activar el proveedor o bootstrap de comandos instalado, publicación
journaled instalada, serve_connection/worker/Worker/CALL instalados, motor real o
Db2, espera humana/DSPF instalado, F09/historia/recuperación/equivalentes, ISO/full/
ARM64/musl/XML. No firmas/términos/SDK de Db2 ni cambios de host. SLS/TIMI excluidos;
Code for IBM i y TN5250 siguen funcionalidades futuras.
