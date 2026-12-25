# Guía de comandos por rol

Usá la línea de comandos de la consola instalada o una
[terminal SSH registrada](architecture/ssh-terminal-entry.md). Los ejemplos
suponen objetos de prueba y autoridad suficiente. Sustituí nombres y números
por los que acabás de verificar. En la barra superior comprobá el perfil
efectivo, la biblioteca y el trabajo.

| Para empezar | Acción |
| --- | --- |
| Ver el menú principal y el contexto | `GO MAIN` y `SESSION` |
| Buscar las órdenes accesibles que empiezan con WRK | `WRKCMD CMD(WRK*)` |
| Leer los parámetros y la autoridad de una orden | `DSPCMD CMD(WRKUSRJOB)` |
| Pedir ayuda o completar parámetros | F1 en la vista. F4 en la línea de comandos. |
| Actualizar, cancelar o salir | F5 en vistas actualizables. F12 vuelve o cancela. F3 sale de la función según el pie de pantalla. |
| Terminar el trabajo interactivo | `SIGNOFF` |

El [catálogo 116](COMMAND_MATRIX.md) describe definiciones y parámetros.
Cada ejecución vuelve a comprobar la sesión y los permisos. Algunas acciones
requieren una pantalla de confirmación o la consola local. La variante
directa de desarrollo `l400cmd` puede tener otro alcance.

## Operación

| Tarea | Comandos y controles |
| --- | --- |
| Abrir el turno | `WRKSYSSTS`, `L400OPS OP(STATUS)`, `WRKSYSVAL` y `WRKPTF`. Revisá perfil, hora, espacio libre, procesos y nivel del último IPL. |
| Localizar un trabajo | `WRKACTJOB` y `WRKUSRJOB USER(*CURRENT)`. Opción 8 o `WRKJOB JOB(77)` para el detalle. |
| Leer el historial | F11 hasta **Log**. Para continuar en la línea de comandos, usá el valor de FROM recibido, por ejemplo `DSPJOBLOG JOB(77) FROM(1025) MAXENT(128)`. |
| Ver colas y subsistemas | `WRKJOBQ JOBQ(QBATCH)` y `L400WRKSBS`. La cola retenida impide nuevos despachos. |
| Revisar mensajes | `DSPMSG MSGQ(QSYS/QSYSOPR)`. Identificá el trabajo emisor y la consulta pendiente antes de responder. |
| Revisar salidas | `WRKSPLF JOB(77)` para las salidas asociadas. `WRKWTR` para los escritores. Comprobá propiedad, entrega y retención antes de mover o exportar una salida. |

Para retener y liberar un trabajo usá `HLDJOB JOB(77)` y `RLSJOB JOB(77)`.
Las órdenes `HLDJOBQ JOBQ(QBATCH)` y `RLSJOBQ JOBQ(QBATCH)` afectan a la cola.
Con `CHGJOB JOB(77) JOBPTY(10)` cambiás la prioridad del trabajo indicado.
Revisá el estado tras cada cambio.

