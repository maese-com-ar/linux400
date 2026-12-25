# Política de objetos en el kernel

El contrato compartido vigente es **v2.8**. La lista de veinte tipos conserva
los índices de `*JOBD` (15), `*CLS` (16), `*RTGE` (17) y `*MSGF` (18).
Se incorpora `*MODULE` (19) como objeto no ejecutable. Sólo `*PGM` admite
ejecución. El runtime que exige `--kernel-status` rechaza las versiones anteriores.

La VM aislada con kernel 7.3.11 LTS verificó los 25 hooks y las reglas de los
20 tipos con usuarios reales del invitado. Los ensayos de disco instalado
registran por separado ZFS, PostgreSQL, la terminal y los grupos por trabajo.

## Reglas

Los hooks `file_open` y `bprm_creds_from_file` conservan una denegación previa de la cadena LSM. Las aperturas y ejecuciones de archivos sin etiqueta Linux/400 siguen sujetas a las reglas nativas de Linux. Una etiqueta desconocida, metadata requerida ausente o autoridad mal formada provoca denegación.

La política compara el tipo completo. La precedencia es propietario, entrada UID, mayor autoridad de los grupos GID y `*PUBLIC`. Una exclusión privada prevalece sobre una concesión de grupo o pública. La identidad procede de las credenciales efectivas y los grupos suplementarios del proceso; el loader obtiene los desplazamientos de las estructuras del BTF del kernel en ejecución.

La apertura de lectura exige `*USE`; escritura, append y truncamiento requieren `*CHANGE`. La ejecución requiere `*PGM`, atributo exacto `C`, `CL` o `ELF` y autoridad de uso. El atributo se valida también para el propietario; no constituye una firma del contenido.

El parser admite una proyección de autoridad de hasta 4096 bytes. Valida todas sus entradas, números y delimitadores. El espacio temporal pertenece al hilo durante cada hook; el agotamiento o un error de lectura deniega la operación. La búsqueda de grupos admite el límite Linux de 65536 grupos suplementarios.

`--service-uid` habilita una cuenta explícita para mediar el acceso al almacenamiento. Conserva las validaciones de tipo, formato y metadata. El sistema instalado restringe la mediación al supervisor y al servicio
del sistema. Los trabajos cliente usan credenciales distintas y no reciben
los descriptores del servicio.

## Atributos reservados

Los hooks `inode_getxattr`, `inode_setxattr` e `inode_removexattr` reservan `user.l400.*` a la cuenta configurada con `--service-uid`. La regla incluye archivos todavía no catalogados y operaciones por descriptor. El propietario Linux del inode y UID 0 no reciben una excepción implícita. Los demás atributos siguen sujetos a las reglas nativas.

Sin cuenta de servicio configurada, la política permite consultar y usar objetos conforme a sus autoridades, pero rechaza los cambios de sus atributos reservados. La cuenta se debe configurar antes de habilitar operaciones de catálogo bajo enforcement.

## Nombres e identidad de objetos

`inode_unlink`, `inode_rmdir`, `inode_rename` y `path_link` reservan a la cuenta de servicio el borrado, cambio de nombre y creación de enlaces duros de objetos etiquetados. La regla incluye el destino de un reemplazo y ambos objetos de `RENAME_EXCHANGE`. No concede excepciones al propietario ni a UID 0. Una etiqueta presente, aunque esté vacía o sea inválida, conserva esa protección.

Los destinos todavía inexistentes se identifican antes de consultar atributos. El loader obtiene el desplazamiento de `dentry.d_inode` mediante BTF. El borrado de un enlace simbólico no altera el objeto al que apunta.

La política comprueba primero el registro de etiquetas y sus reservas.
Cuando Linux impide consultar el atributo por permisos, sólo se reconoce
como nativo el inode vivo cuyo estado se comprobó previamente o cuya
ausencia consta en el índice exhaustivo del volumen dedicado. Para este
último caso el loader exige la raíz real de un único montaje ZFS en
`/l400`, sin alias ni montajes interiores, con acceso privado del servicio
UID 0. Verifica otra vez esa identidad después del recorrido. El acceso a
otros volúmenes carece de esa garantía. Una etiqueta inválida o la falta
de toda evidencia de ausencia impide la operación.

## Descriptores abiertos

Para cada apertura autorizada, el kernel asocia el descriptor de archivo
abierto con una generación del objeto. Los hooks previos y posteriores de
atributos reservados generan números únicos mediante suma atómica BPF v3.
Se valida la generación antes y después de leer las autoridades. Un fallo de
actualización puede exigir reabrir el archivo. Nunca recupera una concesión
anterior por el hecho de volver a conceder el mismo permiso.

