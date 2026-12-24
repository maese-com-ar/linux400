# Operación desde la terminal de Linux/400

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
