# D08A: diagnóstico de soporte ligado al loader vigente

`l400-support-report` comparaba `phase3-v1` y tres hooks históricos contra un
loader que actualmente publica v2.5 y trece hooks. También aceptaba bytes de
`loader-status` sin comprobar el proceso, la procedencia ni el catálogo. Un
fixture antiguo podía afirmar `phase3_enforcement_ready=yes` sin protección.

`l400-loader --status-report --catalog-root PATH` es una consulta de sólo lectura.
No toma el lock del loader, adjunta BPF, cambia políticas ni reescribe el estado.
Usa la constante compartida de hooks que consume el loader y la versión común
de política. La respuesta de formato1 tiene campos únicos, acotados y sin
controles que puedan introducir otras líneas. El `--status` anterior se conserva.

La confirmación exige estado root-owned confiable (directorio y archivo sin
escritura de clientes, regular, un enlace, no symlink), parser estricto acotado,
instancia de proceso viva del mismo boot/namespace/PID/start time, fase activa,
política/hooks actuales y catálogo device/inode/serviceUID idénticos. La prueba
de confianza reutiliza el lector del servicio. Un fallback de metadata seguro
puede mostrar configuración dev/degraded de un archivo del UID actual; se marca
`loader_status_trusted=no` y jamás habilita enforcement ni effective full.
`loader_hooks_ok`/`loader_policy_ok` describen coincidencias de metadata: sólo
`loader_enforcement_ready`/alias histórico `phase3_enforcement_ready` confirman
el conjunto anterior. `loader_protection_active` exige confianza, mientras
`loader_reported_protection_active` es la observación declarada por el archivo.

Full exige además perfil full explícito y `known_gaps=none`; el script cruza ese
permiso con BTF/LSM/ZFS y cgroup2 observados. La política actual conserva gaps y
degraded: una attachment no acepta la plataforma instalada. El informe distingue
`cgroup_v2` presente de `job_cgroup_enforcement=not_integrated`; no afirma límites
agregados efectivos a partir de la presencia del filesystem.

El script invoca el helper una vez con `--status-report`, analiza campos sin
`eval` y no vuelve a confiar en bytes crudos si falta/falla o tiene otro formato.
`--write` regenera support-profile mediante temporal propio y rename atómico en
un parent propio/root sin escritura de otros. Rechaza destino symlink, no regular,
con enlaces adicionales o ajeno. Mantiene modo0644 del diagnóstico, sin afirmar
fsync/power-loss. La consulta ZFS ya no usa un temporal predecible en `/tmp`.

Pruebas acotadas: tres unidades de assessment/metadatos/negativas, fixtures
shell dev/degraded y antiguo phase3 perdido, más binario real actual UID sin root:
metadata vigente sintética, confianza denegada, full declarado denegado,
política/hooks viejos, catálogo distinto, proceso perdido, helper fallido,
symlink/hardlink/FIFO/duplicados/tamaño y protección del output regenerable.
Las unidades que inyectan `trusted=true` sólo prueban lógica pura; los testigos
de proceso del fixture no poseen enlaces BPF. No son protección positiva,
ARM64 CPYOBJ/RestrictSUIDSGID, recursos cgroup, BPF/ZFS/full ni aceptación ISO.

Sin instalación, contenedores, credenciales, red, attach, cambios de host o
seguridad. No cambia metadata operativa, ABI C, tipos, protocolo o dependencias.

## Seguimiento: camino básico existente

`--status` ahora comparte el lector seguro, conserva sus cuatro campos y devuelve
error si falta o está mal formado el estado. Su `protection_active` refleja sólo
attachment global confiable/vivo con política/hooks actuales, independiente del
catálogo consultado. `loader_enforcement_ready` conserva además el binding exacto
del catálogo; effective full requiere también ese binding/sin gaps. Esto mantiene
el sondeo global usado durante transiciones de UID/catálogo de la VM, sin aceptar
un archivo propio fabricado como protección. Variables de configuración del UID
no autorizan ni alteran la consulta y ya no causan conflicto de CLI en modo readonly.

La prueba nativa opt-in `--basic` añade11 checks a los22 previos: campos/salida0,
metadatos intactos, full no confiable, dev/degraded, proceso perdido, ausencia,
symlink/hardlink/FIFO y duplicados. Una unidad adicional prueba formato/errores;
las evaluaciones sintéticas distinguen attachment de enforcement del catálogo.
No se ejecutó la VM/BPF real en este bloque. La revalidación PostgreSQL actual
quedó NO EJECUTADA: no hay ejecutables ni instancia/contenedor existente, y la
fase prohíbe instalar o crear contenedores. No se generaron credenciales.
