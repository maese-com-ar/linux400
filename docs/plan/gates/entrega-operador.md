# Linux/400 · Notas y guía de operación

Estado de esta copia de trabajo **pendiente de aceptación**. Antes de
entregarla, completar los datos de esta versión y retirar esta instrucción.
Las notas verificadas deben permitir trabajar sin acceder al repositorio.

| Dato de versión | Registro del responsable |
| --- | --- |
| Versión, commit, nivel inicial de PTF y cambios | Pendiente |
| Medio full, SHA-256, hardware comprobado y restricciones | Pendiente |
| Medio degraded, SHA-256, controles ausentes y usos admitidos | Pendiente |
| Versiones de origen admitidas y procedimiento de retorno ensayado | Pendiente |
| Incidencias conocidas y alcance de los lenguajes | Pendiente |
| Licencias, avisos y acceso a fuentes de componentes | Pendiente |
| Autorización, canal de avisos y período de soporte | Pendiente |
| Responsables y suplentes de operación, guardia y seguridad | Pendiente |
| Retención de copias, receptores de journal, auditoría y spool | Pendiente |
| Frecuencia de restauración de prueba y último resultado | Pendiente |

## Antes de instalar

Comprobar la entrega con el verificador recibido por el canal de confianza.
Comparar los identificadores de los medios y la plataforma con el registro
autorizado. Si falta una comprobación, conservar el original y consultar a
soporte. La carpeta de cada perfil incluye `SHA256SUMS`, una ISO, el
cargador EFI, el kernel, el initramfs y el inventario de componentes en
`artifacts`. Usar la ISO del perfil autorizado. El perfil de desarrollo
sirve para pruebas de componentes.

El perfil full exige BPF LSM activo, BTF, cgroups v2 y catálogo ZFS con
`xattr=sa`. El perfil degraded anuncia las capacidades ausentes. Si el
perfil al arrancar difiere del previsto, detener la puesta en servicio.

## Instalación en disco vacío

1. Separar discos con datos y copias. Arrancar en UEFI x86_64 y elegir
   **Linux/400 Install**. Identificar el disco por nombre y tamaño. Si hay
   ambigüedad, cancelar. Escribir `INSTALL` únicamente para confirmar el
   borrado del disco vacío autorizado.
2. Elegir y repetir la clave de QSECOFR. Verificar la hora UTC. Crear
   operadores personales y configurar los accesos remotos necesarios según
   `docs/architecture/ssh-terminal-entry.md`. Registrar por separado la
   clave pública del equipo para comprobarla en la primera conexión.
3. Al terminar, elegir P, retirar la ISO y arrancar sólo desde disco.
   Ingresar en la consola, comprobar el perfil en la barra, abrir
   `WRKSYSSTS` y consultar `WRKPTF`. Verificar el ingreso de otro operador
   y el acceso a la biblioteca prevista. Cerrar su sesión con `SIGNOFF`.

## Durante el turno

- **Operación**. Revisar `WRKACTJOB`, los mensajes de QSYSOPR, las colas de
  trabajos y las salidas. Ante una espera, identificar el titular y el
  último efecto confirmado antes de liberar o volver a enviar un trabajo.
  Ver `docs/OPERACION.md` y `docs/CONSOLE.md`.
- **Seguridad**. Usar las instrucciones de perfiles y permisos de
  `docs/OPERACION.md`. Confirmar con otra sesión el efecto de una concesión
  y de su revocación. Registrar el resultado sin contraseñas ni datos de
  clientes. Conservar los identificadores de objeto y trabajo.
- **Programación**. Revisar los comandos y formatos con F1 y F4.
  Los README de `examples/order_entry` y `examples/order_close` acompañan
  las fuentes de la aplicación. Usar datos de ensayo aislados para verificar
  la entrada de pedidos, totales, movimiento de stock y un único informe
  de cierre. Conservar la evidencia de compilación y de corrección de
  errores. F5 actualiza, F12 cancela o regresa y F3 sale de la función.

## Recuperación, mantenimiento y soporte

- Revisar espacio, estado de los trabajos y último commit comprobado.
  Ejecutar las copias y la restauración selectiva según las secciones
  vigentes de `docs/BACKUP_RESTORE.md`. Para recuperar un disco, usar
  **Disco completo desde la consola de rescate**. Conservar identidad,
  huella y copia cifrada por separado. Nunca encender a la vez dos equipos
  con las identidades clonadas. La referencia histórica de Phase 4 queda
  fuera del procedimiento operativo.
- Guardar copias y journal fuera del disco protegido. Antes de vencer una
  generación, confirmar que otra generación completa, sus receptores y las
  claves correspondientes se pueden restaurar. Registrar en cada ensayo
  el último commit perdido o recuperado, tiempo hasta volver a operar,
  autoridades, stock, diario y salidas. Repetir después de actualizar el
  sistema o cambiar claves de recuperación y con la frecuencia acordada.
- Ante un aviso de seguridad comprobar en `WRKPTF` los niveles afectados.
  Seguridad valida el origen y revocaciones. Operación ensaya el cambio
  y la vuelta atrás en una copia. Seguir `docs/PTF_FORMAT.md` desde rescate.
  Para actualizar la aplicación consultar `docs/architecture/D13G-upgrade.md`.
  Conservar intacto el disco de origen hasta verificar el reemplazo.
- Para rotar una clave de distribución, validar la nueva huella por el
  canal independiente y ensayar la nueva firma antes de retirar la anterior.
  En caso de compromiso revocar la clave, aislar entregas afectadas y volver
  a verificar desde una fuente confiable. Las políticas de PTF y los
  destinatarios de copias se administran por separado.
- Si falla el IPL, el acceso o una actualización, conservar el primer fallo.
  Obtener versión, perfil, nivel y estado mediante `GO PROBLEM`, opción 6,
  cuando la consola esté disponible. Entregar sólo el diagnóstico revisado
  al responsable de guardia. No enviar claves, respaldos ni discos crudos.
  Coordinar el cierre del turno y usar `PWRDWNSYS`.

El operador que realiza la recepción registra los pasos ejecutados sin
ayuda del constructor y cualquier instrucción que faltó. Las excepciones
de seguridad, pérdida de datos o imposibilidad de recuperación impiden
aceptar la entrega hasta repetir la prueba afectada.
