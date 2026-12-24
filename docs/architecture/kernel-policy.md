# Política de objetos en el kernel

El contrato compartido vigente es **v2.6**. La lista de veinte tipos conserva
los índices de `*JOBD` (15), `*CLS` (16), `*RTGE` (17) y `*MSGF` (18).
Se incorpora `*MODULE` (19) como objeto no ejecutable. Sólo `*PGM` admite
ejecución. El runtime que exige `--kernel-status` rechaza las versiones anteriores.

La prueba histórica en VM cubrió la política v2.3. Para aceptar v2.6 quedan
pendientes la identificación del binario cargado, el verificador del kernel,
los trece hooks en una VM, las pruebas de tipos nuevos y la calificación de
la distribución instalada.

## Reglas

Los hooks `file_open` y `bprm_creds_from_file` conservan una denegación previa de la cadena LSM. Las aperturas y ejecuciones de archivos sin etiqueta Linux/400 siguen sujetas a las reglas nativas de Linux. Una etiqueta desconocida, metadata requerida ausente o autoridad mal formada provoca denegación.

La política compara el tipo completo. La precedencia es propietario, entrada UID, mayor autoridad de los grupos GID y `*PUBLIC`. Una exclusión privada prevalece sobre una concesión de grupo o pública. La identidad procede de las credenciales efectivas y los grupos suplementarios del proceso; el loader obtiene los desplazamientos de las estructuras del BTF del kernel en ejecución.

La apertura de lectura exige `*USE`; escritura, append y truncamiento requieren `*CHANGE`. La ejecución requiere `*PGM`, atributo exacto `C`, `CL` o `ELF` y autoridad de uso. El atributo se valida también para el propietario; no constituye una firma del contenido.

El parser admite una proyección de autoridad de hasta 4096 bytes. Valida todas sus entradas, números y delimitadores. El espacio temporal pertenece al hilo durante cada hook; el agotamiento o un error de lectura deniega la operación. La búsqueda de grupos admite el límite Linux de 65536 grupos suplementarios.

`--service-uid` habilita una cuenta explícita para mediar el acceso al almacenamiento. Conserva las validaciones de tipo, formato y metadata. La distribución deberá aislar esa cuenta y calificar su integración con el servicio antes de aceptar el perfil completo.

## Atributos reservados

Los hooks `inode_setxattr` e `inode_removexattr` reservan `user.l400.*` a la cuenta configurada con `--service-uid`. La regla incluye archivos todavía no catalogados y operaciones por descriptor. El propietario Linux del inode y UID 0 no reciben una excepción implícita. Los demás atributos siguen sujetos a las reglas nativas.

Sin cuenta de servicio configurada, la política permite consultar y usar objetos conforme a sus autoridades, pero rechaza los cambios de sus atributos reservados. La cuenta se debe configurar antes de habilitar operaciones de catálogo bajo enforcement.

## Nombres e identidad de objetos

`inode_unlink`, `inode_rmdir`, `inode_rename` y `path_link` reservan a la cuenta de servicio el borrado, cambio de nombre y creación de enlaces duros de objetos etiquetados. La regla incluye el destino de un reemplazo y ambos objetos de `RENAME_EXCHANGE`. No concede excepciones al propietario ni a UID 0. Una etiqueta presente, aunque esté vacía o sea inválida, conserva esa protección.

Los destinos todavía inexistentes se identifican antes de consultar atributos. El loader obtiene el desplazamiento de `dentry.d_inode` mediante BTF. El borrado de un enlace simbólico no altera el objeto al que apunta.

La consulta del kernel exige permiso nativo de lectura sobre el inode. Si no puede determinarse si existe etiqueta, la operación se deniega. Esto restringe operaciones que Linux permitiría sobre archivos nativos sin permiso de lectura y queda como brecha de calificación. La protección de nombres todavía requiere calificar el ciclo de vida del registro y su integración con el servicio.

