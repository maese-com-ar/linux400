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

Degraded recuperó 10 GiB y verificó 163.840 registros del diario.
RPO de 201,140 s y RTO de 617,125 s, dentro de 900 y 3.600 s. Se repitió
la verificación offline del resumen con SHA-256
`f4d87bd8364c3a53ff60c85f9d75710286b7948af5d694ab138dc80aaf6dfee6`.

El intento Full `dr-full-rc18-1798229048` se interrumpió tras releer los
10 GiB y contar el diario. Faltan el evento final de verificación y el
resumen. Se conserva como incidente y se inició otro ensayo independiente
con relojes nuevos.

## Condiciones de cierre

- Comprobar en ambos perfiles la [actualización y reversión](../architecture/D13G-upgrade.md)
  desde `0073ca52aa5a`. Cotejar los niveles 103/7, 116/8 y 103/7 y la
  identidad de la aplicación en las tres etapas.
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
