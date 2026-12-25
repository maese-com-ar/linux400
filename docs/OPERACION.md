# Operación desde la terminal de Linux/400

## Elegir el modo de arranque

En la ISO se selecciona **Linux/400 Live** de manera predeterminada.
Para instalar elegí **Linux/400 Install** por su nombre. En los medios
full actuales es la segunda entrada. En dev y degraded se ofrece además
**Live PostgreSQL demo** con la tecla **D**. Esa demostración usa datos
temporales. No guarda el trabajo al apagar la máquina. En las ISO full
anteriores que todavía muestran esa opción, evitá seleccionarla.

La instalación pide una credencial nueva de `QSECOFR`. Usá la que elegiste
en ese paso al ingresar al sistema instalado. **Linux/400 Rescue** abre el
entorno de recuperación, descripto en la [guía de respaldo](BACKUP_RESTORE.md).

## Iniciar el turno

1. Ingresá en la consola local o con una [terminal SSH enrolada](architecture/ssh-terminal-entry.md).
   Verificá perfil, biblioteca y trabajo en la barra. `SESSION` muestra el
   contexto actual. `SIGNOFF` termina ese trabajo.
2. Abrí `WRKSYSSTS` y revisá el perfil efectivo, la hora y el espacio
   disponible en el catálogo y en el volumen de datos. Si aparece una alerta
   de espacio, revisá las salidas retenidas y su vencimiento antes de generar
   más listados. No borres una salida sin autorización de su propietario.
3. Ejecutá `L400OPS` directamente o entrá por `GO COMM`, opción 3.
   Se muestran el servicio de trabajos, PostgreSQL, el supervisor de la
   política del kernel, SSH, memoria disponible, carga y tiempo desde el IPL.
   `NOT CONFIGURED` indica que falta ese componente en el perfil.
   La existencia de un proceso por sí sola no certifica el perfil full.
4. Revisá los trabajos con `WRKACTJOB`, las colas con `WRKJOBQ`, los mensajes
   con `DSPMSG` y las salidas con `WRKSPLF`. F5 actualiza las vistas.
   F12 vuelve a la pantalla anterior. Usá F1 para consultar ayuda y F4 en la
   línea de comandos para completar los parámetros de una operación.

### Consultar un trabajo interrumpido

1. En `WRKUSRJOB`, seleccioná el trabajo por su número y usá la opción
   8. Con el número conocido podés abrirlo directamente. Por ejemplo,
   `WRKJOB JOB(77)`. Verificá el número, usuario, cola y comando. El PID
   corresponde al proceso nativo y puede cambiar de dueño tras su salida.
2. F11 avanza de pestaña y F12 retrocede. Consultá `Log` para ver
   mensajes y comandos, `Spool` para las salidas y `Lifecycle` para las
   observaciones de ejecución. F5 comprueba de nuevo el acceso.
   Usá las flechas, `PgUp` y `PgDn` para leer. `Home` y `End` saltan a la
   primera y a la última fila. F1 muestra la ayuda del trabajo. Cerrá la
   ayuda con F12 y el detalle con F3.
3. Si el registro indica que hay más comandos, tomá el número que
   sigue a `FROM`. Para el trabajo 77 y una página que empieza en 1025
   se usa `DSPJOBLOG JOB(77) FROM(1025) MAXENT(128)`. En la línea de
   comandos `PgUp` y `PgDn` desplazan la respuesta ya recibida sin
   repetir la orden.
4. Si aparece `Interrupted`, verificá con el responsable los registros,
   cambios confirmados, mensajes y salidas. Un plazo vencido o un
   `ENDJOB` durante SQL puede dejar efectos confirmados aunque el
   programa no haya recibido la respuesta. Tampoco una señal de
   terminación acredita que se hayan revertido los cambios.

Mientras haya dudas, dejá el trabajo pendiente y conservá su número.
El operador con autoridad `*ALL` sobre la cola puede reconocer una
interrupción ya revisada desde una sesión sin conexión SQL. Para el
ejemplo anterior, una vez comprobados los efectos, la orden es
`RCVJOB JOB(77) CONFIRM(*YES)`. Usá siempre el número verificado.
El estado sigue en `Interrupted`, el resultado pasa a
`InterruptedAcknowledged` y se libera la reserva de la clase. La orden
no reejecuta el programa ni deshace sus efectos.

