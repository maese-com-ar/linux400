# D07ES — embedding revisado y provisión residente C/RPG/COBOL

## Unión ausente y recorrido de producción

D07ER ya conectaba la entrada de aplicación, canal DSPF y Session SQL. Existían
loaders y Registration nativos para los tres lenguajes, pero Candidate sólo
provisionaba C/Rust. No existía un dueño local del runtime libcob en la entrada.
Este bloque añade esos productores de Registration y el dueño del embedding;
no crea otro dispatcher ni sustituye el wrapper de solicitudes/historia.

`ReviewedService::rpg` recibe Approval RPG, aprobación separada de módulos runtime
ya residentes, bundle y configuración exactos. `ReviewedService::cobol` exige sus
aprobaciones propias y el Runtime vivo del host. Ambos calculan metadata canónica
sin mapear o llamar un programa y la vuelven a cotejar con el mixed_registry
real al provisionar. La creación de un candidato no admite ni ejecuta código.
No se reutiliza Approval C, no se convierten hashes/recibos/configuración en trust
y no se cargan dependencias binarias arbitrarias.

`Service::with_reviewed_embedding` recibe un factory de **código del host de
confianza**, Send/Sync, que construye `ScopedReviews` en el hilo actual. Su
resultado es deliberadamente !Send por el Runtime; no se almacena en Session,
Managers, globals o thread-locals. La configuración y Managers conservan sólo
el factory. La conexión autenticada y el job batch existentes lo transmiten a
Session y el `own_services::Job` real lo materializa perezosamente:

- CALL sólo después de seleccionar una entrada RSPGM3 real y pasar las puertas
  existentes de comando/objeto/contexto. El ELF legacy no inicia el factory.
- ADMIT/REVOKE sólo después de preflight de catálogo, comando compilado y derechos
  ALL/Admin del objeto existentes; el handler normal los revalida después.
- El mismo Job conserva proveedor, residencia, Session SQL y dueño de libcob
  durante sus solicitudes. Writers/snapshots no heredan factory ni residencias.
- Los fallos del factory cierran ese Job para impedir recreación/repetición.
  No se reinicia el runtime después de incertidumbre ni se adopta uno externo.

El factory no recibe parámetros del cliente ni puede generarse de JSON/flags.
Debe suministrar candidatos con revisiones técnicas opacas existentes. El binario
genérico l400-runtime sigue sin presets o flags que fabriquen Approval. El set
concreto de builds elegido para un despliegue sigue siendo código/insumo revisado
del embedding; las recetas propias de C/RPG/COBOL de este cierre se ejecutan bajo
fixture y no se convierten automáticamente en una configuración instalada.

## Creación, admisión y ejecución

Se conserva la referencia IBM i y la separación de puertas documentadas en
[D07EP](D07EP-own-service-admission.md) y [D07ED](D07ED-borrowed-caller-resources.md).
Configurar/crear no admite, firma/hash no acredita seguridad de memoria y una
admisión no concede USE ni adopted authority. A3/E2, ABI2 y el perfil3 permanecen.

Para scopes de un mismo embedding, SharedAdmissions retiene exclusivamente
los epochs de admisión explícita. Se comparten sólo si root/namespace, referencia,
OBJID y digest del artefacto completo revisado coinciden. No guarda código vivo,
Runtime, Approval o credenciales. Revocar en un scope invalida los otros; cambios
de identidad/versión no heredan admisión. El candidato de cada scope debe haber
pasado su revisión técnica independientemente. Cambiar el set no readmite trust.

El embedding conserva además una referencia Weak al proveedor actual para las
operaciones administrativas: después de las puertas de comando y ALL/Admin,
presta sólo ese proveedor revisado a la ejecución del handler y restaura Session
al terminar. No presta estado de aplicación, SQL ni dueño de libcob. Así un
administrador en otro job admite/revoca sin crear otro runtime ni adoptar el
job ejecutante. No es una entrada alternativa de ejecución; CALL necesita su
scope propio y el loader sigue rechazando hilo/generación incompatibles.

