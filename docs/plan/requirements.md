# Requisitos de aceptación de Linux/400

Este documento desglosa la [primera entrega](implementation_plan.md#2-alcance-de-la-distribución-objetivo)
para revisión por producto, operación y QA. Todos los criterios R01–R15,
N01–N08 y A01–A11 son obligatorios. Cada fila describe un resultado exigido.
Su estado se registra en la [matriz de verificación](verification_matrix.md).
Las brechas siguen abiertas aunque un ensayo parcial termine correctamente.

## Usuarios, pantallas y evidencia

Se trabaja en una instalación de prueba sin datos de terceros. Identificar
cada medio por SHA-256 y commit. Para comparar los dos perfiles instalados,
usar la misma revisión y conservar la traza de cada uno por separado. Registrar
rol, pasos, tiempo, teclas, ayuda externa, uso de shell, resultado observado y
referencia a la evidencia. Omitir contraseñas, claves, SQL sensible, datos
personales y contenido privado de salida.

| Rol | Inicio y recorridos esenciales | Límite que debe comprobar |
| --- | --- | --- |
| Operación | Sign On, menú, WRKSYSSTS, WRKACTJOB, WRKJOBQ, DSPMSG, WRKSPLF, SIGNOFF | No accede al historial privado ni cambia la red sin autorización. |
| Seguridad | Consola local, WRKUSRPRF, GRTOBJAUT, DSPOBJAUT, RVKOBJAUT, DSPAUD | No asigna grupos del sistema ni reutiliza una sesión o confirmación de otro trabajo. |
| Programación | STRPDM, WRKMBRPDM, STRSEU, compilación, diagnóstico, CALL y STRSQL | Rechazar compilación o enlace incorrecto sin sustituir el programa válido. |
| Aplicación | Menú de pedidos, búsqueda, mantenimiento, confirmación y cierre | El segundo operador no puede consultar ni exportar una salida privada. |
| Soporte | Estado, DSPLOG, soporte, verificación de copias, WRKPTF e IPL | El diagnóstico omite secretos. Un medio o paquete no confiable no debe cambiar el sistema. |

Desde una pantalla de 80×24 y otra de 132×27 probar F1 para ayuda,
F4 en la línea de comandos para parámetros, F5 en vistas actualizables y
F12 para volver o cancelar. Registrar las teclas disponibles en cada vista,
la posición tras volver y el mensaje de una operación denegada. Comprobar la
salida local y dos sesiones SSH independientes. La administración restringida
a la consola se prueba localmente y se verifica su denegación remota.

## Contrato funcional

Las referencias funcionales y fases proceden de las secciones 2, 6, 8 y
[11 del plan maestro](implementation_plan.md#11-referencias-de-semántica).
Los nombres y parámetros de Linux/400 aparecen en la [matriz de comandos](../COMMAND_MATRIX.md).
Los componentes técnicos son propios del proyecto.

| ID | Fase | Resultado verificable | Prueba negativa o de recuperación | Caso |
| --- | --- | --- | --- | --- |
| R01 | F04, F07, F08 | Autenticar, identificar sesión, navegar menú y opciones por fila, pedir ayuda, cancelar y salir en ambas geometrías. | Cortar la conexión y rechazar identidad, perfil o canal inválidos sin acceso alternativo. | A01, A03, A11 |
| R02 | F04 | Resolver tipo, nombre y biblioteca, cambiar lista y biblioteca actual, observar identidad, atributos, miembros y dependencias. Aislar QTEMP. | Un objeto distinto de igual nombre no recibe la operación. Denegar el primer candidato autorizado por tipo no habilita uno posterior. | A02, A03 |
| R03 | F04 | Crear perfiles y grupos, asignar propiedad, acceso público, individual, colectivo, listas y autoridades especiales. Identificar actor y resultado. | Revocar en dos sesiones y con un descriptor abierto. Rechazar suplantaciones y controlar cada vía de acceso. | A02, A08 |
| R04 | F04, F07 | Compartir parámetros, valores por defecto, validación, mensajes y ayuda entre línea, programa y F4. | Rechazar parámetros duplicados y mal formados antes del efecto. Verificar diagnóstico y escape. | A03, A06 |
| R05 | F05 | Identificar cada trabajo, cola, clase, descripción, límite, prioridad, subsistema, estado e historial. | Retener, liberar y terminar. Al reiniciar, distinguir pendientes de efectos inciertos y evitar duplicados. | A05, A06 |
| R06 | F05 | Enviar mensajes de programa y operador, contestar QSYSOPR, mantener área y cola de datos y respetar espera. | Respuesta ajena o duplicada rechazada. Vencer espera sin consumir el registro siguiente. | A05, A06 |
| R07 | F06 | Usar SQL y registros sobre los mismos PF y LF, miembros, tipos, claves, bloqueos, diario y transacción. | Rechazar duplicados y desbordes. Interrumpir cada fase y comprobar rollback, reapertura y confirmaciones previas. | A04, A09 |
| R08 | F07 | Crear, editar, compilar y depurar miembros. Llegar a la línea del error desde el listado y corregirla. | Detectar fuente, firma, módulo o identidad desactualizados antes de publicar o ejecutar. | A03 |
| R09 | F07 | Ejecutar CL, RPG, COBOL, C y SQL dentro del flujo de ventas y conservar el trabajo del llamador. | Rechazar operaciones fuera del subconjunto, errores de enlace, argumentos incompatibles y recursos caducados. | A03, A04 |
| R10 | F07 | Editar formularios y subfiles DSPF desde el programa, validar campos y generar páginas y totales PRTF. | Cancelar sin guardar. Rechazar formato o secuencia de pantalla obsoletos. | A04, A07 |
| R11 | F05, F07 | Consultar, retener, mover, liberar, exportar e imprimir salidas. Controlar writer y vencimiento. | Rechazar acceso ajeno y borrado prematuro. Resolver entrega incierta sin duplicar. | A05, A07 |
| R12 | F08 | Consultar recursos, espacio, valores, red, servicios y eventos. Confirmar cambios y apagar desde consola. | Detectar poca capacidad, revisión obsoleta y red sin confirmar. Restaurar la red anterior en el siguiente IPL. | A01, A05, A11 |
| R13 | F09, F10 | Guardar bajo carga controlada, comprobar integridad y recuperar objetos, bibliotecas y sistema en otro equipo. | Rechazar copia alterada, identidad incompatible y destino ocupado. Demostrar pérdida del medio, remapeo autorizado, dependencias y diario. | A09 |
| R14 | F09, F10 | Validar procedencia, firmas, requisitos, inventario y migración. Aplicar y confirmar tras IPL. | Rechazar firma o versión incorrecta. Interrumpir cada cambio y recuperar o revertir con inventario y datos verificados. | A10 |
| R15 | F10, F13 | Construir desde fuentes identificadas, instalar en blanco, actualizar, iniciar servicios y operar sin checkout. | La pérdida de una capacidad revoca el estado full. El operador obtiene explicación y acción de recuperación. | A01, A10, A11 |

## Lenguajes y aplicación

Para F07 se adoptan los mínimos de la sección 2.2 del plan. Probar las
operaciones sobre fuentes catalogadas. Registrar ubicación y explicación
para una construcción rechazada en cada lenguaje.

- CL controla parámetros tipados, expresiones, condiciones, bucles, procedimientos,
  ejecución de comandos, CALL, MONMSG, mensajes, batch, archivos, áreas y colas.
- RPG IV usa formato libre y el subconjunto fijo documentado, estructuras,
  indicadores, procedimientos, decimales, CHAIN, SETLL, READ, READE, escritura,
  actualización, borrado, pantallas, impresión y SQL embebido.
- COBOL usa GnuCOBOL, registros de Data Division, decimales exactos,
  control de flujo, CALL, acceso secuencial e indexado, formatos y SQL embebido.
- C usa c400c, headers y ABI del runtime. Verificar llamada desde otros
  lenguajes, permisos, entradas y salidas, mensajes y errores de compilación.
- SQL incluye DDL, DML, restricciones, joins, filtros, orden, agregaciones,
  parámetros, cursores y transacciones interactivas y embebidas. Contrastar
  cada resultado monetario con el obtenido por la interfaz de registros.
- DDS incluye PF, LF, selección, claves duplicadas y compuestas, DSPF con teclas,
  campos, indicadores y subfiles, y PRTF con formatos, páginas y totales.
  Comprobar el enlace de módulos, *PGM, *SRVPGM y directorios, la firma
  importada y el ciclo de vida de los recursos tras éxito, fallo y cancelación.

En ORDAPP instalar fuentes y datos de prueba. Buscar el cliente C1 por LF.
Con precio 0,10 y stock inicial de 100 unidades de TAPE, tramitar dos pedidos
de 7 y 5 unidades. Los importes son 0,70 y 0,50. Verificar saldo 88 y dos
movimientos, independientemente del orden de confirmación. Duplicar la clave,
provocar un error entre cabecera, detalle y stock, y revocar el permiso antes
de un commit. Conservar saldo, movimientos y pedidos ya confirmados. Verificar
la revisión del pedido, el cierre y su salida paginada por separado. No
confundir los importes del ensayo de consola con los de esta concurrencia.

## Criterios no funcionales

| ID | Resultado exigido y evidencia |
| --- | --- |
| N01 | Pérdida cero de commits confirmados ante caída dentro del contrato de durabilidad. Ausencia de cambios parciales. Incluir pruebas de sincronización, errores de almacenamiento y reinicio. |
| N02 | Cero operaciones indebidas en la matriz de acceso. Confrontar permisos, eventos, revocación y ausencia de secretos en registros y soporte. El administrador del host pertenece a la base de confianza. |
| N03 | VM x86_64 con KVM, 4 vCPU, 8 GiB, SSD, 20 sesiones simultáneas, 10 trabajos batch, 1.000.000 de registros y 1.000 salidas. Guardar inventario y medidas. |
| N04 | Con N03, p95 local de eco y navegación hasta 100 ms y de consulta indexada y listado hasta 1.000 ms. Separar las mediciones SSH. Verificar progreso y cancelación de operaciones largas. |
| N05 | 86.400 segundos de carga mixta tras preparar N03. Comprobar integridad, efectos únicos, ausencia de bloqueo y crecimiento de recursos según el [protocolo de carga](../architecture/installed-capacity.md). |
| N06 | Para desastre, 10 GiB lógicos, RPO hasta 900 s y RTO hasta 3.600 s. Comparar todos los registros y el diario, la hora del último commit y el arranque en otro equipo. Para caída del servicio rige N01. |
| N07 | Al menos tres personas con experiencia AS/400 o IBM i que cubran operación, seguridad y programación. Lograr al menos el 90 % de las tareas sin asistencia del desarrollador y el 100 % de recorridos críticos sin shell. La ayuda integrada está permitida. |
| N08 | Relacionar requisitos, responsables, decisiones, pruebas reproducibles, versiones, procedencia, actualización y recuperación del contrato anterior declarado compatible. |

## Límites de la entrega

El perfil dev comprueba lógica aislada. Degraded exige instalación con la
limitación visible. Full exige BTF, BPF LSM, ZFS persistente con xattr=sa,
cgroups v2 y pruebas de pérdida y recuperación de la protección. Un resultado
de un perfil no se traslada automáticamente a otro. Los formatos son los de
Linux/400, sin promesa de compatibilidad binaria ni de fuentes arbitrarias IBM.
Los clientes R16 y R17 se conservan en el [backlog](future-client-features.md).