### Leer la ayuda y los errores de formularios

En los formularios DSPF, si el cuadro de ayuda o validación indica
varias páginas, recorré el texto con `PgUp` y `PgDn`. La cabecera
indica la página y el total. Con `Enter` volvés al formulario sin
modificarlo. Mientras el cuadro está abierto, esa tecla no confirma el
pedido. `Esc` cancela la operación.

### Dar de alta un operador

Desde la consola local con `QSECOFR`, abrí `WRKUSRPRF`. La lista incluye el
UID, estado, vía de acceso y grupo de aplicación. Para buscar un único
perfil usá, por ejemplo, `WRKUSRPRF USRPRF(OPER01)`.

1. Pulsá F6, ingresá el nombre del operador y, si corresponde, un grupo de
   aplicación nuevo o registrado. Usá nombres distintos de hasta diez letras
   o dígitos que empiecen con una letra. Tab avanza al siguiente campo.
2. Escribí dos veces una contraseña de 12 a 128 caracteres ASCII imprimibles
   sin espacios. Enter permite revisar los datos. F12 cancela el alta.
3. Confirmá con F10 y verificá el estado `ENABLED`. Comprobá el ingreso por
   otra terminal. Para habilitar objetos usá `GRTOBJAUT` y verificá el acceso
   con ese operador. El alta da acceso local. `LOCAL+KEY` identifica a los
   operadores con clave de SSH registrada durante la instalación.

El equipo admite hasta 32 operadores además de `QSECOFR`. El alta rechaza
nombres reservados y cuentas existentes. Si el proceso se interrumpió, usá
F5 y buscá el estado `PENDING`. Repetí F6 con el mismo perfil y grupo para
completar esa alta antes de iniciar otra. Si ya se activó la contraseña, se
conserva la original. Esta opción no permite restablecerla ni borrar cuentas.

### Administrar un perfil existente

Usá `DSPUSRPRF USRPRF(OPER01)` para consultar el UID y el estado. En
`WRKUSRPRF` elegí la fila con las flechas. F12 permite volver sin aplicar
el cambio. Para confirmar, comprobá el nombre y el UID en pantalla y pulsá F10.

- F7 cambia la contraseña local de un perfil habilitado. Ingresá dos veces
  la nueva clave en los campos enmascarados. La clave de SSH queda intacta.
  El servicio recibe la operación y el UID. La contraseña pasa directamente
  de la terminal al supervisor por el canal privado de ese proceso.
- F8 bloquea nuevos ingresos o vuelve a habilitar un perfil con estado
  `DISABLED`. El bloqueo se aplica también a las nuevas conexiones al servicio.
  Las sesiones abiertas continúan. Revisalas con `WRKUSRJOB`. Para el estado
  `LOCKED`, revisá la cuenta con soporte. El producto solo revierte un
  bloqueo propio.
- F9 da de baja permanentemente un perfil `DISABLED`. Antes de confirmar,
  revisá los trabajos, las autoridades y la propiedad de los objetos. Se
  descarta la credencial de ingreso. El perfil queda `RETIRED`, sin posibilidad
  de reactivación. Su nombre y UID siguen reservados para preservar
  titularidad, pertenencia al grupo y trazabilidad. Cuenta en el cupo de 32.

En la línea de comandos, para un operador de ejemplo cuyo UID actual es 1102
se puede usar `CHGUSRPRF USRPRF(OPER01) UID(1102) STATUS(*DISABLED) CONFIRM(*YES)`.
Para habilitarlo usá `STATUS(*ENABLED)`. La baja del perfil deshabilitado
se realiza con `DLTUSRPRF USRPRF(OPER01) UID(1102) CONFIRM(*YES)`.
Estas opciones requieren un trabajo interactivo de QSECOFR sin transacción
abierta y autoridad *ALL sobre el comando, WRKUSRPRF y L400OPS. Consultá los
eventos de operación si se corta la conexión. Usá F5 para comprobar el
resultado antes de reintentar. Nunca ingreses una contraseña en un comando.

### Autoridades especiales

