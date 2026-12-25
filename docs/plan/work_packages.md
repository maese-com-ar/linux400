# Paquetes de trabajo y criterios de avance

La primera entrega reúne programación, operación multiusuario y recuperación
del nodo completo. El orden de aceptación sigue G00–G13 del
[plan maestro](implementation_plan.md#41-secuencia-y-gates). Se puede ensayar
un componente antes de su revisión. Esos resultados permanecen parciales
hasta integrar el mismo candidato. El responsable de cada fila es un rol
de revisión. La asignación de personas y la aprobación se registran en
[actas](gates/README.md).

## Secuencia por hito

| Paquete | Depende de | Responsable | Recursos y trabajo | Salida verificable |
| --- | --- | --- | --- | --- |
| H0 · Fuentes | Inventario F00 | Arquitectura y QA | Comparar referencias y árbol, inventariar terceros, contratos y comandos. Restaurar el bundle en un directorio vacío. | SHA recuperado, fsck limpio, auditoría de locks y procedencia, compilación desde clon y pruebas reproducibles. Revisar G00–G03. |
| H1 · Catálogo | H0 | Runtime y seguridad | Dos perfiles, un grupo y tres bibliotecas. Revisar rutas, permisos, identidad de objeto, lista y persistencia. | Repetir A02 y A08. Ninguna vía permite un efecto tras revocar la autoridad requerida. |
| H2 · Trabajos | H1 | Runtime y operación | Integrar colas, clases, límites, esperas, respuestas e historial. Inducir caída y reabrir el planificador. | A05 y A06 conservan identidad de trabajo, efectos y resultados. Los estados inciertos se distinguen de los terminados. |
| H3 · Datos | H1, H2 | Datos y QA | PostgreSQL aislado, dos operadores y observador. Inyectar fallos de escritura, transporte, disco y sincronización. | A04, A09 y N01 concuerdan en PF, LF, SQL, diario y resultado de negocio. |
| H4 · Herramientas | H1–H3 | Compiladores y experiencia | Instalar los SDK fijados, editar, compilar y enlazar CL, RPG, COBOL, C, DDS y SQL desde terminal. | A03, A06 y A07. Comparar diagnósticos, listados y resultados de llamadas positivas y negativas. |
| H5 · Aplicación | H2–H4 | Aplicaciones y QA | Instalar ORDAPP desde fuentes, operar desde dos puestos, cancelar, corregir y cerrar en batch. | A04–A07 producen saldos exactos, movimientos y totales sin duplicar el cierre. |
| H6 · Terminal | H1–H5 | Experiencia y soporte | Consola, cliente SSH aislado, dos geometrías, ayuda, confirmación, soporte y vuelta atrás. | A01, A03 y A11 completados sin shell. Queda constancia de la ruta permitida y la denegada. |
| H7 · Recuperación | H3, H5, H6 | Datos, seguridad y plataforma | Selección bajo carga, respaldo cifrado en otro medio, corrupción, pérdida del disco, restauración y actualización firmada interrumpida. | A09, A10 y N06. Comparar identidades, autorizaciones, diario, datos, inventario y arranque después de la reversión. |
| H8 · Kernel | H1–H3 | Kernel y seguridad | Medir el loader, BTF, hooks LSM, xattrs en ZFS, controles por trabajo y pérdida de protección. | A08, A11 y N02 verifican enforcement, rechazo al perder capacidad y recuperación tras IPL. |
| H9 · Medios | H4–H8 | Plataforma | Construir perfiles instalables desde un mismo árbol. Separar ISO, claves, discos de laboratorio e inventario del equipo anfitrión. | A01, A09–A11 en ambos perfiles. Verificar hashes, actualizaciones e instalación independiente. |
| H10 · Aceptación | H0–H9 | QA independiente, producto y usuarios | Ejecutar la matriz, carga de referencia y jornada con operadores. Archivar incidentes y tiempos por perfil. | Revisión G11 y G12, A01–A11 y N01–N08 con evidencia del mismo candidato. |
| H11 · Publicación | H10 | Release y operación | Revisar procedencia, soporte, compatibilidad, incidencias, restauración y procedimiento de retirada. | Acta G13 y autorización expresa para distribuir. Controlar el medio final y conservar una copia recuperable. |

## Estimación por unidades de verificación

- Por cambio de componente, comparar el canal estable y los registros oficiales,
  revisar dependencias transitivas, imágenes y paquetes nativos, actualizar los
  locks e identificar las excepciones antes de la prueba dirigida. Usar el
  [procedimiento de dependencias](../DEPENDENCIES.md). Repetir las pruebas
  afectadas por cambios de ABI o formato.
- Por candidato, reservar un checkout limpio para cada entorno de compilación
  y directorios separados para los recibos de dev, degraded y full. Comparar
  commit, versión, arquitectura, perfil efectivo y hash de cada medio.
- Por perfil instalado, probar dos arranques del disco original, un cliente
  aislado con dos terminales, restauración desde otra máquina, interrupción
  de mantenimiento y nuevo IPL. Conservar el disco inicial sin alterarlo al
  realizar las pruebas instrumentadas.
- Para N03–N05, cada medición de referencia necesita cuatro vCPU, 8 GiB de RAM,
  almacenamiento SSD y un disco de ensayo de 16 GiB. El ensayo de 24 horas
  comienza después de preparar el conjunto de datos. Informar por separado
  cualquier intervalo menor, limitación de CPU, memoria o E/S.
- Para N06, reservar un disco de 48 GiB, un destino independiente de la misma
  geometría y un tercer volumen de 32 GiB. Los tamaños son virtuales. Revisar
  la capacidad física, las copias temporales y el margen de memoria antes de
  iniciar. Aplicar los tiempos máximos de [recuperación](../BACKUP_RESTORE.md).
- Para N07, reservar los dos perfiles y una jornada de referencia con al menos
  tres participantes. Registrar los pasos y tiempos efectivos. No proyectar
  el esfuerzo ni las fechas de entrega a partir de tiempos de laboratorio.

## Reapertura

Cuando falle una prueba, conservar la primera traza, el entorno y el efecto
observado. Identificar la primera decisión afectada y repetir las pruebas
dependientes en la nueva versión. Un fallo de instalación no se compensa con
una prueba de desarrollo. Un cambio de contrato requiere revisar sus
requisitos, documentación, migración y los medios compatibles.
