# D07CY — productores C/COBOL/RPG y PRTF catalogado hacia spool

24/10/2026, R08/R09/R10/R11 y F07/F05. Continúa D07CX. Se cierra un
recorrido verificable por componentes, no la ejecución instalada de programas.

## Desarrollo añadido

`ReportCollector` recibe header una vez y después detalles L400TXT1. Valida cada
buffer contra el CompiledFile real y conserva4MiB/10000 registros como máximo.
RPG limita también el conjunto antes de codificar/clonar sus estructuras. Un
error conocido en colección, un productor nativo no exitoso/incompleto o un
callback fallido impide finish, aun si el productor ignora el status del callback.
finish usa el PreparedReport/renderer real: todos los registros, sumas y páginas
se validan antes de cualquier RPC de salida. No se envían archivos parciales.

C/COBOL usan el contexto nativo prestado ABI1 definido en
`libl400/include/l400_prtf_records_v1.h` y el helper C enlazable de
`libl400/adapters/prtf_records_v1.c`. Sólo transporta registros a memoria del
caller; no contiene credenciales, job, OUTQ, RuntimeSession ni permiso de salida.
Contexto es dirección de puntero al descriptor, role/length son uint32 BY REFERENCE:
role1=header,2=detail. Función devuelve0 o error no cero. El descriptor es
inmutable, del mismo hilo, no reentrante y válido sólo durante with_native.
Punteros/spans válidos son responsabilidad del programa nativo, como en el
contexto COBSQL2 existente; no es memoria compartida ni ABI ILE general.

GnuCOBOL usa los copybooks INIT/SET y longitudes existentes. C usa los headers
INIT/SET existentes; no se calculan offsets a mano. `RpgReportBindings` enlaza
DS calificadas con Program::bind_record y codifica una Execution exitosa mediante
los RecordAdapter existentes. Recoge las estructuras en orden explícito del
caller; no añade keywords ni afirma semántica IBM WRITE/EXFMT/DCL-F PRINTER.
Cualquier fallo de codificación bloquea el reporte completo.

## Resolución catalogada real y convención de payload

D07AP ya definía el manifiesto canónico **L400FMTFILE1**, con nombre, tipo *FILE,
atributo DSPF/PRTF, fuente y metadata regenerable. Faltaba su lectura desde el
catálogo del servicio. Este incremento vincula esos mismos bytes al **contenido
del archivo regular catalogado *FILE**; no introduce otro formato/versión ni un
atributo oculto alternativo de almacenamiento. No presupone que los objetos viejos
ya lo contuvieran: PF/LF, payload vacío, otro nombre o DSPF se rechazan.

`L400DSPPRT PRTF(...)` revalida CMD94, root/identidad NSS actual, biblioteca *USE,
objeto *USE y permiso Read existente; bajo lock de catálogo abre sin seguir
symlinks y exige archivo regular con un link, *FILE e ID válido. Lectura acotada
a262144bytes, fingerprint de FD/path/xattrs antes/después y reparseo canónico.
El nombre interno debe coincidir con la biblioteca/objeto resueltos y ser PRTF.
No adopta un manifiesto de otro nombre ni confía en offsets del payload.
Devuelve nombre calificado, ID, SHA256 y manifiesto del mismo snapshot.

`CatalogedPrinter::resolve` usa esa respuesta por la RuntimeSession del caller.
El programa crea bindings/colector con su modelo. PreparedReport conserva el
digest de su definición; submit_cataloged rechaza otro modelo antes de enviar.
`L400PRTF` revalida autoridad e ID/digest actuales y conserva el scope de lectura
de catálogo mientras delega en **L400SPOOL existente**, con *USE del CMD L400SPOOL y *CHANGE actual de OUTQ.
La adquisición anidada es try_read: ante contención puede rechazar sin esperar,
soltar pins o reintentar. Un modelo reemplazado después de leerlo no concede
salida ni resucita por conservar su nombre/esquema. Snapshot no es capacidad.

TEXT es el informe ya renderizado: la validación de registros/sumas/páginas la
hace el SDK. El servicio verifica definición vigente, permisos y admisión normal;
no atestigua que un cliente arbitrario haya usado el SDK para construir TEXT.
L400SPOOL ya admite texto del caller con la misma autoridad de salida. Esta ruta
no amplía ese derecho y agrega la lectura autorizada/revisión de PRTF.
No se modifica spool/schema, persistencia/retención o su política de idempotencia.

## Uso por el glue del programa

```rust,ignore
let printer = CatalogedPrinter::resolve(&mut existing_session, "ORDAPP/REPORT")?;
let mut output = ReportCollector::new(printer.model(), &plan)?;
output.with_native(|context| unsafe { native_producer(&context) })?;
// O RpgReportBindings::bind(...).collect(&execution, &mut output)?;
let mut report = output.finish()?;
let receipt = report.submit_cataloged(&mut existing_session, &printer,
                                     "QGPL/REPORTQ", "stable-key", "ORDERPRT")?;
```