`file_permission`, `file_receive`, `file_lock`, `file_ioctl`,
`file_ioctl_compat` y `file_truncate` exigen la generación actual y las
credenciales de la apertura. Esto incluye descriptores transferidos con
SCM_RIGHTS y los que existían antes de catalogar. `file_free_security`
retira la decisión. `inode_setattr` reserva el cambio de dueño y de modo al
servicio. El cambio de longitud requiere un descriptor autorizado.

El control `mmap_file` rechaza mapas de archivos catalogados para clientes
ordinarios. La carga de la imagen validada por `bprm_creds_from_file` se
autoriza en el proceso que la ejecuta. No se revocan bytes ya entregados,
imágenes en ejecución ni mapas existentes antes de la protección. El IPL
carga la política antes de arrancar trabajos. Las lecturas de `user.l400.*`,
incluido el contenido de áreas de datos, se realizan a través del servicio.

## Registro de directorios padre

Las altas de archivos, directorios, enlaces simbólicos y FIFO, y los movimientos hacia o desde un padre catalogado, requieren la cuenta de servicio. La comprobación incluye hijos todavía sin etiqueta y operaciones mediante descriptor de directorio.

El loader recorre `--catalog-root` (`L400_CATALOG_ROOT`, por defecto `/l400`) antes del attachment. Registra los inodes etiquetados por dispositivo e inode, sin seguir enlaces simbólicos. Un acceso CO-RE obtiene esa misma identidad desde el kernel; Aya adapta los campos al BTF en ejecución. La marca sobrevive a la expulsión del inode de las cachés del kernel.

Antes de modificar `user.l400.objtype`, el hook reserva la identidad en un mapa de hasta 65536 entradas. El agotamiento impide asignar la etiqueta. La eliminación exitosa de la etiqueta retira la marca mediante `inode_post_removexattr`.

El loader adquiere el mismo bloqueo de raíz que mantiene el runtime durante toda su ejecución. Lo conserva desde la lectura del catálogo hasta completar el attachment; el runtime puede arrancar después. Si otro proceso mantiene el bloqueo, la carga falla antes de adjuntar hooks. El archivo permanece en el mismo inode y pertenece al propietario del catálogo, incluso si lo crea un loader privilegiado.

La última liberación de un inode sin enlaces retira su marca si coincide la
instancia. Un bloqueo por identidad separa la baja de la reserva de una nueva
instancia con el mismo número. La expulsión de un inode aún enlazado conserva
la marca. El ensayo crea y retira 65.540 bibliotecas consecutivas y vuelve a
probar un padre original. Una reserva fallida o una colisión durante la baja
pueden conservar una marca restrictiva hasta reconstruir el índice.

## Carga y estado

El artefacto incorpora BTF y un mapa de configuración v2. El loader rechaza artefactos sin ese contrato. Su adaptador de relocación admite exactamente `bpf_get_file_xattr` y `bpf_get_dentry_xattr`; ambos IDs se resuelven en BTF, con validación del objeto ELF y de cada instrucción antes de modificar la imagen en memoria.

`--mode full` exige los 25 hooks. El informe persistido al cargar se mantiene
degradado. Incluye el SHA-256 de los bytes eBPF anteriores a las relocaciones.
El estado efectivo se calcula al consultarlo. Un fallo parcial desengancha los
hooks. SIGINT, SIGTERM y `--once` retiran la protección antes de informar la
detención. Una ruta explícita inexistente nunca selecciona otro artefacto.

El reporte activo identifica el arranque del sistema, namespace PID, PID y tiempo de inicio del loader. Cada consulta comprueba esa identidad. Si el proceso terminó, fue reemplazado o no puede verificarse, la consulta devuelve `phase=lost`, protección inactiva y perfil degradado. Los reportes antiguos sin identidad de proceso no acreditan protección activa.

`l400-loader --status` consulta el estado efectivo sin escribirlo ni cargar hooks. Un lock exclusivo impide que otro loader de la misma instancia sustituya el reporte vigente. La TUI usa el perfil efectivo; un attachment parcial en alcance nunca se presenta como `FULL`.

`l400-support-report` consulta una sola vez `l400-loader --status-report`.
Descarta la salida de una ejecución fallida. Comprueba el formato, las
coincidencias de hooks y versión v2.8, la confianza en el estado y la fase
activa. El campo `phase3_enforcement_ready` requiere además que coincidan la
raíz del catálogo y el UID del servicio. Al cambiar la versión compartida,
actualizar también la comprobación del script y su prueba de compatibilidad.

El perfil `full` requiere kernel 6.11 o posterior, BTF, BPF LSM, catálogo
persistente sobre ZFS con `xattr=sa`, cgroups v2 con control por trabajo y
autorización del loader sin brechas pendientes. El control por trabajo exige el registro bloqueado por el proceso de servicio, asociado a la misma instancia del loader y con los controladores delegados.