La publicación y lectura usan los formatos SRVRES3/RSPGM3 y autoridades ya
existentes. No se ejecutó publicación journaled. Las pruebas materializan esos
objetos exclusivamente en catálogo sintético privado, luego usan la selección,
comparación de pins, admisión y lifecycle reales del producto.

## libcob, ownership y NODELETE

El embedding debe coordinar **todos** los usuarios de libcob mediante el Runtime
existente y aportar sus ops del mismo libcob revisado. Candidate fija Core,
generación y runtime/module digest; retener Arc no transfiere el hilo propietario.
El gate Core::image_ready comprueba hilo, generación y fase antes de mapear.
Un candidato no puede adoptar otra generación ni un runtime ya inicializado fuera
del scope. Un Runtime prestado sin dueño retenido se rechaza al configurar.

El cierre normal es explícito: estados y leases → imágenes → Runtime.close/tidy.
El dueño se mueve junto a Retained si el host conserva un drain pendiente; el
único finish_pending permitido sigue siendo el cierre Busy conocido del contrato,
sin repetir callbacks ya intentados. Abandono/teardown incierto se conserva o
cuarentena, nunca tidy/callbacks desde Drop ni recuperación implícita.

IS INITIAL exige estado caller-owned tipado, sin globals mutables no rastreados,
retención de punteros, reentrada del mismo módulo o unwinding por C ABI. Cada
entrada revalida layouts y capacidades. Los leases impiden tidy con instancias
vivas. Código y dependencias managed permanecen NODELETE hasta salida normal del
proceso: cierre lógico no significa dlclose, descarga física ni liberación de
cachés del SO. RPG conserva estado en su imagen; COBOL utiliza records y leases
propios. Compartir el bridge C no acredita equivalencia de esos ownerships.

Se conserva un solo dueño libcob vivo por proceso, mismo hilo; otra inicialización
falla Busy sin espera/adopción. No se implementa aquí un scheduler concurrente de
libcob. La metadata COBOL ya incluye generación: un nuevo Runtime no hereda el
artefacto/admisión anterior. Los cambios requieren la publicación/admisión
explícita correspondiente; no hay reescritura automática de objetos o pins.
Esto es un contrato local acotado, no compatibilidad ABI/ILE/activation groups IBM
general ni aceptación multiusuario instalada.

## Evidencia y límite

Se ejecutan fuentes C propias, RPG-FREE1 propio por el frontend real y COBOL
IS INITIAL propio por GnuCOBOL existente; objetos e imágenes propios, carga y
llamadas reales mediante Candidate/Provisioner/Registration/Job. El import SQL
es Rust propio, Session/driver reales con Port/backend explícitamente sintéticos.
No motor real ni resultado de lenguaje sustituido por un mock.

Los recorridos prueban configuración perezosa, selección del programa catalogado,
rechazo antes de admitir, retiro de Admin antes de ejecutar, dos invocaciones y
estado nativo COUNT=2 en RPG/COBOL, un solo STATUS SQL, cierre ordenado y rechazo
del Job acabado. Verifican también epochs compartidos/revocación entre jobs,
factory fallido sin repetición, generación libcob incompatible sin mapping y
runtime no iniciado cuando falta la puerta administrativa. libcob queda activo
durante el job y desinicializado después del cierre explícito normal. El drain
Busy con owner retenido está conectado/compilado; no se indujeron caídas ni ensayos
de recuperación. El aviso conocido «compiled against libxml212 using older209»
continúa; no se modificó el host ni se calificó XML.

Sólo fixtures aislados y compilación estática de las conexiones instaladas:
no serve_connection, wrapper de historia, Worker/CALL instalados, espera humana,
F09/journal/historial/recovery/equivalentes, sockets/servidor, DB real, permisos,
credenciales, instalaciones ni infraestructura. Db2 sigue pendiente de sus
insumos/términos/plataforma. STRSQL/PF/LF/contexto compartidos quedan para el
siguiente bloque; no se declara que ya usen la facade única. ISO/full/ARM64/musl
siguen sin calificar. SLS/TIMI excluidos; Code for IBM i/TN5250 futuros.
