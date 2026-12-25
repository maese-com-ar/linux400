# D05AX — Jobs por perfil NSS y catálogo autenticado D08B

Continuación original F05/F08, base `bd45189d96d6668a754d79c24726602fbf28f3e4`.
WRKUSRJOB ya conservaba jobs durables de *CURRENT/*ALL, pero no estaba en el
catálogo compartido/F4 y rechazaba perfil nombrado. Ahora USER(perfil) usa el
selector tipado común a backend/TUI, validación existente de nombres de perfil
y lookup NSS actual antes del lock del scheduler. *CURRENT usa UID del peer,
*ALL no filtra UID y perfil se resuelve por la política NSS existente de nombre
canónico/lowercase. El UID determina selección, no el texto histórico del job.

No se modifica la autoridad: cada fila sigue exigiendo job propio o el binding
actual y *ALL de JOBQ. Elegir ROOT/u otro perfil no concede permisos. Revocación,
cuenta ausente, identidad peer cambiada y bindings sustituidos no se eluden.
TUI conserva el selector canónico en refresh y sus acciones usan número durable.
F4 expone USER con default *CURRENT y perfil libre, sin convertir la ayuda en un
enum que rechace nombres. CMD70 agrega catálogo/bootstrap y alias de distribución;
CLI sin runtime retorna error explícito, sin fallback a PID/cgroups. CL utiliza
su canal autenticado existente; no hay parser o shell nuevo.

El recorrido nativo descubrió además DSPCMD/WRKCMD no implementados en servicio
(CPF9898). El contrato se amplió explícitamente, con FAIL original preservado,
para resolver ese requisito F08 mediante D08B readonly en el mismo bloque.
DSPCMD devuelve definición/params/ejemplos tipados y texto; WRKCMD lista nombres
exactos, prefijo con * final o *ALL/*, filtra nivel/status y etiqueta declarada
de autoridad (*USE/*CHANGE/*ALL). Esa etiqueta describe el requisito del comando,
no autoridad concedida al lector. Toda visibilidad requiere *USE actual de QSYS
y del *CMD; identidad/grupos NSS se revalidan en cada consulta.

El subconjunto consulta sólo definiciones QSYS compiladas actuales, no comandos
dinámicos o ejecución. Exige tipo/ID/schema y xattrs iguales al catálogo compartido,
descriptor regular single-link NOFOLLOW/NONBLOCK y estabilidad del inode/metadata.
Symlink, hardlink, definición obsoleta/corrupta y filtros no soportados fallan.
WRKCMD omite ausentes/no autorizados; otros errores rechazan toda la consulta,
sin una tabla parcial. Filas y salida están acotadas por el catálogo y MAX_FRAME.
La consulta no repara/bootstrapea, interpreta scripts ni ejecuta un comando.
Metadata compartida conserva caminos legacy: listar una definición no acredita
que todos sus parámetros/rutas legacy funcionen en servicio. Su coherencia por
contexto y comandos dinámicos siguen pendientes F08.

Pruebas locales: selector común, NSS por UID con texto histórico distinto y
binding/autoridad conservados en fixture de scheduler; F4 y route/refresh en
TestBackend; catálogo readonly con exclusión actual/identidad cambiada, metadata
obsoleta, symlink/hardlink, prefijos/filtros/params y esquema. El recorrido nativo
usa NSS real, sólo jobs del UID actual, C/CL desde SRC, cola retenida, CLI con
nombres de entorno falsificados, errores sin mutar jobs, estado terminal y
reinicio. Otro nombre NSS sin jobs no es una prueba de proceso bajo otra UID.
El registro foreign del unit test es sintético, no aceptación de UID/kernel.

Se conservan los fallos iniciales de compilación (lifetime de String del fixture,
borrow de Request del nuevo handler) y el FAIL nativo que encontró el gap real.
Los reruns parciales/intermedios no se suman a los casos finales. No storage/
protocolo/ABI/deps/lock nuevos; sólo metadata70. Sin nuevos contenedores, host,
seguridad, instalación, credenciales, infraestructura, uploads, GitHub o release.
PostgreSQL sigue vigente; no PG actual/ISO/full/ARM64 protegido/cgroups/otra UID
real/persistencia/reboot/Oracle calificados. F05–F13 continúa sin cierre por lote.