### Estado de una instalación

El servicio emite `L400READY1` a su supervisor por un pipe heredado después de
abrir sus recursos y adquirir el bloqueo de `runtime-workers`. El supervisor
verifica el socket, los cuatro procesos distintos, el artefacto medido, el
catálogo, la salud del pool, los controladores y la identidad del servicio.
Sólo entonces confirma el IPL de mantenimiento y habilita los operadores.

La verificación se renueva cada cinco segundos. El registro público
`/run/l400/platform-live` caduca a los veinte segundos de reloj de arranque.
Cada lectura coteja el digest, la versión, todos los hooks y las identidades
de loader, supervisor, runtime y PostgreSQL con procfs. La consola y SSH
leen los informes públicos de UID 0 sin acceder al registro privado de
trabajadores. El servicio también comprueba el bloqueo y la delegación.
Si falta evidencia, la TUI indica `DEGRADED`. El supervisor detiene la
instalación protegida si falla una renovación. La caducidad de un informe
por sí sola afecta al indicador. La admisión sigue comprobando la protección
real. La calificación de una distribución exige además los demás hitos.

## Vinculación con el runtime

El reporte activo incluye `service_uid`, `catalog_device` y `catalog_inode`. El runtime puede exigirlo mediante `--kernel-status`; rechaza reportes de otra raíz o cuenta, fuentes modificables por clientes y procesos loader que hayan terminado. Verifica de nuevo la dependencia antes de ejecutar comandos y durante la espera de conexiones.

La pérdida del loader cancela las esperas DTAQ y las consultas PostgreSQL de los jobs, cierra las sesiones y provoca salida con error. El cierre de las conexiones revierte transacciones pendientes, sin deshacer efectos confirmados. No se admite un reinicio con el reporte obsoleto.

El arranque instalado con `artifact_profile=full` exige el reporte en
`/run/l400/loader-status`. El supervisor comprueba el GUID del pool, importa sólo el
dispositivo registrado, verifica `xattr=sa` y monta el catálogo antes de
arrancar el loader. La instalación ext4 conserva el perfil degradado.

## Verificación

La suite `scripts/test/test_kernel_policy_vm.py` arranca una VM KVM sin discos ni red, con BPF LSM habilitado. Compila una sonda de syscalls, verifica concesiones y exclusiones con credenciales reales y comprueba ejecución, metadata inválida, grupos, cuenta de servicio, atributos reservados, cambios de nombre, reemplazos, enlaces, borrado, altas en bibliotecas, reconstrucción del registro, exclusión durante la carga, propiedad del bloqueo, retiro de hooks, exclusión de procesos duplicados y recuperación del estado tras SIGKILL. Un fallo devuelve estado distinto de cero.

El 24 de diciembre de 2026 pasaron 180 controles en una VM sin discos,
con xattrs en tmpfs, kernel 7.3.11 LTS y artefactos identificados por SHA-256.
Se incluyen la pérdida del loader durante una espera DTAQ bajo UID 1001,
revocación efectiva sobre el archivo abierto y rechazo de mapas de usuario.
El JSON identifica el kernel, el loader, el runtime, el programa eBPF, la
sonda y el ejecutor. Los ejecutables conservan los bytes de origen.

`scripts/test/test_platform_support_status.py --basic` cubre además la
consulta de metadatos propios con un UID distinto de cero. La compilación
opcional de eBPF sólo verifica la generación del objeto cuando se ejecuta
la toolchain. Una omisión deja esa comprobación pendiente.

El control no acredita la firma de cada programa de aplicación ni revierte
operaciones que ya habían terminado. Las ACL nativas no otorgan autoridad
Linux/400. La certificación de la instalación completa requiere las pruebas
de servicio, pérdida de capacidades y recuperación con la misma imagen.

## Referencias técnicas

- [Cadena de retorno de programas BPF LSM](https://cdn.kernel.org/doc/html/latest/bpf/prog_lsm.html).
- [Prueba de xattrs del kernel Linux](https://github.com/torvalds/linux/blob/v6.12/tools/testing/selftests/bpf/progs/test_get_xattr.c).
- [Generación de BTF con bpf-linker](https://github.com/aya-rs/bpf-linker).

- [Hooks de modificación de atributos del kernel](https://github.com/torvalds/linux/blob/v7.0/include/linux/lsm_hook_defs.h).

- [Consulta de atributos y permisos de las kfuncs de archivos](https://github.com/torvalds/linux/blob/v7.0/fs/bpf_fs_kfuncs.c).
- [Hooks BPF LSM que admiten operaciones sleepable](https://github.com/torvalds/linux/blob/v7.0/kernel/bpf/bpf_lsm.c).
