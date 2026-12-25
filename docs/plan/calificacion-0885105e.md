# Linux/400 0.2.0 · Calificación local de `0885105e38a4`

Las dos imágenes superaron la instalación UEFI, el segundo arranque,
la restauración de ORDAPP en otra VM y el mantenimiento interrumpido.
**El candidato sigue en evaluación.** Los [criterios de aceptación](gates/README.md)
incluyen la recuperación de referencia, la carga de 24 horas por perfil y
la evaluación independiente de los usuarios.

## H0 y H9 · Procedencia

Se reconstruyó el código de `0885105e38a40220995450b9f7ca614ce439c839`
desde el bundle completo y se verificó su historial en un clon separado.
Al comparar nuevamente el 25 de diciembre de 2026, la rama local contenía
las cuatro puntas de GitHub, incluida `f971af5f0269` de la rama WIP.
Los cambios de este corte siguen en la rama local `linux400-cloud`.
Los informes posteriores sobre esta ejecución no cambian el commit de
los medios.

| Perfil | SHA-256 de la ISO | Kernel Alpine | Controles UEFI |
| --- | --- | --- | ---: |
| full | `9efa141f502203e64d31ecb811cb10e75386c2aa8fe17c4f9667cea55d2e85e2` | 7.3.11-0-lts | 51 |
| degraded | `68c387e2f52cdffc40a6aeec44204f3cc97f7974e29eb03da747b2371ae7b8e2` | 7.3.11-0-virt | 49 |

Se verificaron los cinco archivos de cada inventario. Coincidieron las
248 entradas de Cargo y se identificaron 42 paquetes del constructor.
Full utilizó 145 paquetes de usuario y 33 de kernel. Degraded utilizó
136 y 31. El lock incluye dependencias opcionales y de pruebas.
La [auditoría](../DEPENDENCIES.md) detalla las versiones comprobadas
y las limitaciones que mantienen abierto N08.

## H1–H6 y H8 · Recorridos instalados

| Recorrido | Resultado observado |
| --- | --- |
| A01, A11 | El menú de cada trabajo indicó su perfil efectivo. Se verificaron sesiones SSH independientes en 80×24 y 132×27, prueba de red, gestión de valores y apagado desde la TUI. Un registro creado en el primer arranque se leyó por SQL también en el segundo. |
| A02, A08 | Las sesiones establecidas observaron cambios de autoridades y revocaciones. Los dos operadores sin permiso recibieron denegaciones por CALL, SQL, cola y lectura Linux. Se verificaron transferencia de UID, listas de autorización y aislamiento de bibliotecas. |
| A03 | Se crearon y compilaron miembros CL, C, COBOL y RPG. En SEU se inspeccionaron valores locales, se corrigió un error del compilador C y se repitió la ejecución. Se verificaron DSPF y PRTF desde DDS y la ejecución de SQL en el trabajo del operador. |
| A04 | Dos trabajos de pantalla esperaron locks reales de PostgreSQL. Se verificaron los pedidos por LF y SQL, el efecto de cada confirmación y la integridad de existencias, movimientos y diario al cancelar o perder una conexión. |
| A05, A06 | La cola retenida conservó el cierre pendiente al reiniciar. MONMSG capturó el mensaje previsto. Un operador excluido no pudo contestar la consulta y el autorizado reanudó el programa una sola vez desde QSYSOPR. |
| A07 | El batch COBOL concilió ambos pedidos con las páginas del PRTF. Se probaron retención, cambio de cola, exportación con rollback y confirmación, rechazo a otro usuario y entrega única del informe al writer privado. |

El perfil full superó 188 comprobaciones en el disco de prueba con
ZFS `xattr=sa`, BTF, 25 hooks LSM y cgroups v2. La prueba sin disco
superó 180. En degraded se verificaron por separado 167 controles del
contenido de la imagen y 172 sobre el disco instalado en KVM.
La aplicación de consola y las pruebas instrumentadas de concurrencia
usan datos distintos.

Los mayores p95 por SSH entre ambos tamaños y arranques fueron 24,54 ms
de eco y 21,41 ms de navegación en full, y 21,31 ms y 20,48 ms en
degraded. Se midieron durante la instalación. Para N04 se usan las
mediciones locales bajo carga.

## H2–H5 · Ensayos complementarios

- En el entorno de desarrollo pasaron 3.373 pruebas de Rust y 776 de Python. Cada construcción
  completa pasó 3.382 de Rust y dos grupos de Python de 776 y 30.
  Se cotejaron los nombres y los recuentos del ejecutor. No se suman
  entre perfiles. Las nueve pruebas adicionales de Rust generaron
  76 archivos de servicio.
- Las 62 pruebas que la suite de desarrollo omite por requerir un entorno
  especial se localizaron por nombre. Son esas nueve de preparación,
  48 con PostgreSQL 19 y cinco con procesos nativos en Alpine. Se verificaron
  además tres pruebas de libpq. Los contenedores operaron sin red.
