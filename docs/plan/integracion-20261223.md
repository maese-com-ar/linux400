# Linux/400 · Integración y aceptación por hitos

Corte local del 23 de diciembre de 2026 sobre `f971af5`. La primera entrega
requiere desarrollo, operación multiusuario y recuperación completos. Los
hitos permiten comprobar avances por separado. La entrega exige cerrar
todos los criterios aplicables del [plan maestro](implementation_plan.md),
incluida la experiencia de operador. No hay fechas de entrega asignadas.

## Criterios de cierre

| Hito | Evidencia de este corte | Prueba exigida para cerrar |
| --- | --- | --- |
| H0 · Base reproducible | Rust 1.100.1, locks, catálogo de comandos v101, pruebas independientes y de instalación. | Construir desde un checkout limpio, repetir controles y resolver o documentar excepciones de dependencias. |
| H1 · Objetos y autoridad | Pruebas de usuarios reales, autoridades, revocación y visibilidad de QTEMP. | A02/A08, misma matriz de acceso por comandos, programas, SQL, TUI y ruta directa en la plataforma instalada. |
| H2 · Trabajos | Pruebas de cuotas, cola, historial, espera, suspensión y reanudación con procesos reales. | A05/A06, ejecución programada persistente, finalización, liberación verificable, recursos por trabajo y reinicio sin duplicar efectos. |
| H3 · Datos | PostgreSQL conserva la transacción del llamador en CALL nativo y diferencia rechazo local, error del servidor y pérdida de conexión. | A04/A09, concurrencia, journal y recuperación coherente de todos los recursos ante interrupciones durante cada escritura. |
| H4 · Desarrollo | Compilación C, CL y GnuCOBOL en casos reales. Pruebas de componentes RPG, SQL y formatos separadas. | A03/A06/A07, editar, compilar y depurar los cuatro lenguajes con DDS y SQL integrado en el sistema instalado. |
| H5 · Aplicación | ORDAPP con PF/LF y SQL. Cierre y spool con datos sintéticos independientes. | Dos operadores concurrentes con distinto perfil, stock y precios exactos, cierre batch y reporte del mismo pedido sin duplicados tras reintentos. |
| H6 · Terminal | La sesión instalada requiere servicio autenticado y coincidencia de UID y perfil. | A01/A03/A11, completar los recorridos locales y remotos en 80×24 y 132×27, con ayuda, mensajes, navegación y recuperación de errores. |
| H7 · Recuperación y PTF | Copia lógica a tres bases en dos clústeres, integridad y firma separada, lista local de confianza. | A09/A10, restauración selectiva y del sistema en otro equipo, migración de identidades, inventario, aplicación firmada con interrupciones, reversión y nuevo IPL. |
| H8 · Perfil full | Programa eBPF compilado, inspección de hooks y diagnóstico del loader. | BPF LSM activo con BTF, ZFS persistente con xattr=sa y cgroups v2 por job. Probar permisos, pérdida del loader y reinicio. |
| H9 · Distribución | Instalación UEFI degradada y persistencia de un objeto en disco. | Imagen íntegra desde fuentes identificadas, instalación vacía y actualización, servicios, PostgreSQL, toolchains y aplicación disponibles tras IPL en cada perfil. |
| H10 · Aceptación | Pruebas parciales identificadas por entorno. | Repetir A01–A11 sobre el mismo candidato, conservar evidencias de software y plataforma y completar una jornada con usuarios. |
| H11 · Publicación | El proceso de RC coteja el medio ensayado, su hash y los arranques registrados. | Aprobar la evidencia completa antes de promover o distribuir. No se publicó este corte. |

La secuencia técnica parte de H0. Sobre H1–H3 se integran H4–H6.
H7 y H8 se validan junto con H9 antes de H10 y H11. R16/R17 y A12/A13
conservan su seguimiento específico en el plan maestro. Una consola SSH no
demuestra TN5250 ni el funcionamiento de Code for IBM i.

## Decisiones comprobables

- **Identidad y transacción.** El servicio sólo admite la llamada sobre el
  contexto SQL retenido si verifica propietario, sesión original, base y
  biblioteca. Valida identidad, tipo, fuentes declaradas, tamaño y SHA-256
  de los bytes que ejecuta. Mantiene el canal privado del mismo job. Rechaza
  ejecutables sin el contrato admitido, trabajos en error y contextos activos
  incompatibles. Una denegación previa al envío conserva la sesión. Un resultado
  incierto sigue invalidándola.
- **Datos y trabajos.** PostgreSQL comparte registros y SQL. Las API directas
  de sled mantienen su alcance propio. La retención de recursos y de intenciones
  pendientes sigue vigente. El arranque rechaza estados incompletos sin borrar
  ni reproducir los restos. Las pruebas del mecanismo histórico de replay
  sólo lo invocan en aislamiento.
- **Instalación.** Antes de particionar se lee dos veces una clave de QSECOFR
  sin eco. La sesión instalada usa el socket fijo del servicio supervisado por
  init. Ante falta de servicio, catálogo, configuración válida o identidad
  coincidente, se rechaza el acceso. La consola administrativa aún usa UID 0.
  PostgreSQL y el SDK completo requieren aprovisionamiento adicional.