## Registro de directorios padre

Las altas de archivos, directorios, enlaces simbólicos y FIFO, y los movimientos hacia o desde un padre catalogado, requieren la cuenta de servicio. La comprobación incluye hijos todavía sin etiqueta y operaciones mediante descriptor de directorio.

El loader recorre `--catalog-root` (`L400_CATALOG_ROOT`, por defecto `/l400`) antes del attachment. Registra los inodes etiquetados por dispositivo e inode, sin seguir enlaces simbólicos. Un acceso CO-RE obtiene esa misma identidad desde el kernel; Aya adapta los campos al BTF en ejecución. La marca sobrevive a la expulsión del inode de las cachés del kernel.

Antes de modificar `user.l400.objtype`, el hook reserva la identidad en un mapa de hasta 65536 entradas. El agotamiento impide asignar la etiqueta. La eliminación exitosa de la etiqueta retira la marca mediante `inode_post_removexattr`.

El loader adquiere el mismo bloqueo de raíz que mantiene el runtime durante toda su ejecución. Lo conserva desde la lectura del catálogo hasta completar el attachment; el runtime puede arrancar después. Si otro proceso mantiene el bloqueo, la carga falla antes de adjuntar hooks. El archivo permanece en el mismo inode y pertenece al propietario del catálogo, incluso si lo crea un loader privilegiado.

Un fallo posterior al registro o la eliminación física sin retirar la etiqueta puede dejar una marca conservadora hasta la próxima carga. La recolección de esas marcas y la reutilización de inodes permanecen pendientes de calificación. El bloqueo coordina runtime y loader; no sustituye el aislamiento de la cuenta de servicio frente a procesos que ignoren ese protocolo. El registro no sustituye la comprobación de etiquetas de objetos existentes fuera del árbol configurado.

## Carga y estado

El artefacto incorpora BTF y un mapa de configuración v2. El loader rechaza artefactos sin ese contrato. Su adaptador de relocación admite exactamente `bpf_get_file_xattr` y `bpf_get_dentry_xattr`; ambos IDs se resuelven en BTF, con validación del objeto ELF y de cada instrucción antes de modificar la imagen en memoria.

`--mode full` exige cargar los trece hooks. No certifica por sí solo el perfil `full`: `effective_mode` permanece degradado y publica las brechas pendientes. Un error de carga retira cualquier hook parcialmente adjuntado. SIGINT, SIGTERM y `--once` retiran los hooks antes de registrar el estado detenido. Una ruta explícita inexistente nunca selecciona otro artefacto.

El reporte activo identifica el arranque del sistema, namespace PID, PID y tiempo de inicio del loader. Cada consulta comprueba esa identidad. Si el proceso terminó, fue reemplazado o no puede verificarse, la consulta devuelve `phase=lost`, protección inactiva y perfil degradado. Los reportes antiguos sin identidad de proceso no acreditan protección activa.

`l400-loader --status` consulta el estado efectivo sin escribirlo ni cargar hooks. Un lock exclusivo impide que otro loader de la misma instancia sustituya el reporte vigente. La TUI usa el perfil efectivo; un attachment parcial en alcance nunca se presenta como `FULL`.

`l400-support-report` consulta una sola vez `l400-loader --status-report`.
Descarta la salida de una ejecución fallida. Comprueba el formato, las
coincidencias de hooks y versión v2.6, la confianza en el estado y la fase
activa. El campo `phase3_enforcement_ready` requiere además que coincidan la
raíz del catálogo y el UID del servicio. Al cambiar la versión compartida,
actualizar también la comprobación del script y su prueba de compatibilidad.

El perfil `full` requiere kernel 6.11 o posterior, BTF, BPF LSM, catálogo
persistente sobre ZFS con `xattr=sa`, cgroups v2 con control por trabajo y
autorización del loader sin brechas pendientes. El control de cgroups por
trabajo sigue en `not_integrated`, por lo que `required_for_full=no`.