- En los cinco casos privados de CL se observó ejecución sin intervención,
  rechazo de suspensión durante el servicio, interrupción inmediata,
  terminación controlada con retención y escalada con demora cero. Hubo
  29 y 48 rechazos por frontera ocupada antes de aceptar las dos últimas
  solicitudes. Las pruebas distinguen `Interrupted` de `Ended`.
  Se conservan los [incidentes de las revisiones anteriores](../architecture/cl-native-control.md).
- Pasaron 198 pruebas nativas y seis de configuración. Se cotejaron sus
  registros y 62 comprobantes adicionales. CL con LLVM pasó 158 pruebas,
  construcción y Clippy estricto tras completar el SDK de GCC. Se
  verificaron 100 registros Btree entre Berkeley DB 5.3.28 y 18.1.40,
  41 pruebas de Berkeley DB y 101 de sled.
- La integración local de un UID pasó 384 controles y 19 pruebas de
  PTF y transferencia. En PostgreSQL se verificaron 77 controles de alta
  de pedidos, 115 de permisos y diario, 385 de catálogo y acceso desde
  lenguajes, y 101 de cierre concurrente. Se verificaron también 28
  controles de recuperación de trabajos.
- Los 40 trabajos sintéticos de pedidos incluyeron 11 carreras y 18
  cortes alrededor de COMMIT. Coincidieron los efectos, las identidades
  y los historiales al reabrir después de un cierre normal, una caída del
  servicio y una caída de PostgreSQL, con cuatro procesos de servicio
  sucesivos y sin reintentos de negocio.
- La serie batch estándar pasó 121 controles y la prolongada 167.
  En la segunda, dos marcas adicionales confirmaron que ambos trabajos
  superaron los 30 segundos. Para el SQL interrumpido se cotejó el PID
  de origen en WRKJOB y la transición de `Interrupted` a
  `InterruptedAcknowledged`. Se conservaron el único efecto confirmado
  y las vistas de las dos geometrías al reiniciar.

## H7 · Recuperación y mantenimiento

En cada perfil se probó una pérdida de disco de laboratorio con la
aplicación. Se rechazaron la huella y la identidad incorrectas antes
de escribir el destino. Una nueva máquina arrancó sólo con el disco
restaurado. Se cotejaron el stock, los totales, el diario, las cuentas,
las salidas y la restauración selectiva. La aplicación sobrevivió a
la interrupción de la PTF firmada, la recuperación y la reversión.
Este ejercicio funcional de A09 y A10 tiene un volumen menor que N06.

La prueba de actualización partió de los discos instalados desde
`0073ca52aa5a71a27ca2bc80748290b077024651`. Para cada perfil se
compararon tres identidades de VM. Se recuperó el nivel previo en un
disco distinto. El catálogo de comandos y el de la base pasaron de
103 y 7 a 116 y 8 con estado `CONFIRMED`. El disco anterior volvió
a iniciar con 103 y 7. Las huellas de la aplicación antes del cambio,
en el sistema actualizado y en la recuperación del anterior coincidieron
dentro de cada serie. La verificación offline se repitió sin otro arranque.

| Serie A10 | Controles | SHA-256 de `summary.json` |
| --- | ---: | --- |
| full | 37 | `67cc1082ac48cb892fbb3968702228546905e65a3da0ee2c457deb7f640d7373` |
| degraded | 35 | `892ba73b174e61e8d4ae8b8204e9eb38d631a0bba94f88e89f5e252c8884b1c8` |

### N06 · Comprobación del diario

En el primer intento full (`dr-full-rc16-1798210143`) se escribieron y
releyeron 10 GiB. Falló el ordenamiento de las imágenes al contar claves
distintas. Se agotó el espacio de temporales antes de simular la pérdida.
El SHA-256 de `recovery/application-prepare.log` es
`bfea6d4db1350e68fb9c7342379c54c383eb583a4ac04404ace3b5ec8e636dd5`.
Este intento carece de medición de RPO y RTO.

