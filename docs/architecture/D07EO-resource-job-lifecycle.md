# D07EO — lifecycle explícito del host ABI3 durante el job

## Código conectado

`Session::with_resource_host` es el hook de entrada del host autenticado. Recibe
registros vivos revisados y el Arc del catálogo existente, prepara el job una
vez, ejecuta el cuerpo completo a través de JobView y efectúa teardown explícito.
El cuerpo puede hacer muchas entradas y SQL caller/callee: el host, residencia,
facade SQL y versión de contexto wire duran todo ese cuerpo. No es un nuevo
comando, endpoint, listener o dispatcher alternativo.

La Session conserva sólo un JobMark Send; Host/estados/libcob permanecen en el
JobContext local no Send. writer_snapshot inicializa el marker a None, no recibe
residencia, facade, leases ni permisos adicionales. Las partes autenticadas de
Session se revalidan en cada entrada. Otro job, namespace, puerto físico o contexto
no puede adoptar esa residencia.

El préstamo inicial JobLoan se convierte en Parked, conservando la **misma facade**.
Session::map_driver mueve sin reconstruir sus límites, usability, Arc de ownership,
planes/cursor map y siguiente generación. JobDriver::park/attach mueve scope,
transaction state y usability opacos, sin Driver::new ni STATUS adicional. Mientras
no está prestado no existe transporte ni API SQL ejecutable en ese estado.
Al entrar, Parked presta el JobSession guardado en Session.database, comprueba
UID/job, dialecto y el mismo ResourceHealth por identidad de Arc. No abre un motor,
no reconecta y no adopta otro puerto que declare el mismo UID/job.

Sólo JobView se expone durante el cuerpo; la Session completa queda prestada y el
cuerpo no puede entrar por sus otros caminos SQL. with_sql e invoke comparten
facade/cursors/transacción, sin globals ni una segunda conexión. Un resultado
incierto permanece unusable incluso si el motor conserva metadata Active. La
salud compartida y el marker impiden recrear el host para borrarlo. Retorno,
error, cierre o Drop no ejecutan COMMIT/ROLLBACK, cierre de cursores ni replay.

## Registro, procedencia y catálogo

Registration acepta Rust enlazado, o toma propiedad de Image C/RPG/COBOL ya
admitida mediante Approval y el contrato de runtime existente. Conserva la imagen
hasta después de disponer sus estados. No deserializa aprobación, no convierte
un booleano/hash/ELF válido en procedencia y no carga código arbitrario del catálogo.
Un carrier nativo no puede registrarse como Rust para cambiar esa asociación.

Cada registro fija referencia **y OBJID esperado**, además del artefacto completo
que suministra su código vivo. Bajo el lock compartido se leen los objetos reales
con Owner::image y autoridades existentes: namespace, LIB/SRVPGM, single-link,
identidad, bytes, USE/EXECUTE, manifest, lenguaje, target, Profile y Requirements.
Se rechazan reemplazos de OBJID aunque conserven los bytes. Graph::preflight valida
roots e imports, pins, exports y grafo completo sin construir estado; termina
antes del primer STATUS y de cualquier factory.

Host usa el mismo Arc<RwLock> suministrado. Si Session ya tiene writer_catalog,
se exige identidad del Arc, no un lock nuevo que aparente coordinación. Entradas
posteriores revalidan pins y A3 con ese catálogo antes de ejecutar y aceptar
copy-out. E2 conserva estado por job/versión. El conjunto de registros es fijo
para ese job: no hay refresh, hot swap ni adopción automática de una versión nueva.
Una mutación posterior invalida referencias viejas; no reescribe su identidad.
ABI2, AUTL y autoridades reales no se modifican.

El reborrow de Display es un forwarder del mismo préstamo sellado: conserva Owner,
contrato y operación single-use. No crea transporte ni reproduce eventos. Se
mantienen validación CF, CA y cancelación del Exchange ya existente.

## Teardown y errores

Al devolver el cuerpo, incluso con error de aplicación, se cierra la residencia,
se dispone cada estado una vez y luego se cierra cada imagen. El resultado separa
error de aplicación de Teardown (intentos y fallos). Si un drain está Busy, se
conserva JobContext en Retained; sólo un intento explícito puede repetir ese drain
que aún no llamó disposers. Una vez iniciada disposición/cierre, finished impide
repetir callbacks; fallos retienen el contexto y no se presentan como reversión.
Drop sólo puede marcar metadata inutilizable: no llama código nativo, no espera,
no limpia SQL ni recupera/reproduce efectos. Los caminos de fallo de callbacks
nativos se compilaron/revisaron; no se induce una caída para calificarlos.

Las imágenes managed RPG/COBOL permanecen NODELETE: el cierre probado es lógico,
no descarga física. El runtime libcob del thread sigue siendo propiedad del host;
se cierra explícitamente después de las imágenes en el fixture, no desde Drop del
job ni mientras quedan leases.

## Evidencia y límite instalado

85 casos distintos PASS:25 del host/lifecycle,2 de composición nativa anterior y
57 de SQL Session, más1 de asociación del catálogo instalado.12 son nuevos:9 del
lifecycle/metadata y3 recorridos con imágenes propias C/RPG/COBOL. No se suman
iteraciones CF/CA/cancelación, recompilaciones ni repeticiones como nuevas pruebas.
Se ejecutaron cuerpos nativos propios con compiladores disponibles y SQL sintético;
GnuCOBOL3.2.0/Rust GNU1.99.0 existentes. No motor real. Clippy estricto y compilación
TUI se registran con recibos; formato se limita a cambios propios.

Errores de preparación corregidos: frontend unwind ausente en el target nuevo,
lifetime del préstamo Display y una firma interna al agrupar argumentos para
Clippy. Se seleccionó el frontend del compiler-artifact de cargo test, no por
orden de directorio ni con el rlib abort de cargo build. El aviso libcob/libxml
212/209 previo persiste: XML no validado, sin cambios de bibliotecas del host.

**Existe código** para el hook de job, residencia, préstamo estacionado, registro
con procedencia viva, pinning, coordinación del catálogo y teardown. El fixture
llama exactamente ese hook de Session; no un mock de su resultado.

**Aún falta código/configuración instalada** para suministrar la lista revisada
de Registration desde la provisión real y seleccionar este hook en la entrada
instalada de aplicación/job. serve_connection conserva su ruta legacy; no se ha
activado ni agregado allí una llamada alternativa a Worker/CALL. Elegir todos los
objetos SRVPGM del disco y fabricar Approval por hash sería incorrecto. La interfaz
actual deja ese proveedor explícito; no define una política nueva de confianza
para código de usuarios. También falta enlazar el programa instalado al contexto
ABI3 y el canal terminal autenticado al Exchange/DSPF1 existente. No se crea otro
protocolo para rodear la frontera F09.

**No ejecutado por alcance:**hook desde el worker instalado, JobSession/PostgreSQL
real, Worker/CALL/registro instalados, espera humana, F09/historial/recuperación,
motor real/Db2, ISO/full/ARM64/musl/XML. Db2 sigue objetivo pendiente; no se
adquiere SDK, acepta licencia ni sustituye motor. El contrato no declara ABI IBM
general. SLS/TIMI excluidos; Code for IBM i y TN5250 siguen futuros.
