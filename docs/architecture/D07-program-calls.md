# Llamadas a programas

## Interfaz

`CALL PGM(biblioteca/programa) PARM(valor ...)` ejecuta un objeto nativo `*PGM` dentro del job del llamador. PGM es obligatorio; PARM es opcional. Los parámetros son cadenas UTF-8, conservan espacios, apóstrofos y valores vacíos, y se entregan como argumentos del ejecutable. No se interpretan mediante un shell.

El backend C de CL utiliza esta interfaz para CALL, incluidos parámetros variables. C dispone de `l400_call_program`; COBOL puede invocar el comando mediante la API de buffers. La convención actual no representa parámetros binarios o decimales pasados por referencia de IBM i.

```text
CALL PGM(QGPL/CIERRE) PARM('2026-10' 'Sucursal Norte')
```

## Contexto del job

El programa recibe un socket privado heredado. Sus comandos se despachan sobre la sesión existente: conserva perfil, grupos lógicos, QTEMP, biblioteca actual, lista de bibliotecas, cursores, overrides de job y conexión de datos. Cada CALL abre un nivel de overrides; sus entradas temporales se retiran al retornar, incluso por error. Las entradas del llamador y de job se conservan conforme a [D04](D04-file-overrides.md). Las llamadas anidadas utilizan el mismo mecanismo. Los cambios de contexto permanecen al regresar.

Las operaciones SQL y de registros participan en la transacción del llamador. El retorno normal o un código de salida no cero no ejecutan COMMIT ni ROLLBACK implícitos. El llamador decide cómo tratar los cambios pendientes. Un error de transporte es terminal y no provoca reconexión ni reenvío automático.

`L400_RUNTIME_FD` identifica el descriptor heredado. Es una capacidad suministrada por el servicio, no una credencial declarada por el usuario. No transmite un identificador de job que pueda utilizarse para adjuntar otra sesión. Los programas iniciados fuera del servicio siguen utilizando `L400_RUNTIME_SOCKET` y abren su propio job.

## Autoridad e integridad

Cada llamada comprueba `*USE` sobre la biblioteca y el programa. La identidad lógica sigue siendo la del llamador; no se adopta la autoridad del propietario del programa. El proceso Linux utiliza el UID/GID del cliente. Para un cliente root se utiliza la cuenta sin privilegios `nobody`.

Se exige un archivo regular ELF, un único enlace y un manifiesto de toolchain válido. Se rechazan enlaces simbólicos y objetos de otro tipo. El servicio prepara una imagen sellada antes de iniciar la ejecución. Los reemplazos del catálogo no modifican esa imagen. Las llamadas recursivas reutilizan la imagen de la generación activa y vuelven a comprobar autoridad y metadata; el cache no conserva programas después de finalizar sus llamadas.

El entorno del proceso es mínimo. Los descriptores de catálogo y base de datos se cierran al ejecutar el programa; sólo se heredan la entrada/salida y el canal del job. No se adquieren privilegios mediante setuid o capacidades de archivo. La implementación de la imagen utiliza [memfd y sellos de archivo](https://www.man7.org/linux/man-pages/man2/memfd_create.2.html).

## Límites y terminación

Se admiten 64 parámetros, hasta 4.096 bytes por parámetro y 65.536 bytes en total; 16 niveles de CALL y 10.000 solicitudes al runtime por invocación. El árbol de llamadas dispone de 30 segundos. Una llamada anidada no extiende el plazo del llamador. Cada proceso tiene límites de CPU, memoria virtual, descriptores y tamaño de archivo.

El límite de transporte no determina la capacidad de cada lenguaje. Desde
[D07E](D07E-cl-assignment-bounds.md), el backend C de CL rechaza un argumento
que no cabe completo en su almacenamiento actual (normalmente1023 bytes más
NUL) con CPF0006, antes de inicializadores/cuerpo. El llamador puede tratarlo
con MONMSG de CALL. No cambia la interfaz de argumentos nativos C/COBOL ni
implementa paso por referencia.

[D07F](D07F-cl-parameter-binding.md) preserva los argumentos CL suministrados
durante DCL, incluidos vacíos explícitos. Sólo los ausentes reciben los defaults
anteriores. Firmas ambiguas se rechazan antes de generar artefactos; no hay
conversión ni validación tipada general añadida al transporte textual.

La salida de programa se devuelve al terminar, con un máximo de 128 KiB antes de la conversión a texto y una indicación de truncamiento. Un código de salida no cero o una señal se informan como error. Esta captura no sustituye mensajes de programa, job logs, DSPF ni spool PRTF.

La desconexión completa del cliente, la pérdida de protección requerida o la parada del servicio cancelan la ejecución y terminan su grupo de procesos. El cierre de escritura del cliente permite recibir una respuesta final. Los cambios ya confirmados no se revierten. La cancelación de una consulta puede cerrar la conexión de datos y exige tratar el job como terminado para esa conexión.

## Verificación y pendientes

La integración ejecuta CL→C→COBOL con un cursor abierto por el llamador, decimales exactos sin confirmar, commit, rollback, parámetros y cambios de biblioteca. También verifica recursividad, errores y aislamiento entre sesiones. La prueba de identidad comprueba UID sin privilegios, separación del catálogo y terminación del programa y un descendiente al desconectar el cliente o detener el servicio.

Permanecen pendientes parámetros por referencia, mensajes de escape completos, activation groups, módulos y service programs, entrada interactiva de aplicaciones, límites configurables e integración de CALL con cgroups y el perfil kernel completo. El grupo de procesos no contiene descendientes que cambien deliberadamente de sesión; esta implementación no certifica aislamiento frente a programas hostiles ni cierra G07.