En `WRKUSRPRF`, seleccioná el perfil y pulsá F11. La columna Now muestra
la asignación actual y New la propuesta. Usá las flechas y la barra
espaciadora para seleccionar, F8 para quitar todas, Intro para revisar,
F10 para aplicar o F12 para cancelar. Volvé a abrir F11 si la conexión
se corta o si otra sesión modificó las asignaciones.

La lista completa sustituye a la anterior. Con `DSPUSRPRF` se obtiene la
revisión global, el UID, las asignaciones y su vigencia. Para un operador
con UID 1102 y revisión 4, la secuencia equivalente es

```text
DSPUSRPRF USRPRF(OPER01)
CHGUSRPRF USRPRF(OPER01) UID(1102) SPCAUT(*AUDIT *JOBCTL) REVISION(4) CONFIRM(*YES)
DSPUSRPRF USRPRF(OPER01)
```

Para revocar todas, indicá `SPCAUT(*NONE)` y la revisión actualizada. Sólo
QSECOFR con autoridad sobre los comandos puede reemplazar la lista. No se
admite combinar ese cambio con un cambio de estado o contraseña. Todos los
operadores empiezan sin asignaciones. Se verifican el perfil, UID, grupo
primario, pertenencia a l400users y estado de acceso en cada uso. Un bloqueo
suspende los privilegios de las sesiones en curso. Si se habilita el perfil,
vuelven a estar vigentes las asignaciones conservadas. Revocalas antes de
retirar un perfil. Una cuenta inactiva sólo admite quitar todas.

| Autoridad | Alcance interactivo, sujeto a la autoridad del comando |
| --- | --- |
| `*AUDIT` | `DSPAUD SCOPE(*CATALOG) USER(*ALL)` e historial `L400OPS OP(EVENTS)`. |
| `*JOBCTL` | `HLDJOBQ` y `RLSJOBQ` con *CHANGE en esa *JOBQ. Sólo afecta despachos. |
| `*SPLCTL` | `HLDOUTQ` y `RLSOUTQ` con *CHANGE en esa *OUTQ. El contenido sigue protegido. |
| `*SECADM` | `DSPUSRPRF` para un operador por nombre, sin acceso al perfil de consola, credenciales ni cambios. |
| `*SERVICE` | Diagnóstico de `L400OPS OP(SUPPORT)`. |
| `*IOSYSCFG` | `L400OPS OP(STATUS)` con detalle de red actual y propuesto. |
| `*SAVSYS` | `DSPSAVF` con el recibo SHA-256 y la identidad original. Salvar, restaurar o reasignar permisos sigue requiriendo al administrador. |
| `*ALLOBJ` | Reservada. Se rechaza su asignación y el servicio sigue comprobando permisos por recurso. |

Los permisos son individuales. Un grupo, programa o trabajo batch no los
hereda. La revisión es común a todos los perfiles. Cada decisión contiene
el perfil, UID y GID, el conjunto anterior y posterior, el administrador,
el trabajo y la hora. La decisión vigente se publica de forma atómica en
`/l400/.operator-authorities.json`. Antes de reemplazarla se conserva el recibo
anterior con su revisión. Ambos son privados y forman parte de la imagen
del sistema. La restauración selectiva de objetos no reasigna estos permisos.

### Administrar permisos compartidos

Para dar lectura a OPER01 en un área privada existente, con acceso a su
biblioteca, ejecutá como responsable de la lista y del objeto

```text
CRTAUTL AUTL(VENTAS)
ADDAUTLE AUTL(VENTAS) USER(OPER01) AUT(*USE) REV(1)
GRTOBJAUT OBJ(QGPL/ZONA) OBJTYPE(*DTAARA) AUTL(VENTAS)
DSPAUTL AUTL(VENTAS)
DSPOBJAUT OBJ(QGPL/ZONA) OBJTYPE(*DTAARA)
```

Comprobá el perfil, UID, destino y revisión antes de cada cambio. El ejemplo
supone que nadie más modificó la lista. Para quitar el permiso y el vínculo

```text
RMVAUTLE AUTL(VENTAS) USER(OPER01) REV(3)
RVKOBJAUT OBJ(QGPL/ZONA) OBJTYPE(*DTAARA) AUTL(VENTAS)
DLTAUTL AUTL(VENTAS) REV(5) CONFIRM(*YES)
```

Volvé a comprobar el acceso efectivo. Puede existir un permiso privado,
de grupo o público. Consultá la [precedencia y los límites de las listas](architecture/D03B-authorization-lists.md).