**Si figura Interrupted**, conservá el número y comprobá datos, log,
mensajes y spool antes de decidir. Una cancelación puede coincidir con una
confirmación de SQL. `RCVJOB` reconoce la revisión del incidente y libera
la reserva. La confirmación mantiene el estado `Interrupted`. Seguí el
[procedimiento de conciliación](OPERACION.md#consultar-un-trabajo-interrumpido)
antes de volver a enviar un trabajo.

## Seguridad y administración

1. En la consola local de QSECOFR abrí `WRKUSRPRF`. F6 inicia el alta,
   Enter permite revisar y F10 confirma. Si ves `PENDING`, recuperá el
   [alta original](OPERACION.md#dar-de-alta-un-operador). El acceso SSH
   requiere además el registro de la clave.
2. Consultá `WRKUSRPRF USRPRF(OPER01)`. Verificá UID y estado.
   F11 abre las [autoridades especiales](OPERACION.md#autoridades-especiales).
   Se reemplaza la asignación completa al confirmar.
3. Para revisar el acceso a un área existente usá
   `DSPOBJAUT OBJ(QGPL/ZONA) OBJTYPE(*DTAARA)`.
   Si se administra por lista, revisá también `DSPAUTL AUTL(VENTAS)`.
   Aplicá el [procedimiento de permisos](OPERACION.md#administrar-permisos-compartidos)
   y comprobá el resultado con el operador afectado, incluso en su sesión abierta.
4. Con `DSPAUD SCOPE(*CATALOG) USER(*CURRENT) LIMIT(20)` consultá los
   [cambios de catálogo completados](architecture/D08D-authenticated-catalog-history.md).
   Para el diario de un archivo de PostgreSQL con autoridad `*ALL`, usá
   `L400DSPJRN FILE(ORDAPP/ORDHDR) FROMSEQ(1) MAXENT(128)`.

Consultá `DSPPOLICY SCOPE(*RUNTIME)` para el estado de la protección.
Si esperabas full y el perfil efectivo difiere, detené la puesta en servicio.
Para cambios de [valores](OPERACION.md#cambiar-valores) o de
[red](OPERACION.md#control-de-servicios-y-red) verificá la revisión actual
y los permisos de la consola antes de confirmar.

## Programación

| Paso | Acción |
| --- | --- |
| Ubicar objetos | `DSPLIBL` para el orden de búsqueda. `WRKOBJ OBJ(QSYS/WRK*) OBJTYPE(*CMD)` para buscar por nombre y tipo. |
| Editar | Abrí `STRPDM`, elegí el archivo de fuentes en PDM y usá F6 para crear un miembro u opción 2 para editar en SEU. |
| Depurar el cálculo | F22 abre la vista local. En CL, C y COBOL, F9 pone una parada, F5 continúa y F6 avanza una instrucción. En RPG elegí el formato. F12 vuelve al editor. |
| Compilar | F14 guarda y pide la compilación. F15 va al siguiente diagnóstico. Revisá el listado en `WRKSPLF`. En miembros SQL, F14 prepara la ejecución y F10 la confirma. |
| Ejecutar | Para un programa compilado, opción 16 o `CALL PGM(QGPL/HELLO)`. Consultá el enlace con `DSPPGM PGM(QGPL/BOUND) DETAIL(*BINDING)`. |
| Enviar a batch | Con un programa de prueba preparado, `SBMJOB CMD(CALL PGM(QGPL/MYPGM)) JOB(MYJOB)`. Guardá el número recibido. |
| Examinar archivos | `DSPFD FILE(ORDAPP/ORDHDR)`, `DSPFFD FILE(ORDAPP/ORDHDR)` y `DSPDBR FILE(ORDAPP/ORDHDR)` para definición, campos y dependencias. |
| Consultar datos | `DSPPFM FILE(ORDAPP/ORDHDR)` y `STRSQL`. Revisá la transacción antes de confirmar, revertir o publicar cambios de fuentes. |

La [depuración desde SEU](OPERACION.md#probar-un-cálculo-desde-el-editor)
ejecuta un cálculo local sobre el texto actual. La llamada del programa
catalogado usa el trabajo autenticado. Consultá los
[límites por lenguaje](architecture/D07FJ-scalar-debugger.md) y el
[recorrido de fuentes y resultados SQL](CONSOLE.md#desarrollo-desde-una-sesión-instalada).

## Aplicación de pedidos

En una instalación de prueba y con la biblioteca disponible para su
creación, QSECOFR puede instalar la muestra desde `GO ORDAPP`,
opción 9 y F10. Si ya existe, revisá su estado antes de actuar.
La [guía de ORDAPP](../examples/order_entry/README.md#uso-desde-la-terminal-instalada)
indica los permisos por perfil y la secuencia de cierre.

1. Con datos iniciales y un identificador libre, elegí la opción 1.
   Ingresá `RCP01`, Tab, `C1`, Tab. Bajá a `TAPE` y pedí siete unidades.
2. Enter muestra el detalle. Verificá 0,10 por unidad y 0,70 de total.
   F12 permite cancelar. Para confirmar usá `Y` y Enter.
3. Si se corta la sesión, verificá cabecera, líneas, movimientos y stock
   antes de repetir. Si cambió el precio, volvé a revisar el pedido.

## Copias, rescate y soporte

| Alcance | Procedimiento |
| --- | --- |
| Objeto | Con la transacción propia cerrada y los permisos necesarios, `SAVOBJ OBJ(QGPL/BALANCE) OBJTYPE(*DTAARA) SAVF(LUN1)`. Guardá la huella aparte. Verificá con `DSPSAVF` antes de considerar `RSTOBJ`. |
| Biblioteca de datos | `SAVLIB LIB(SAVDATA) SAVF(WEEK1)` para PF, LF, áreas y colas. Detené productores y consumidores de las colas. `RSTLIB` exige la biblioteca original vacía y las autoridades correspondientes. |
| Disco completo | En **Linux/400 Rescue**, opción 4, usá `SAVSYS` en frío y `VERIFICAR`. Separá la copia cifrada, la identidad y la huella. `RSTSYS` requiere un disco nuevo a cero, del mismo tamaño y sector, con el original desconectado. |
| Mantenimiento | Consultá `WRKPTF`. Para aplicar o retirar una PTF firmada seguí el flujo de rescate. Para cambiar de versión conservá el disco de origen hasta verificar el retorno. |
| Soporte | En la consola de QSECOFR, `GO PROBLEM`, opción 6, o `L400OPS OP(SUPPORT)`. Revisá el diagnóstico antes de compartirlo. |
| Apagado | Coordiná el cierre, revisá trabajos y mensajes. En la consola local de QSECOFR usá `PWRDWNSYS` y verificá el destino. Enter confirma y F12 cancela. |

Consultá los [requisitos de copia y restauración](BACKUP_RESTORE.md),
el [procedimiento de PTF](PTF_FORMAT.md#operación-en-el-sistema-instalado)
y la [actualización reversible](architecture/D13G-upgrade.md) antes de
intervenir. Una copia de archivos con `rsync` deja sin comprobar la
consistencia de la base, el catálogo y el arranque en otro disco.

## Referencia de desarrollo

Para pruebas directas y construcción usá la [guía de scripts](../scripts/README.md)
y la [matriz de comandos](COMMAND_MATRIX.md). La versión de esta hoja en
`1132c917e4b9` conserva el inventario histórico de V1, los comandos
propuestos y las variables de entorno del desarrollo original.