## Vinculación con el runtime

El reporte activo incluye `service_uid`, `catalog_device` y `catalog_inode`. El runtime puede exigirlo mediante `--kernel-status`; rechaza reportes de otra raíz o cuenta, fuentes modificables por clientes y procesos loader que hayan terminado. Verifica de nuevo la dependencia antes de ejecutar comandos y durante la espera de conexiones.

La pérdida del loader cancela las esperas DTAQ y las consultas PostgreSQL de los jobs, cierra las sesiones y provoca salida con error. El cierre de las conexiones revierte transacciones pendientes, sin deshacer efectos confirmados. No se admite un reinicio con el reporte obsoleto.

El arranque instalado con `artifact_profile=full` exige el reporte en
`/run/l400/loader-status`. Sigue pendiente iniciar el loader contra el
catálogo definitivo ya montado y con el UID de servicio correcto, probar el
orden de arranque y acotar el cierre de las demás operaciones. La instalación
ext4 actual conserva el perfil degradado.

## Verificación

La suite `scripts/test/test_kernel_policy_vm.py` arranca una VM KVM sin discos ni red, con BPF LSM habilitado. Compila una sonda de syscalls, verifica concesiones y exclusiones con credenciales reales y comprueba ejecución, metadata inválida, grupos, cuenta de servicio, atributos reservados, cambios de nombre, reemplazos, enlaces, borrado, altas en bibliotecas, reconstrucción del registro, exclusión durante la carga, propiedad del bloqueo, retiro de hooks, exclusión de procesos duplicados y recuperación del estado tras SIGKILL. Un fallo devuelve estado distinto de cero.

La ejecución histórica utilizó kernel `7.0.0-22-generic`, xattrs en tmpfs y artefactos identificados por SHA-256. Incluyó la pérdida del loader mientras una sesión del runtime bajo UID 1001 esperaba una DTAQ. Los resultados y la consola se guardan en `output/validation/kernel-vm/`. Esta prueba no acredita ZFS, instalación, recuperación del sistema ni rendimiento sostenido.

Sin privilegios, `scripts/test/test_support_profile.sh` comprueba estados
inactivos, pérdida del loader y respuestas inconsistentes. El ensayo de
`scripts/test/test_platform_support_status.py --basic` cubre además la
consulta de metadatos propios con un UID distinto de cero. La compilación
opcional de eBPF sólo verifica la generación del objeto cuando se ejecuta
la toolchain. Una omisión deja esa comprobación pendiente.

Quedan pendientes el ciclo de vida del registro de padres, clasificación de inodes sin permiso de lectura, atributos nativos y ACL, descriptores retenidos, mmap, revocación de accesos ya abiertos, firma de programas e integración de la cuenta del servicio. Falta completar la cancelación y recuperación de operaciones en curso cuando se pierde enforcement. Los límites de autoridades del catálogo deben converger con los de la proyección kernel.

## Referencias técnicas

- [Cadena de retorno de programas BPF LSM](https://cdn.kernel.org/doc/html/latest/bpf/prog_lsm.html).
- [Prueba de xattrs del kernel Linux](https://github.com/torvalds/linux/blob/v6.12/tools/testing/selftests/bpf/progs/test_get_xattr.c).
- [Generación de BTF con bpf-linker](https://github.com/aya-rs/bpf-linker).

- [Hooks de modificación de atributos del kernel](https://github.com/torvalds/linux/blob/v7.0/include/linux/lsm_hook_defs.h).

- [Consulta de atributos y permisos de las kfuncs de archivos](https://github.com/torvalds/linux/blob/v7.0/fs/bpf_fs_kfuncs.c).
- [Hooks BPF LSM que admiten operaciones sleepable](https://github.com/torvalds/linux/blob/v7.0/kernel/bpf/bpf_lsm.c).