Para archivos PF o LF del servicio SQL, agregá `DOMAIN(*DATABASE)` a
cada operación de lista y calificá el archivo. Por ejemplo

```text
CRTAUTL AUTL(PEDIDOS) DOMAIN(*DATABASE)
ADDAUTLE AUTL(PEDIDOS) DOMAIN(*DATABASE) USER(OPER01) AUT(*USE) REV(1)
GRTOBJAUT OBJ(VENTAS/CAB) OBJTYPE(*FILE) AUTL(PEDIDOS) DOMAIN(*DATABASE)
DSPAUTL AUTL(PEDIDOS) DOMAIN(*DATABASE)
DSPOBJAUT OBJ(VENTAS/CAB) OBJTYPE(*FILE)
```

Podés hacerlo en el mismo trabajo que usaste para SQL. Si la transacción
sigue abierta, revisá los cambios y decidí si corresponde `COMMIT` o
`ROLLBACK` antes de administrar objetos, colas y autorizaciones.
`CRTOUTQ`, `HLDOUTQ`, `RLSOUTQ`, `HLDJOBQ`, `RLSJOBQ` y `CHGJOBQ`
se aplican fuera de la transacción SQL. Si falla la verificación posterior
al cambio, comprobá el estado de la cola antes de repetirlo.

Para consultar el journal durante una transacción usá `L400DSPJRN` o
`L400JRNRCV` con `OP(LIST)` u `OP(HISTORY)`. Esas consultas sólo ven
cambios confirmados. La creación y la eliminación de un receptor requieren
que primero termines la transacción.

Antes de reducir permisos, coordiná con el operador. El servicio cerrará
las sesiones SQL afectadas y se perderán sus cambios sin confirmar.

### Revisar soporte y apagar

En la consola de QSECOFR, `GO PROBLEM`, opción 6, o
`L400OPS OP(SUPPORT)` reúne los procesos, el kernel, el nivel confirmado de
PTF, las versiones del servicio, del catálogo y de la política y el espacio
disponible. Usá Av Pág para ver el resto. El resumen excluye nombres de
usuarios, direcciones de red, claves y texto libre de errores. La última
alerta proviene de los eventos de la instalación. Consultá `WRKPTF` para
identificar el software activo.

Antes de apagar, coordiná el fin de los trabajos y revisá los mensajes
pendientes. Introducí `PWRDWNSYS`, comprobá el destino y confirmá con
Enter. F12 cancela. La terminal vuelve a verificar el trabajo, el perfil
QSECOFR y la autoridad sobre el comando en el momento de confirmar.
`PWRDWNSYS OPTION(*RESTART)` solicita el reinicio ordenado.

### Recuperar un permiso después de cambiar de UID

