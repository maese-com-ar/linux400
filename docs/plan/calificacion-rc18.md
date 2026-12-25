# Linux/400 0.2.0 · Calificación de RC18

La [identidad del candidato](gates/jornadas-rc18.md#antes-de-empezar) es
`0be8d35fa85e`. El revisor de `d0ca2c74b665` añade el diagnóstico por
ronda. Las sondas instaladas, las imágenes y los límites siguen iguales.
Se conservan por separado los [resultados de la revisión anterior](calificacion-0885105e.md).

## Comprobaciones de origen

El índice de las suites de desarrollo y ambos medios tiene SHA-256
`b51d1eb9199faabb44420b2cc8e795ede773e503158ff51aaf1a0e4d9d500c3d`.
Se contrastaron las tres huellas de los logs y las ocho referencias del
índice de evidencias. Los recuentos de cada ejecución se solapan.

| Ejecución | Rust | Python | Controles de instalación UEFI |
| --- | ---: | ---: | ---: |
| Desarrollo | 3.377 | 778 | No aplica |
| Full | 3.386 | 778 y 30 | 51 |
| Degraded | 3.386 | 778 y 30 | 49 |

Las suites de Rust marcan 62 casos que requieren un entorno especial.
El índice distingue nueve de preparación, 48 con PostgreSQL y cinco
de procesos nativos en Alpine. En el revisor pasaron además 91 pruebas
de protocolos de instalación, recuperación, actualización, capacidad,
dependencias y aceptación.

## Revisión funcional

Las instantáneas instaladas contienen 188 controles en Full y 172 en
Degraded. Comparten 167 descripciones. La tabla relaciona observaciones
con los [requisitos](requirements.md) para la revisión de responsables.
Cada fila requiere cotejar también las condiciones de rechazo de la
[matriz de verificación](verification_matrix.md).

| Requisitos | Evidencia del candidato | Revisión de aceptación |
| --- | --- | --- |
| R01–R04 y N02 | Dos terminales, identidad del trabajo, permisos, listas y revocación. En Full se invalidó el acceso al objeto ZFS ya abierto. | A01–A03, A08 y denegación. Revisar por separado los límites de Degraded. |
| R05–R06 | Cola retenida tras IPL, historial, MONMSG, mensajes de operador y restauración de colas FIFO y por clave. | A05, A06, bloqueo y error de programa. |
| R07 y N01 | El registro escrito por la interfaz de archivos se leyó por SQL en dos IPL. Cancelar operaciones de pedidos conservó cabecera, detalle, existencias, movimientos y diario. | A04 y A09. Contrastar el último cambio confirmado con el recuperado. |
| R08–R10 | Herramientas de fuentes y depuración, llamadas nativas, DDS y pedidos con dos trabajos de pantalla. | A03 y A04. Revisar el alcance de cada lenguaje y los diagnósticos. |
| R11–R12 | Conciliación de páginas y totales, retención, exportación, reanudación y apagado desde la consola. | A05, A07 y A11. Confirmar que una reconciliación evita entregar dos veces. |
| R13–R15 | La huella de ORDAPP coincidió antes del respaldo, en el disco restaurado y tras revertir la PTF. Se usaron medios distintos por perfil. | A09, A10, pérdida del disco y corte de mantenimiento. Evaluar aparte N06 y la migración de catálogo. |

## Recuperación de referencia

Los dos perfiles recuperaron 10 GiB en un disco vacío, arrancaron desde
otra VM con firmware UEFI limpio y compararon los 163.840 registros con
el diario. Ambos rechazaron la clave incorrecta y el comprobante alterado.
La huella de los datos antes y después coincidió en las cuatro lecturas
(`7fe432d50d69d69f252f56f775cddba3e5aa3613540cf9939a4c5544dddb6983`).

| Perfil | Controles | RPO (máx. 900 s) | RTO (máx. 3.600 s) |
| --- | ---: | ---: | ---: |
| Full | 25 | 425,567 s | 1.032,786 s |
| Degraded | 23 | 201,140 s | 617,125 s |

Se verificaron los dos resúmenes offline y se recalcularon los tiempos
desde el último commit, la pérdida y la verificación final. El primer
intento Full `dr-full-rc18-1798229048` se interrumpió tras contar el diario.
El resultado de la tabla corresponde exclusivamente a la repetición
completa con instalación, discos y relojes nuevos.

## Actualización y retorno

Se [actualizó](../architecture/D13G-upgrade.md) cada perfil desde
`0073ca52aa5a`. Tres máquinas independientes registraron los niveles
103/7, 116/8 con estado `CONFIRMED` y 103/7 tras restaurar el nivel
anterior. La huella de ORDAPP coincidió en las tres etapas de cada perfil.
Pasaron 37 comprobaciones en Full y 35 en Degraded, con revisión offline.

| Ensayo | SHA-256 de `summary.json` |
| --- | --- |
| N06 Full | `30690c288c072d0a08b36964b6c6a81a819107d8ec5b11ffe081377b8104c3db` |
| N06 Degraded | `f4d87bd8364c3a53ff60c85f9d75710286b7948af5d694ab138dc80aaf6dfee6` |
| A10 Full | `6d8b4affe9d80de3245d3216faebac89dbb4b2c551df9755763d449d70e98837` |
| A10 Degraded | `56b63a2b98caf46dfd2c4112c4f35623d3df67735c9733e387e938ec8d43d5de` |

La primera revisión conjunta con estos cuatro expedientes produjo el
informe `882c618feaf0fba56451e4491ed102ce819ed379c47bf64de8cfebe7336d8c79`.
El código 1 corresponde a los pendientes de carga, licencias, dependencias
y jornada de usuarios.

## Capacidad y latencia iniciales

Cada perfil sostuvo la carga de referencia durante 600 segundos tras
preparar un millón de registros y mil salidas en SSD. Se comprobaron 20
sesiones simultáneas, 10 trabajos batch y 39 transacciones por perfil,
30 confirmadas y nueve revertidas. Para las terminales se muestra el mayor
p95 local entre 80×24 y 132×27. Las sesiones SSH se miden por separado.

| Perfil | Eco | Navegación | Consulta por clave | Listado |
| --- | ---: | ---: | ---: | ---: |
| Full | 2,60 ms | 2,79 ms | 82,03 ms | 49,75 ms |
| Degraded | 2,53 ms | 2,28 ms | 72,28 ms | 24,53 ms |
| Límite p95 | 100 ms | 100 ms | 1.000 ms | 1.000 ms |

Las dos ejecuciones y sus verificaciones offline pasaron. SHA-256 de
`RESULT.json` en Full y Degraded, respectivamente:

- `d4e2b2a8c442f4185cf3d3bae941dd0ece712db67adb5de293f108ce0a06ed88`
- `19ad9b6f1995576e7c7d013569c9085cfbc52ab7e855f5b5c92a0050c59e79de`

La revisión conjunta de ambas series abreviadas
(`4e1d29f9c6ea9eeb5d6a0b0a92dc30cf7d13e907389a961bdd716de1a31cce90`)
confirmó N03 y N04 para estas mediciones. N05 exige otra ejecución por
perfil. La evaluación de 24 horas vuelve a medir N03 y N04 con su propia
serie completa.

## Preparación de la jornada y ensayo privado sin conexión

La revisión de 600 segundos permitió [preparar la entrega de laboratorio](../ENTREGA.md)
con ambos medios, los manuales y las fuentes de ORDAPP. Se volvieron a
comprobar los diez archivos de los dos inventarios y las huellas de
los manuales, las notas y el informe. Dos construcciones del verificador
portátil produjeron archivos idénticos. Pasaron 22 pruebas de inventario,
preparación y planilla, incluidas cinco ya contadas entre las 91 de protocolos.

| Archivo | SHA-256 |
| --- | --- |
| Declaración privada `RELEASE` | `5656c6b1d842117bd64a5802731fbf4805ba6296aeb4a537c2576b98ad6bfeaf` |
| Verificador portátil | `94f71734ab1f3583fb41bff3430ef6dca93131831160a471c3701ef4c85896b9` |
| Planilla HTML en blanco | `e1ec7b6b56773621e8b67a73abf73cab3f8a355d185bacfa96070afbe2156598` |

La declaración conserva los seis pendientes del informe, el estado
`UNSIGNED` y la publicación `NOT_AUTHORIZED` en el comprobante de
preparación. Al incorporar las series de 24 horas o la jornada real,
volver a generar el informe, las notas y la entrega en destinos nuevos.
No reutilizar esta declaración para una revisión posterior.

## Condiciones de cierre

- Para [N03–N05](../architecture/installed-capacity.md) conservar por separado
  el diagnóstico de 600 segundos y la carga de 86.400 segundos por perfil.
  Exigir verificación offline, latencias dentro de presupuesto y revisión
  de la serie de recursos. Registrar también los intentos fallidos.
- Completar las [jornadas N07](gates/jornadas-rc18.md) con usuarios independientes.
  El formulario inicial queda en blanco hasta reunir las observaciones.
- N08 conserva [29 restricciones](../DEPENDENCIES.md#restricciones-transitivas).
  El titular debe determinar la licencia, los textos y avisos correspondientes
  a los 16 paquetes locales sin declaración de los dos inventarios.
  Se trata de los compiladores c400c, clc y cob400c, l400, l400-dspf,
  l400-dspf-tui, l400-ebpf, l400-ebpf-common, l400-format-bindings,
  l400-format-file, l400-loader, l400-prtf, l400-rpg-frontend,
  l400-source-tools, l400-sql-session y os400-tui.
- Repetir la [revisión conjunta](gates/README.md) con los originales de cada
  control. Documentar los incidentes y someter la evidencia a los responsables.
  Cualquier cambio de medio requiere recalificar el nuevo par.
