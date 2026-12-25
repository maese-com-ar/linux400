# D07EN — préstamo del job y composición de carriers ABI3

## Conexiones implementadas

`resources::job` conecta el campo `service::Session.database` con una única
`l400_sql_session::Session<JobDriver<BorrowedJob>>` del caller. Construye Owner
con las partes autenticadas existentes, comprueba raíz/namespace, UID, job y
perfil, y presta exactamente el puerto JobSession guardado. Un snapshot sin
base se rechaza. No crea una conexión ni llama Engine::open_session.

JobSession ofrece metadata interna ResourceBinding; el default no soportado
falla cerrado. El proveedor PostgreSQL devuelve UID/job que ya posee y declara
el dialecto PostgreSqlJobV1. El adaptador comprueba esa asociación y backend antes
de STATUS y de cada intercambio tipado. Biblioteca y protocolo quedan fijados
para ese préstamo. El JobDriver existente valida Envelope/scope/estado y conserva
sus placeholders PostgreSQL: esto no es un driver neutral ni Db2, no hay fallback
entre motores. El objetivo Db2 sigue pendiente de SDK/términos y validación.

La facade se construye una vez en la entrada caller y se conserva durante su
ámbito. `Host::borrow_job` comprueba Owner y la presta a `Caller`; cada invocación
crea un Scope temporal sobre **esa misma Session**, conservando cursores,
generación y estado incierto entre entradas y callees. Los callees pueden pedir
COMMIT/ROLLBACK explícitos en el mismo ámbito. Retorno, revocación, cierre o Drop
no generan transacciones, cierre de cursores, replay ni compensación. No existe
un método reset/reconnect. ResourceHealth vive en el mismo JobSession: al terminar una facade unusable se
marca definitivamente no utilizable mediante metadata en memoria, sin I/O. Así un
Envelope inválido/ack incierto no se sana construyendo otro adaptador, aun si el
motor todavía informa Active. Una nueva facade falla antes de STATUS. No hay
reset ni persistencia/recovery del latch; termina con la vida de ese job.
Un fallo al construir la facade tampoco se reintenta.
El root instalado aún debe conservar esta facade durante toda su vida; construirla
por invocación violaría este contrato.

`resources::mixed` introduce una composición ABI3 independiente de mixed ABI2.
Cada carrier retiene su estado tipado y sus funciones de invocación/disposición;
no se convierte un buffer nativo en contexto ni se reinterpretan EntryPoint.
Las imágenes C, RPG y COBOL exponen mixed_registry sólo sobre el objeto Image
vivo que ya pasó por Approval explícito. Rust registra funciones enlazadas y
su asociación de fuente/build. El manifest exterior fija descriptor, Profile,
Requirements, lenguaje y el artefacto fuente completo; su decoder verifica
framing y asociaciones sin cargar código ni resolver símbolos.

`resources::host::Admission` consume esos registries vivos, no JSON ni artefactos
decodificados. No existe `hash válido => Approval` ni booleano de cliente para
activar código. Host conserva las fábricas y genera roots opacos con OBJID,
hash completo y descriptor. Graph::link_pinned comprueba root e imports antes de
constructores; A3 se verifica en cada entrada y antes de aceptación/copy-out. E2
mantiene estado por job/versión. Un root de otro Host, un catálogo reemplazado o
una firma incompatible se rechazan. Cambiar el catálogo no redirige un pin.

El Caller devuelve estados con close explícito para disposición nativa también
explícita. Un cierre fallido no consume su handle; no se reintenta una disposición
nativa fallida. Host/State no son Send cuando contienen residencia libcob; no
se añaden a snapshots ni se transfieren leases a otro thread. El lock de catálogo
pertenece al host de este contrato: todavía no se afirma coordinación con el
writer/lock del servicio instalado.

## Frontera de integración pendiente

Ya hay código compilable del préstamo del campo database, la selección del
adaptador actual, el contexto caller, admisión y composición de registries y
invocación/cierre. No son sólo modelos de datos. La prueba usa implementaciones
sintéticas de JobSession/Driver, no el JobSession PostgreSQL real.

Aún falta seleccionar/conservar Host y JobLoan en el ciclo de vida instalado de
Session/worker; admitir las familias resource3 desde el registro/configuración
instalados y su procedencia de toolchain, sin fabricar Approval a partir de
hashes; coordinar el lock de catálogo real; enlazar entrada de programa y
teardown con disposición explícita en el thread correcto. No se añade ese
almacenamiento a writer_snapshot ni se activa el dispatcher.

Terminal autenticado↔job sigue siguiente: DSPF1 y CatalogedExchange ya existen;
falta prestar el canal autenticado, operación/correlación, ownership y cierre
único. Este bloque conserva DisplayLoan y eventos finitos en proceso. No hay
nuevo socket, espera humana, reconexión ni transporte alternativo.

No se ejecuta runtime instalado, JobSession/motor real, Worker/CALL, registro
instalado, historial, señales, recuperación, replay o F09. No nuevos permisos,
credenciales, instalación ni seguridad del host. ISO/full/ARM64/musl/XML siguen
sin calificar por este bloque. A3/E2 no deshacen efectos previos ni interrumpen
código nativo; la ABI local no declara compatibilidad general con IBM i.
SLS/TIMI excluidos; Code for IBM i/TN5250 siguen futuros.

## Evidencia local

La evidencia D07EN distingue fixtures de motor real y ejecución propia de mera
inspección. Se registra la compilación GNU existente, fuentes revisadas, comandos,
RC y límites. 54 casos distintos PASS (16 nuevos):14 del host/puerto sintético,2 nuevos de
composición nativa RPG/COBOL y38 regresiones de recursos, imágenes C/RPG/COBOL y
puertos de datos. El caso nuevo C ejecuta también los tres eventos CF/CA/cancelación
con CatalogedExchange y cantidades exactas; no se cuentan sus iteraciones como
pruebas nuevas. Las tres composiciones nativas invocan cuerpos propios compilados,
no mocks de resultados del lenguaje. SQL sigue sintético; GnuCOBOL3.2.0 y Rust GNU
1.99.0 existentes. El cierre managed NODELETE es lógico, no descarga física.

Clippy estricto (lib/bin/tests con las features de imágenes) y formato focalizado
PASS. Compilación TUI PASS. No test global ni formato global aprobado.
El aviso previo de libcob/libxml212/209 persiste: XML no validado; no se cambiaron
bibliotecas del host. Se corrigieron fallos de compilación de imports/lifetimes y
metadata no canónica de fixtures antes del resultado final; un launcher con ruta
placeholder inexistente no inició pruebas ni se cuenta como una ejecución.

Un caso nuevo reprodujo además la pérdida de incertidumbre al reconstruir la
facade después de un Envelope inválido con backend aún Active (FAIL previo
conservado). El guard de salud compartido del job lo corrige; el mismo caso PASS
sin un cuarto intercambio/STATUS. Esto es estado volátil de protocolo y ownership,
no recuperación de historial, y no se ejecutó ningún motor real.

La restauración reconstruye el código contra la base y cadena exactas conservadas;
no es recuperación del runtime/historial ni prueba offsite. Publicación normal a
la misma WIP/PR17 draft contra develop, sujeta a cuota/refs verificados; sin cambios
al PR, merge, tags, Actions ni deploy.