El contexto nativo es intraproceso y no puede pasarse por exec/RPC como puntero.
El caller Rust/glue lo crea en el proceso del programa. Su registro en entradas
C/COBOL/RPG instaladas y el transporte de bindings por el compilador/worker
requieren integración adicional; el harness no los sustituye ni afirma CALL real.

## Qué se ejecutó y qué sólo compiló

PASS20 Rust distintos/9 nuevos:6 flujos de lenguaje/catálogo,9 API/colector,
2 regresiones del spool y3 metadata. Clippy estricto core,rustfmt y check
TUI/binario PASS; calificación aislada, no aceptación instalada.

* **C nativo ejecutado:** productor .so compilado con cc y headers generados;
  cuatro registros por el callback real, resolución de *FILE/PRTF real, renderer,
  admisión autorizada de OUTQ y DSPSPLF con contenido/digest exactos.
* **GnuCOBOL nativo ejecutado:** copybooks reales, módulo compilado a objeto PIC y
  enlazado con el helper C/libcob existentes; función ejecutada en el proceso del
  test, con el mismo recorrido hasta DSPSPLF. No se ejecutó XML.
* **RPG interpretado ejecutado:** programa FREE con DS calificadas, ejecución
  real y adaptadores de registros existentes; mismo PRTF/OUTQ/consulta. RPG nativo
  no se ejecuta ni queda aceptado por esto.
* **Cliente público ejecutado:** RuntimeSession resuelve y envía por Unix privado
  a los handlers reales en el root descartable. No es daemon/worker instalado,
  autenticación remota o flujo de historial global.
* **Sólo compilación:** TUI/binario consumidor y registro del despacho/metadata
  de comandos. No terminal instalada, PDM/SEU/CALL/ELF de producto ni impresión.

Cada lenguaje obtiene cuatro filas, dos páginas, NETSUM9007199254740992.20 y
QTYSUM10. Los datasets son sintéticos; el spool/FD/xattrs, NSS y evaluador de
autoridades usados por los handlers son reales del fixture. No se deduce multiUID
real, enforcement kernel o atomicidad DB de esa identidad actual de laboratorio.
Se rechazan tipo/nombre incorrectos, identidad NSS discordante e ID/contenido
cambiados, sin crear/admitir spool. Callback con error ignorado tampoco imprime.

## Fallos conservados y correcciones del harness

El primer C falló por falta del include común de bindings. GnuCOBOL rechazó el
comando -m/-o con varias entradas: se corrigió a compilación de objeto PIC y
link separado. Werror detectó END-CALL faltante; se corrigió el fuente sin bajar
los warnings. Los logs anteriores quedan conservados.

Después de la primera ejecución COBOL exitosa, el runner sufrió SIGSEGV al
continuar con la siguiente prueba. El harness descargaba el módulo y dependencias
con dlclose; la corrección validada conserva ese runtime durante toda la vida del
proceso de tests, y mantiene sus artefactos hasta que éste termina. cob_tidy se
invoca aún dentro del scope prestado. No se ocultó el caso ni se cambió manejo de
señales o bibliotecas del host. Las seis pruebas juntas posteriores pasan,
incluido el cliente público después de COBOL. Se conserva antes/después; no se
atribuye el fallo a cuota ni se afirma un diagnóstico de XML. Sigue el aviso
histórico libxml212/209; XML permanece sin validar.

## Desarrollo y aceptación todavía pendientes

**CRTPRTF/CRTDSPF, publicación/reemplazo y lifecycle de archivo compilado siguen
sin implementarse/aceptarse aquí.** El fixture crea expresamente un *FILE con
payload canónico y metadata, sin ejecutar creación instalada, transacciones de
namespace ni filesystem::recover. Eso habilita probar el lector real; no es un
comando de creación ni un catálogo candidato en memoria presentado como instalado.

Faltan el main/entrada/glue y registro de contexto en el programa/worker instalado,
llamadas desde los lenguajes en el job real, integración de dependencias/versiones
y aceptación PDM/SEU/CALL. También ABI/ILE general, WRITE/EXFMT más amplios,
DDS condicionado/SFLCTL no especificado, salida física/writers/retención y
save/restore integrado. No todo esto es sólo una prueba: hay desarrollo faltante.

F09/cinco archivos y operaciones equivalentes no se ejecutan ni reformulan:
sin cortes, señales, crash/recovery ensayado de producto, historizador global o
activación de servicios. El SIGSEGV observado fue fallo accidental del harness,
no un ensayo de recuperación. Db2/pools y D1 quedan intactos, sin nuevos accesos,
credenciales, instalaciones, librerías host, ISO/full/ARM64/reboot o musl adicional.
SLS/TIMI excluidos, Code for IBM i/TN5250 futuros diferidos; PR17 draft/develop,
sin merge/tags/Actions/deploy ni backups en Space.