Se reprodujo el error en PostgreSQL 19.0 con 1.536 filas de 65.536 bytes,
`work_mem=256kB` y un límite de temporales de 64 MiB. Al separar la
comparación del recuento, el plan registró 1.536 búsquedas por índice
y un ordenamiento en memoria de 97 KiB. Pasaron los 58 controles locales
con los binarios de la ISO full, incluidos el rechazo de datos distintos
del mismo largo, clave ausente, imagen nula y duplicación de una imagen
válida. El informe `journal184-1798211803.json` tiene SHA-256
`60fee00f72f8d950c016539372ebc30cf01b4002434358032ed6481b7b2a40ea`.
El [ensayo de 96 MiB](../BACKUP_RESTORE.md#ensayo-de-pérdida-del-medio-con-10-gib)
permite repetir esta comprobación en una máquina de desarrollo.

### N06 · Recuperación en otra máquina

La sonda `8f2dff88d656f9dffd0229ef28c8db1aaf6dd637` repitió la
preparación desde discos vacíos de 48 GiB, con cuatro vCPU y 8 GiB
en cada arranque. Los dos ensayos conservaron los 163.840 registros,
sus imágenes y el último commit de la aplicación. El SHA-256 del
contenido ordenado fue
`7fe432d50d69d69f252f56f775cddba3e5aa3613540cf9939a4c5544dddb6983`.
Se rechazaron la huella y la identidad equivocadas antes de escribir
en el destino. Cada máquina restaurada arrancó sin el medio original.

| Ensayo | RPO en s | RTO en s | Resultado del verificador original |
| --- | ---: | ---: | --- |
| `dr-full-rc16-1798211891` | 247,797 | 870,239 | Pasó la ejecución y la revisión offline. |
| `dr-degr-rc16-1798214479` | 238,103 | 796,179 | Falló la revisión del registro de consola. |

El RPO mide la antigüedad del último commit recuperado al perder el
disco. El RTO cubre la restauración, el arranque, la aplicación, los
datos y el diario. Son ensayos de una copia en frío con límites de
900 y 3.600 segundos respectivamente.

En degraded la terminal mantuvo el sexto carácter de la fila SQL en
su celda. El lector de la sesión vio el valor completo. La búsqueda
posterior de doce caracteres en los bytes de consola falló. Ambos
archivos de resultados conservan su estado original. Las mediciones de
degraded se conservan para diagnóstico y se exige una repetición completa.

| Archivo | SHA-256 |
| --- | --- |
| full · `summary.json` | `f62a8d71e988606c0517b5e3a2e87578a973370d7c81b60b82bb6a720813d740` |
| full · `recovery/timing.log` | `757288ac1700ddee68a74479debed9a5f2499917b1a5167046370b182a93cdbe` |
| degraded · `summary.json` | `61289ec200e71c80d791881897aaa4e79e8126b1c12e542cabbcc97475b7e6ab` |
| degraded · `recovery/timing.log` | `8ff5c05ac8f3c7f6b8b2c3ee12c610737877a529dd2d41e7d0ff597c3a508837` |
| degraded · `recovery/recovered-boot.log` | `920e85561dac4fae1bf4535fbf924e0014f1665d3c3cd4bdd0868d7eb683d992` |

## H10 y H11 · Evidencia y decisiones

Se conservaron las dos ISO, los discos originales y los registros
de instalación y recuperación. Para repetir las verificaciones usar
[el procedimiento de calificación](gates/README.md) desde el commit
de los medios. Las rutas locales de esta serie parten de
`target/l400-dec24/`. Los directorios de instalación son
`full-rc16/rc-evidence/0.2.0` y `degr-rc16/rc-evidence/0.2.0`.
El índice de pruebas distingue los grupos que se ejecutaron por separado.
Las huellas identifican los resultados locales y no acreditan una firma.

| Evidencia | SHA-256 |
| --- | --- |
| Bundle del commit de los medios | `933ec72877f3ad7a3e4d008e7f61291ba0b5e7292f29fb75b7bb8df8cd4ed1d9` |
| Desarrollo, `gate.log` | `55c0f15be7adaeba7c44163fb14bfa15c9589f0dfc852c253298fac18b4df39b` |
| `full-rc16/rc.log` | `d8a451b750c39b6e4dce93c3a9f7e5e1601b40197645342e6066809eb83424c2` |
| `degr-rc16/rc.log` | `ca32105e924c9b680ffeb31de9e71f364055ee0d3a212eaa7eaa7b459d49d251` |
| `rc-proof.jIMoVEKc/suite.json` | `6c819fb7bad1e0fe35beed2792497967b3432c6318336082ff0634df599543ac` |
| `appsproof.CqlE3Qd9/evidence.json` | `50b2c12e0b60a1233ee2cd011f539a3cf3911412265d254621656cd63cb572a9` |
| `lang-review.2dp4AEBf/SHA256SUMS` | `56cb7d1de1a2e418f1f08e2e9f0bdd94636fc660df74fbe3d15d51bbc7b404eb` |
| Comprobantes de los cinco casos nativos de CL | `5a619fba64be8eb2ab29ff9b78d10a8838bb8b31be59d8c319f5ea462c70c440` |
| Primera revisión conjunta, anterior a la migración y la carga | `65a8eeae4e5cf6479d0824993c9e19e11a3e782fbb6c0b9f5417d633c70562a4` |

La planilla de N07 identifica este par de medios y tiene 32 observaciones
vacías. Para cada perfil se necesitan al menos tres participantes independientes con
experiencia en operación, programación y seguridad, al menos 90 % de tareas
sin asistencia del desarrollador y todos los recorridos críticos sin shell.

Ambos inventarios coinciden en los 16 paquetes locales sin declaración de
licencia, incluido `l400-dspf-tui`. Se requiere la decisión del titular,
la revisión de dependencias de terceros, las aprobaciones de los responsables,
la firma y la verificación por un operador independiente. Los medios
permanecen locales.
