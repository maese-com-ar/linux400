# Linux/400 · Informe de integración del 24 de diciembre

Este informe continúa los [hitos H0–H11](integracion-20261223.md). Cada
observación tiene un alcance propio. La aceptación exige repetir los casos
en un mismo candidato, de acuerdo con la [matriz](verification_matrix.md)
y el [procedimiento de revisión](gates/README.md).

## Evidencia reproducida

| Hito | Resultado observado |
| --- | --- |
| H0 | Rust 1.101.0, 30 dependencias directas y 13 locks comprobados en los registros. [Excepciones y dependencias de sistema](../DEPENDENCIES.md). |
| H1 | Dos sesiones reales distinguen áreas y colas homónimas. Se respeta el primer objeto del tipo solicitado, incluso cuando su permiso fue revocado. Se verificaron alta, cambio de credencial, bloqueo, rehabilitación y baja lógica de un operador local. En dos terminales se comprobó también la concesión y revocación por F11 en la sesión de otro operador. |
| H2 | Se probaron trabajos en cola y en ejecución, prioridad, retención, límites, reinicio del planificador y conservación de efectos. La consulta a QSYSOPR y los escapes de CL se ejecutaron con trabajos autenticados. |
| H3 | PostgreSQL 19 conserva datos compartidos por SQL y operaciones nativas. Se ensayaron transacciones fallidas de pedidos, journal y restauración sobre almacenamiento nuevo. |
| H4 | `installed_editor_probe.py` pasó nueve controles con un perfil sin privilegios. PDM y SEU permitieron crear los cuatro miembros, inspeccionar el cálculo local con F22 y llamar a los cuatro programas compilados. También se corrigió un error de C y se probaron DDS, SQL y la deduplicación de spool. [Límites de la depuración](../architecture/D07FJ-scalar-debugger.md). |
| H5 | Dos terminales de ORDAPP compartieron stock y precios. El cierre batch usó un programa COBOL y un PRTF con recibo verificable. El flujo de consola de 3,20 es una prueba distinta. |
| H6 | En UEFI se observaron el acceso local y dos canales SSH privados de terminal, 80×24 y 132×27, con trabajos separados y salida controlada. El diagnóstico de red, cambio a prueba, confirmación y reversión tienen controles propios. |
| H7 | Se probó SAVSYS cifrado y el arranque del sistema restaurado en otra máquina virtual tras perder el disco del ensayo. La aplicación conservó datos y journal. Se interrumpió la aplicación de una PTF firmada y se verificó su retirada tras otro IPL. Aparte, pasaron las pruebas de restauración selectiva de área y PF, y de una biblioteca PF/LF. [Alcance y condiciones](../BACKUP_RESTORE.md). |
| H8 | Se observaron 25 hooks de BPF LSM, BTF, catálogo ZFS con `xattr=sa` y controladores de cgroups v2 por trabajo. Se probó revocación sobre un descriptor ya abierto. |
| H9 | Las pruebas incluyeron arranque desde el medio, instalación en blanco y dos arranques desde disco. Las pruebas de desarrollo posteriores a una imagen se conservan separadas. |
| H10 | El revisor de candidato coteja los dos perfiles, la revisión de origen, las sumas y los registros de terminal, mantenimiento, aplicación, recuperación y migración. El acta de jornada parte vacía. El software no certifica por sí solo la intervención humana. |
| H11 | La rama de trabajo y las copias recuperables permanecen locales. No hubo promoción ni publicación. |

## Identificación de las pruebas

- El primer ensayo de instalación y recuperación del perfil full salió del commit `0073ca52`.
  La ISO tiene SHA-256 `d4c1ffa3079b0f0d158b5c2d1cdeccdc78dec708cfe6f7f6b60248cb90e75ffe`.
  La prueba del medio registró 90 controles en snapshot y 180 sin disco.
  El ensayo con pérdida de medio se hizo sobre discos virtuales descartables.
  En esa imagen se observaron los controles del kernel, el arranque por SSH,
  la recuperación con ORDAPP y el ciclo de PTF. Se ensayó la revocación de
  permisos individuales. Las listas de autorización se añadieron después.
- Las pruebas posteriores de perfiles en dos geometrías, el editor, la
  recuperación de un UID cambiado, las listas en PostgreSQL y el control de
  colas en el trabajo que abrió SQL se hicieron sobre instalaciones aisladas
  de desarrollo. Se ensayó la migración de definiciones de comandos de 103 a
  114 con metadatos reales. El [ensayo de actualización y retorno](../architecture/D13G-upgrade.md)
  exige además el arranque desde el disco de reemplazo y el retorno
  independiente al original.
- En el entorno de desarrollo pasaron 420 pruebas de la TUI y 233 del
  conjunto Python del proceso de entrega. El ensayo PostgreSQL 19 de
  journal y receptores completó 108 comprobaciones. Se contrasta el
  actor almacenado con el rol retenido incluso después de que termina
  el proceso de la sesión. Los cambios sin confirmar quedan fuera de
  las consultas del diario.
- La [cabecera del SDK C para servicios](../architecture/D07DO-service-package.md)
  se comprobó en un contenedor de desarrollo sin red. Se preparó un
  proveedor C de ensayo con el compilador instalado. Dos usuarios
  verificaron el contrato, un rechazo por firma y la revocación de acceso
  con un directorio de enlace. La comprobación no ejecuta el proveedor.
- Las pruebas de componentes usaron procesos y cuentas de ensayo en entornos
  aislados. Se documentan por separado las [condiciones de carga](../architecture/installed-capacity.md).
  Un ensayo de menos de 86.400 segundos no cierra N05. Para N06 se cuentan
  10 GiB lógicos, el último commit, la pérdida y la verificación íntegra
  tras restaurar en otro equipo.
- Las pruebas de una revisión anterior no actualizan la evidencia de un
  commit posterior. Las credenciales, las claves privadas y los medios
  recuperables no se incorporan a Git.
