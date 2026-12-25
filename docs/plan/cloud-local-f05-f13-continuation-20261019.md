# Continuación original F05–F13 en Cloud

Punto preservado: `bd45189d96d6668a754d79c24726602fbf28f3e4`, árbol
`12133d56fe12972815de8734ec16edc55c41ee41`,586 entradas. Checkpoint restaurado:
`linux400-ptf-barrier-incremental-20261019.tar.gz`,502108 bytes, SHA256
`85ef283810b39d3f0122948ca7dc7eea687020f50fe53b3ccf77b9e1d15f8280`.
Es delta acumulativo: requiere fullbase55825619 bytes, SHA256
`d6607191586e503615f3b6ff3fd15f9ae8e7b6b61f8e38c9ad9fe833b8a8a397`.
Restauración independiente/fsck/586blobs-modos-hashes ya aprobados. El batch C
real35s también está acreditado: no repetirlo sin cambio o incertidumbre nueva.

Andrés requiere continuar el desarrollo original y sus pruebas, sin detenerse
por cada bloque. Conservar fuentes, bases, historial y reserva256MiB. Sólo
linux400 Cloud; sin nuevos contenedores, instalación, cambios host/seguridad,
credenciales, infraestructura, uploads, GitHub o release en esta fase. Usar
runner local corregido; gates Docker fuera de alcance permanecen excluidos.
PostgreSQL es la opción vigente; Db2 sólo una posibilidad futura. No trasladar
pendientes originales a v2 ni confundir una barrera segura con funcionalidad completa.

| Fase | Alcance todavía requerido | Trabajo local viable / dependencia bloqueada |
| --- | --- | --- |
| F05 | Jobs/registro, recursos, políticas, logs/mensajes/retención, áreas/DTAQ y writers completos | Servicios, comandos, tipos, persistencia, errores y fixtures privados. Cgroups/kernel y otra UID real requieren entorno autorizado. |
| F06 | PF/LF/SQL compartidos, commitment/locks, journal/receivers/replay/recovery y migración | Formatos/contratos/algoritmos y pruebas independientes; integración PostgreSQL actual bloqueada por herramientas/instancia ausentes. No sustituirla por sled ni usar evidencia histórica como actual. |
| F07 | CL/C/RPG/COBOL, ABI, módulos/SRVPGM, SQL embebido, DSPF/PRTF, edición/depuración y aplicación | Compiladores/runtime y fuentes sintéticas con C/GnuCOBOL cacheados. No equivalencia a toolchain Alpine/musl instalado ni aplicación integral aceptada. |
| F08 | Consola/ayuda/listas y administración coherente desde producto | Vistas y validación/rechazo/recuperación sobre fixtures privados. Administración real de red/disco/usuarios/host excluida. |
| F09 | Save/restore de objetos/sistema, consistencia coordinada, identidad/migración y PTF firmado recuperable | Componentes quiescentes, formatos, validadores y recuperación en destinos privados. Coordinación DB depende de PostgreSQL; confianza y aplicación real no se fabrican con checksums o claves nuevas. |
| F10 | Rootfs/imagen, instalación, IPL, persistencia y rescue | Código y validadores sin ejecutar instalación. No QEMU/ISO/rootfs/tools necesarios disponibles; nuevas instalaciones/máquinas y host changes prohibidos. |
| F11 | Calificación de perfiles, concurrencia/soak/corrupción/disco lleno/caídas/restauración | Pruebas locales ejecutables y evidencia específica. Sin full/ARM64 protegido/instalación/power loss real certificados. |
| F12 | A01–A11 por usuarios independientes, métricas/fidelidad y aceptación | Preparar recorridos y corregir defectos observados. El implementador no sustituye la aceptación humana independiente. |
| F13 | Artefactos aceptados/promoción, firma, publicación, soporte, políticas y documentación | Inventario/manuales/validadores locales; promoción/publicación/release expresamente excluidos y sin gates previos aceptados. |

Orden por dependencias/riesgo: cerrar brechas observables F05 y su integración
F08, acotar/validar estado para respaldos F09, seguir con componentes F06/F07
independientes. Documentar dependencia exacta donde impide ejecutar y continuar
los otros requisitos. No cerrar G05–G13 con un skip de host ni con conteos Rust.

Primer incremento D05AX: selector USER(perfil) de jobs durables, NSS actual por
UID y autoridad previa intacta; catálogo/F4/bootstrap/CLI/CL/TUI coherentes.
Después continuar pendientes de estado, límites/migración y respaldo de DTAQ,
mensajes/logs y las dependencias de F06/F07. La matriz no es un nuevo recorte de
alcance ni una declaración de que todos esos pendientes estén bloqueados.
