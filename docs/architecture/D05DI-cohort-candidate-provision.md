# D05DI — provisión durable y selección del candidato cohort17

27/10/2026, R02/R05/F05 sobre `238f00066eb9a61534d8c1d21fb40fe906e0f05a`.
Se implementa el paso posterior al codec D05DD: un paquete privado de candidatos
con generaciones y un selector coherente. **No es un instalador ni una apertura
alternativa del scheduler17**. Sigue intacto el rechazo de `Scheduler::open`.

## Contrato y consumidor

`cohort::provision::Prepared::from_input` usa el codec conjunto real antes de I/O:
state17, sessions1/2 y pools1 completos, canónicos, con sus pins/contextos/dominio.
La identidad de directorio suministrada se conserva; no se cambia por la del
paquete. Sigue siendo un dato de comparación, sin prueba de quiescencia física,
autenticación o autoridad. Los SHA256 acreditan coincidencia de bytes; no son
firma, procedencia, Approval ni confianza PTF o admisión de código nativo.

`Store::create` sólo crea una raíz de paquete inexistente, privada y del UID actual.
`Store::open` exige marker propio y estructura de paquete; no adopta un directorio
con `state.json`, `sessions.json`, `pools/` u otros archivos ajenos, ni usa L400_ROOT
por defecto. Un lock exclusivo no bloqueante se conserva durante su vida; se
comprueban identidad/tipo/modo/aliases de raíz, lock, generaciones y archivos.
No chmod/chown, nueva cuenta, credencial, servicio o permiso del host.

Cada generación tiene cuatro archivos de datos: `manifest.json`, `scheduler.json`,
`sessions.json`, `pools.json`. Su nombre es el digest del manifiesto; ese manifiesto
fija dominio, hashes originales registrados y hashes de los documentos canónicos.
La API no modifica generaciones existentes. Una generación reutilizada se valida
completamente, igual que una nueva. No se purgan generaciones.

Antes de seleccionar se sincronizan todos los archivos, la generación y la raíz.
Se vuelve a leer/validar el conjunto completo con los codecs del producto, y se
compara la selección revisada (revisión+generación), bajo el lock del dueño. Luego
se reemplaza **sólo `selected.json`**, usando el atomic_write existente: write,
fsync, rename y fsync del padre. No hay escritura secuencial de tres stores activos,
registro de intención, journal, rollback o replay. Las garantías dependen del
filesystem y de sus confirmaciones de fsync; no se hizo ensayo de pérdida eléctrica.
La raíz privada debe permanecer bajo control exclusivo de su dueño, no de un
adversario con el mismo UID. Esto no constituye aislamiento de código nativo.

Un error durante provisión/confirmación bloquea la instancia. No se infiere si
un rename fallido fue confirmado ni se compensa la selección. Una revisión obsoleta
falla antes de escribir; cancelación cooperativa se observa antes de escrituras y
antes del selector, sin prometer interrumpir I/O o deshacer un commit. La marca de
incertidumbre es **de la instancia**, no una garantía persistente entre procesos.
Resolver un resultado incierto/reabrir después de fallo no forma parte del ensayo
ni se presenta como recuperación implementada. Se prueba sólo handoff exitoso.

`Selected` entrega los tres documentos juntos y un `Registry` validado. El consumidor
real `JobQueueView` consulta ese registro; no recibe un snapshot parcial ni crea
JobSession/Worker/CALL. La CLI usa el mismo protocolo y el formato frío anterior
se conserva:

```sh
l400-job-registry --cold-candidate < input.json
l400-job-registry --package-new NUEVO_DIRECTORIO_PRIVADO < input.json
l400-job-registry --package-replace DIRECTORIO REVISION GENERACION < input.json
l400-job-registry --package-inspect DIRECTORIO
```

Las operaciones package devuelven `{selection,candidate}`. Un fallo de stdout puede
ocurrir después del commit; rc2 no autoriza repetir el reemplazo automáticamente.
No modo de activación o configuración instalada. Las rutas se proporcionan como
argumentos, sin shell ni consulta de endpoints o credenciales.

## Evidencia y siguiente frontera

[Recibo](../plan/d05di-provision-evidence-20261027.json): unidades con datos y rutas
sintéticos explícitos, fsync/rename/lock y CLI reales. Incluyen conservación de la
generación previa y de los tres componentes; revisión obsoleta, cancelación,
corrupción, aliases, cambio externo y errores I/O finitos antes/después de confirmar
un rename. No señal, caída inducida, reapertura tras error o ejecución de comandos/
PIDs guardados. Las fixtures se crean bajo raíz temporal propia y no son datos de
usuarios o una copia de stores instalados. No se simula éxito ante faltantes.

Falta conectar un consumidor **instalado** al paquete y coordinar sus mutaciones
posteriores, definiciones catalogadas/sidecars externos y protocolo completo de
instalación. Un paquete seleccionado no prueba esos contratos ni la consistencia
de una captura viva. No se retiró el gate17, se escribió en un store instalado,
se ejecutó runtime/historial/journal/recovery/F09, engine real/Db2 o controles del
host. No aceptación ISO/full/ARM64/musl/XML ni nuevos requisitos futuros.
