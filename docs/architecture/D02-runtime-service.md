# D02 — Servicio de ejecución

Estado: prototipo integrado y verificado. G02 permanece abierto.

## Decisión

Un servicio local será dueño del almacenamiento y del contexto de ejecución. Los clientes transmitirán comandos por un socket Unix. El servicio obtendrá UID, GID y PID mediante `SO_PEERCRED`; resolverá perfiles y grupos en el sistema. La petición no admite campos de identidad, raíz de almacenamiento ni contexto suministrado por el cliente. Antes de resolver NSS o crear una sesión se verifica que UID y GID sean inequívocos en el namespace receptor; una credencial traducida al overflow no se adopta como NOBODY. Véase [admisión entre namespaces](peer-namespace-admission.md).

La [interfaz de sockets Unix de Linux](https://man7.org/linux/man-pages/man7/unix.7.html) entrega las credenciales vigentes al conectar. Estas credenciales identifican la conexión. No deben sustituirse por variables de entorno ni por nombres enviados en un mensaje.

La alternativa de abrir sled desde cada proceso no permite coordinar una espera de DTAQ con el envío de otro proceso. La alternativa de compartir el contexto mediante variables de entorno introduce estado global y no constituye autenticación. El prototipo reemplaza ambas prácticas en la ruta del servicio.

## Contrato implementado

| Elemento | Comportamiento |
| --- | --- |
| Transporte | Socket Unix de flujo; cabecera de longitud de 4 bytes, big endian, seguida de JSON UTF-8. |
| Versión | `version=1`. Versiones distintas y campos desconocidos se rechazan. |
| Petición | `version`, `command`, `arguments`; `structured` es opcional. Los argumentos conservan la sintaxis CL; STRSQL recibe SQL. |
| Respuesta | `version`, código CPF, mensaje y contexto de sesión. Con `structured=true`, las consultas pueden devolver tablas con columnas y celdas de texto o nulas. |
| Límites | Frame máximo de 1 MiB; hasta 128 conexiones; inactividad de lectura de 300 segundos; escritura de 5 segundos. |
| Sesión | Una conexión constituye un job temporal, con identificador aleatorio de 128 bits generado por el servidor. |
| CALL | Los programas invocados reciben un canal privado hacia el job existente; no crean una sesión adicional. |
| Contexto | Perfil, UID, nombres de grupo y GID, biblioteca actual, library list, raíz y QTEMP propios. Se aplica al hilo durante la operación y se restaura al terminar. |
| Datos temporales | `<raíz>/.jobs/<id>/QTEMP`, sin biblioteca QTEMP global en esta ruta. No son direccionables desde otra sesión mediante nombres de objetos. |
| Exclusión | Un lock del sistema operativo impide dos servicios sobre la misma raíz. |
| Cierre | EOF termina el acceso del job a QTEMP y revierte la transacción SQL pendiente al cerrar la conexión. SIGTERM cierra conexiones y espera a los workers. |
| Reinicio | Se mantienen los espacios de jobs anteriores bajo [RetainOnly](../plan/retainonly-reimplementation-20261110.md). El siguiente job obtiene un espacio distinto. Las operaciones confirmadas permanecen y las peticiones interrumpidas no se reenvían automáticamente. |

Antes de aceptar comandos se recuperan las operaciones xattr pendientes, conforme a [D10](D10-filesystem-catalog.md). Las operaciones de catálogo se coordinan con el uso de objetos dentro de la instancia.

La raíz debe pertenecer al proceso del servicio y tener permisos `0700`. El directorio del socket debe pertenecer al servicio y no admitir escritura de grupo ni de otros usuarios. El socket se publica con permisos `0660`; el launcher deberá asignar el grupo de clientes autorizado.

## Dependencia de la política kernel

`--kernel-status /run/l400/loader-status` exige protección activa para el UID del servicio y el dispositivo/inode de su catálogo. El reporte debe pertenecer a root, ser un archivo regular con un único enlace y no admitir escritura de grupo ni de otros usuarios. También se comprueban la versión de política y la identidad vigente del proceso loader.

El runtime valida esa dependencia antes de recuperar el catálogo, al crear sesiones y antes de ejecutar solicitudes. Un monitor la revisa cada 100 ms. Si se pierde, deja de admitir trabajo, cancela las esperas DTAQ y las consultas PostgreSQL de los jobs, cierra conexiones y termina con error. La detección desde una sesión también detiene el servicio. Un loader diferente requiere reiniciar el runtime. Sin esta opción se conserva el funcionamiento de desarrollo sin dependencia kernel.

La parada ordenada utiliza la misma señal de cancelación. Las consultas no se reenvían; el cierre de sus conexiones revierte las transacciones pendientes. Los efectos ya confirmados y los mensajes ya retirados de una DTAQ no se deshacen. Las operaciones de filesystem y administración interna aún requieren completar sus límites de cierre. Esta capacidad no certifica el perfil `full` ni una cancelación atómica del trabajo en curso.

## Rutas disponibles

- `SESSION`, `DSPLIBL`, `CHGCURLIB`, `ADDLIBLE`, `RMVLIBLE` y `CHGLIBL`.
- CALL de programas nativos, con contexto heredado; alcance en [Llamadas a programas](D07-program-calls.md).
- CRTPF, CRTLF, DSPPFM, WRTPFM, ADDPFM y CLRPFM.
- CRTDTAQ, SNDDTAQ, DSPDTAQ y RCVDTAQ; por el servicio, WAIT admite de 0 a 30 segundos.
- STRSQL y RUNSQL; motor seleccionado por la configuración del servicio. PostgreSQL incorpora STRCMTCTL, COMMIT y ROLLBACK.

El backend predeterminado utiliza sled. La opción `--database-config` activa el adaptador PostgreSQL con transacciones compartidas entre SQL y registro; su alcance y límites se especifican en [D04](D04-data-engine.md). La ruta directa de comandos mantiene WAIT(0), porque una espera con handles abiertos en procesos separados impediría el envío.

## Ejecución

Preparar una raíz privada con el bootstrap existente y un directorio de socket que cumpla los permisos anteriores. Ejecutar:

```sh
l400-runtime --root /ruta/datos --socket /ruta/run/runtime.sock
l400-session --socket /ruta/run/runtime.sock
```

`l400-session` mantiene la conexión mientras lee comandos de la entrada estándar. `--command` ejecuta un solo comando y cierra la sesión. La siguiente invocación no tiene acceso al QTEMP anterior. `--json` permite automatizar el protocolo de resultados.

Los dos binarios se incluyen en el empaquetado de usuario. Para conectar los clientes existentes:

```sh
export L400_RUNTIME_SOCKET=/ruta/run/runtime.sock
os400-tui
```

La línea de comandos, STRSQL y DSPPFM de la TUI comparten una conexión. Cambiar de pantalla conserva QTEMP y la transacción. Cerrar la sesión termina el acceso y revierte los cambios pendientes. El perfil mostrado procede del servicio. La TUI rechaza iniciar sesión con un perfil distinto del usuario del proceso; el launcher con cambio autenticado de UID continúa pendiente.

`l400cmd` también acepta esta configuración, pero cada invocación constituye un job independiente. No sirve para repartir una transacción entre varios procesos. Con el servicio configurado, un error de conexión o un comando no disponible devuelve un fallo; no se ejecuta el backend directo como alternativa.

La API C `l400_command_keywords`, declarada en `l400_runtime.h`, conserva una conexión por proceso y serializa los valores como parámetros CL. El backend C del compilador CL utiliza esa API para los comandos externos. Variables y mensajes locales se resuelven en el programa. MONMSG puede manejar el CPF; un error sin manejar detiene el flujo y devuelve un estado de proceso no satisfactorio. Esta ruta no implementa todavía herencia de job entre CALL, programas hijos y batch.

La API `l400_command_buffer` admite comandos con longitud explícita y permite obtener campos y diagnósticos sin interpretar la salida de consola. Comparte conexión con la API por parámetros. COBOL utiliza esta interfaz mediante GnuCOBOL; el contrato y sus límites se describen en [D07](D07-languages-abi.md).

El cliente persistente queda cerrado después de un fallo de transporte. Reconectar exige crear una sesión nueva; no se reenvían comandos ni se presume que una escritura no haya ocurrido.

El resto de las pantallas y APIs directas requiere migración. La opción de servicio aún no constituye el modo operativo completo de la distribución.

## Evidencia

`libl400/tests/runtime_service.rs` ejecuta procesos reales. Comprueba identidad, independencia de contextos, aislamiento y retención de QTEMP, DTAQ entre procesos con espera, rechazo de mensajes inválidos, exclusión entre servicios y recuperación después de SIGKILL. También comprueba lectura SQL y modificación por registro sobre el mismo PF de QTEMP, y parada durante una espera DTAQ de 30 segundos.

La prueba siguiente utiliza un contenedor desechable sin red, con tres binarios montados en sólo lectura:

```sh
python3 -B scripts/test/test_runtime_identity.py --bin-dir "$sdk" \
  --evidence "$new/runtime-identity.json"
```

Usar un directorio de evidencia nuevo. El 25 de diciembre de 2026 se
verificaron 14 controles con el servicio bajo UID 0 y un cliente bajo
UID 65534. Las variables de identidad falsas no cambiaron el perfil del
cliente. El servicio conservó la identidad de cada sesión y catalogó el
objeto a nombre del cliente. El cliente pudo operar por el servicio y
recibió una denegación al intentar leer directamente el almacenamiento.

Al desconectar, la prueba exige el cierre limpio del job en su historial.
Compara dispositivo, inodo, modo y propietario del directorio del trabajo,
QTEMP y el PF. Dos sesiones nuevas con UID 65534 y 0 deben recibir
`CPF9801` al buscar el archivo anterior. Cada una crea después un PF
homónimo y lee su propio registro. Los directorios privados del trabajo
anterior se conservan con su identidad original y siguen fuera del acceso
directo del cliente. El control anterior agotaba cinco segundos esperando
una eliminación que el servicio dejó de hacer.

## Pendientes para cerrar D02/D03

- Completar las pantallas administrativas, las APIs nativas y batch; definir herencia autenticada del contexto entre programas y migrar el backend LLVM opcional.
- Separar el servicio de datos del launcher privilegiado, integrar sign-on y mapear perfiles a cuentas administradas.
- Aplicar límites por perfil, completar la cancelación de operaciones administrativas, métricas, auditoría duradera y manejo uniforme de errores.
- Definir paginación y límites de memoria antes de materializar resultados grandes. El límite de frame no limita la memoria utilizada dentro de los handlers heredados.
- Unificar el catálogo tipado D01 y completar la adopción del motor transaccional D04; eliminar dependencias de rutas físicas en los consumidores.
- Calificar revocación concurrente, credenciales/grupos actualizados, eBPF y recuperación con jobs persistentes.

La prueba entre UID acredita la frontera observada del prototipo, no la seguridad completa de la distribución. `test_runtime_database.py --clients` añade programas C y CL compilados, manejo de CPF y pantallas reales de TUI sobre el servicio PostgreSQL. El ejemplo `runtime_client_probe` utiliza eventos de teclado y renderizado de terminal; no sustituye al ejecutor por un mock.