- **Mantenimiento.** El [protocolo PTF](../PTF_FORMAT.md) permite comprobar
  integridad, clave explícita, firma Ed25519 y política local de rotación y
  revocación. El verificador no aplica contenido. Continúa el bloqueo de
  instalación hasta contar con confianza administrada, control de destinos,
  inventario durable y recuperación ante interrupciones.

## Evidencia local y límites

Los [comandos de reproducción](../../scripts/README.md) separan pruebas de
usuario, integración con bases nuevas y calificación del medio. Las ejecuciones
de este corte corresponden a compilaciones de desarrollo sucesivas.

- **Regresión.** `dev-fast` pasó 55 pruebas Python y 3.211 Rust
  (2.511 del workspace y 700 de proyectos independientes). De los 62
  casos Rust excluidos por defecto, 48 se ejecutaron aparte con PostgreSQL
  18.6 en un contenedor aislado y pasaron. Los 14 restantes corresponden
  a generación de materiales de prueba y ensayos de control de procesos.
  También pasaron formato, Clippy estricto y revisión de diferencias.
- **Usuarios y trabajos.** En contenedores aislados se ejecutaron 84 controles
  con los UID 0, 1, 1001 y 65534, incluido journal. Una denegación SQLSTATE
  42501 conserva la sesión cuando se conoce el resultado. La revocación
  probada corta la conexión, revierte el trabajo pendiente y se aplica en
  el nuevo job. Se probaron aparte los presupuestos de perfil y la retención
  de colas en cinco puntos de interrupción sintéticos.
- **Aplicación.** PostgreSQL 18.7 local, SDK GNU de pruebas y programas de
  catálogo. La búsqueda compara páginas LF y SQL y verifica el rollback del
  llamador. Se reabrió tras cierre normal, caída del servicio y caída del
  postmaster en reposo. El cierre de pedidos de referencia pasó 32 controles
  con GnuCOBOL 3.2, C y CL, incluidos reintentos, recibos de spool y reinicio.
  En el ciclo de pedidos se verificaron altas, edición, stock, recepciones,
  cancelación, cierre y rollback. Las consultas de identidad de objetos
  usan otro job del mismo servicio. El job de aplicación se conserva para
  las operaciones de datos y las llamadas. Las 12 pruebas de reportes
  incluyeron C, COBOL y RPG con productores nativos en el entorno de prueba.
- **Concurrencia.** En un ensayo con tres trabajos del mismo UID se mantuvo
  bloqueada la fila de stock hasta observar en PostgreSQL las dos llamadas
  nativas en espera. Partiendo de 99 unidades se confirmaron entradas de
  2 y 3. El saldo final de 104 y los dos recibos sobrevivieron a los
  reintentos cruzados y al reinicio. La prueba admite ambos órdenes de
  serialización y comprueba el saldo intermedio de cada recibo.
- **Recuperación.** Pasaron 45 controles. Se capturó durante una transacción abierta y se restauró
  en dos bases vacías con raíces y servicios propios. Una vez detenido el
  origen, se transfirió el paquete a un segundo clúster PostgreSQL recién
  inicializado para la tercera restauración. Se comprobaron 14 tablas, 381
  definiciones, avance de identificadores, rechazo de corrupción y aislamiento
  del QTEMP retenido. Los clústeres compartían UID, máquina y dominio de
  identidad. La firma PTF pasó 26 controles con claves efímeras.
- **Plataforma.** Aya eBPF 0.3.0 compilado para bpfel con nightly. Se
  observaron BTF, BTF.ext y los 13 hooks de la política. El enlazador advirtió
  sobre metadatos de depuración. No se cargaron hooks en el host.
- **Instalación.** QEMU/TCG, UEFI, 2 GiB de RAM, disco virtual nuevo de
  16 GiB y sin red. La prueba instaló, apagó, inició sólo desde disco,
  autenticó, creó `QGPL/RCBOOT`, apagó y volvió a autenticarse desde disco
  para recuperar el mismo valor aleatorio. Se usó la base de noviembre
  `298afc3` con scripts actualizados y binarios musl de desarrollo para
  runtime, bootstrap y TUI. El SHA-256 del medio de laboratorio fue
  `0c0001d09e69183d6cdfe143c6faa7834c27988fd023e87f2df419ccd0d8eb64`.
  El resultado cubre un área de datos en ext4 y el perfil degradado.
  El commit de base por sí solo no reproduce esa imagen.

## Siguiente integración verificable

Ejecutar el mismo ciclo de pedido en dos sesiones autenticadas concurrentes,
con una transacción en curso y una revocación. Confirmar exactamente una
variación de stock y una salida por cierre. Repetir sobre el medio construido
desde las fuentes definitivas. Restaurar la misma aplicación en otra máquina
con sus identidades, colas y journal y comparar saldos, permisos e historial
antes de iniciar una prueba de actualización interrumpida.