Si el mismo operador tiene un UID nuevo, verificá el nombre y los dos
números antes de restaurar. Usá primero `DSPSAVF` con `IDENTITY(*MAPUID)`
y `MAPUSER(perfil:anterior:nuevo)`. Seguí los
[controles de identidad](BACKUP_RESTORE.md#recuperar-permisos-de-un-perfil-que-cambió-de-uid).
Si se trata de otra persona, revisá las autorizaciones por separado.

## Actualizar desde rescate

Con el servicio detenido y una copia `SAVSYS` verificada, seguí el
[procedimiento de actualización](BACKUP_RESTORE.md#actualización-con-vuelta-atrás).
Usá `UPDSYS` en la opción 4 del medio nuevo y reservá un disco vacío.
Conservá el original desconectado durante la prueba. Ante una interrupción,
retirá la réplica y recuperá el nivel anterior antes de aceptar usuarios.

## Probar un cálculo desde el editor

1. En `WRKMBRPDM`, usá la opción 2 del miembro. F22 (Mayús + F10) abre la
   depuración con el texto que ves, incluidos los cambios sin guardar.
2. En CL, C y COBOL usá las flechas para elegir una instrucción, F9 para
   poner o quitar un punto de parada y F5 para avanzar hasta esa línea.
   El signo `>` señala la próxima instrucción. F6 ejecuta una sola. Tab
   alterna entre fuente y variables. En RPG elegí primero el formato
   indicado en pantalla. F1 explica las teclas disponibles.
3. Verificá el resultado y volvé con F12. La vista previa no envía mensajes
   ni modifica objetos. Si una instrucción necesita el servicio, aislá el
   cálculo en otro miembro. Consultá los [límites de F22](architecture/D07FJ-scalar-debugger.md).
4. F14 guarda y compila el miembro. Ante un error usá F15 para llegar al
   diagnóstico y corregir la fuente. Tras la compilación, F3 y opción 16 en
   PDM llaman al programa de catálogo con tu perfil.

## Cambiar valores

En `GO DEFINE`, opción 1, o `WRKSYSVAL`, consultá los valores actuales.
Los operadores estándar tienen acceso de lectura. En la consola administrativa
seleccioná la opción 2 en un valor editable. Revisá la propuesta y usá F10
para confirmar o F12 para cancelarla. Verificá el resultado en `WRKSYSSTS`.
Si el valor cambió desde la consulta, actualizá la pantalla antes de decidir.

`QSYSNAME` identifica al sistema ante el operador. `QDATEFMT` admite ISO,
DMY y MDY. `QTIMZON` aplica un desplazamiento fijo entre -1200 y +1400 al
reloj del operador. El reloj del equipo se configura en UTC al instalar.
`QSTGLOWLMT` fija el umbral de advertencia entre 1 y 50 por ciento libre.
Las marcas de auditoría y los vencimientos siguen en UTC.

## Control de servicios y red

Para consultar `DSPLOG` o cambiar servicios, usá una sesión interactiva
QSECOFR en la consola local con autoridad `*ALL` sobre `QSYS/L400OPS`.
Terminá la transacción SQL del trabajo antes de pedir un cambio. `DSPLOG`
muestra hasta 64 eventos de operación en UTC. Para investigar un trabajo
específico usá su job log. Ante un error o respuesta perdida, revisá el
estado y los eventos antes de repetir la orden.

- `L400OPS OP(ENDSSH) CONFIRM(*YES)` interrumpe nuevas conexiones hasta
  `STARTSSH` o un IPL. Las sesiones establecidas terminan con `SIGNOFF`.
- `L400OPS OP(STARTSSH) CONFIRM(*YES)` requiere la interfaz, las claves y
  los perfiles registrados al instalar. Si falla, continuá por consola.
- `L400OPS OP(STATUS)` muestra las interfaces locales y la revisión de red
  vigente. La revisión de los valores del sistema es independiente.

### Probar una dirección

Mantené acceso a la consola local. El ejemplo usa una red de documentación.
Sustituí interfaz, dirección y revisión por las que correspondan al equipo.
Indicá una IPv4 para la puerta de enlace y el servidor DNS si hacen falta.
`*NONE` omite el recurso. El producto conserva la configuración de un
resolver ajeno y rechaza intentar reemplazarla.

```text
L400OPS OP(SETNET) IFC(ETH0) ADDRESS(192.0.2.10/24) GATEWAY(*NONE) DNS(*NONE) REVISION(0) CONFIRM(*YES)
```

1. Verificá `PENDING` y la nueva revisión. Para cancelar antes del reinicio
   usá `L400OPS OP(CANCELNET) REVISION(1) CONFIRM(*YES)` con la revisión
   que indica el equipo.
2. Apagá con `PWRDWNSYS` después de revisar las sesiones activas y volvé
   a iniciar. Comprobá `TRIAL` en `L400OPS`. Un reinicio del servicio en el
   mismo IPL mantiene la prueba. Verificá conectividad y acceso con otro
   operador antes de aceptar.
3. Con la revisión que figura en pantalla, ejecutá por ejemplo
   `L400OPS OP(ACCEPTNET) REVISION(2) CONFIRM(*YES)`. Comprobá
   `CONFIRMED` y `ACCEPTNET COMPLETED` en el historial.
4. Si falla la prueba, reiniciá desde la consola sin aceptar el cambio. El
   siguiente IPL recupera la última configuración confirmada. Si todavía no
   existía una, recupera la configuración del instalador. Verificá
   `ROLLBACK` en el historial.

La dirección se aplica en un único adaptador identificado por MAC. Cambiar
la dirección no registra claves nuevas. Si al [recuperar el equipo](BACKUP_RESTORE.md)
cambia la MAC, seleccioná la nueva interfaz desde la consola local.
