# D13A — Construcción de paquetes PTF para revisión

Continuación original R14/F09, base44f014e300219c4b4d769974d75da4e21ed54ac9.
El creador anterior ignoraba destinos, omitía fuentes ausentes, colisionaba por
basename, truncaba output, devolvía éxito ante errores de uso y borraba el
directorio fijo TMPDIR/ptf-create. Reproducción acotada dentro de un TMPDIR
privado confirmó destino incorrecto y pérdida del sentinel sintético. Nunca se
usó el directorio global /tmp/ptf-create ni se aplicaron archivos al host.

El CLI ahora exige ID/nombre/versión destino, una lista --files y output explícito.
Conserva el formato de staging manifest.toml/[package]/[files], files/basename y
checksum.sha256. Cada source:dest[:mode] conserva su destino absoluto normalizado
y modo octal0..0777, por defecto0644. Rechaza rutas ambiguas, basename ASCII de
más128 bytes, basenames/destinos duplicados, flags repetidos, entradas ausentes,
symlink/hardlink/directorio/FIFO/socket/dispositivo, SUID/SGID/sticky y exceso.
El nombre de paquete UTF8 se escapa como TOML. Fecha explícita válida opcional;
ausente queda vacía en vez de inventar una fecha histórica. Uso inválido sale2,
fallo de construcción1, éxito real o --help0.

Límites:1..128 archivos,256MiB por archivo y512MiB de payload total. Se validan
los descriptores NOFOLLOW/NONBLOCK antes de publicar. El snapshot privado usa
streaming SHA256, tamaño y dev/inode/mtime/ctime, revalida nlink/mode/UID/GID y
sincroniza sus bytes. Sólo se limpian temporales propios únicos, nunca un nombre
compartido. El archive incluye manifest y cada files/nombre en checksum; no se
confunde checksum con firma. Headers tar usan uid/gid/mtime0, modos declarados,
manifest/checksum0644 y gzip mtime0; orden estable y sin rutas locales de staging.

El output exige parent existente privado del UID actual, abierto como directorio
NOFOLLOW y anclado por fd. Se crea temporal propio allí, se sincroniza y publica
sin clobber; existe guard también ante carrera. No se reemplaza un output
regular/symlink/hardlink/directorio previo. Error de sync después de publicar
conserva el archivo y comunica incertidumbre; no elimina ni reintenta a ciegas.
Destinos de instalación son sólo metadata: el creador no los crea ni escribe.
Un parent renombrado no redirige el descriptor a su reemplazo en la prueba local.

Dependencias: sólo aristas directas a libc0.2.190 y tempfile3.27.0 ya presentes en
workspace/caché. Comparación completa del lock conserva todos los nombres,
versiones y fuentes de paquetes; no instalación, actualización de versión ni red.
Lock anterior4c5fbbd11c22d82f309997bdeeabad6abe37c5e897d6fbaa75eea197c60c8619;
nuevo0c0a37eace70f8aeb6a13c9916ac9b5ee2ac5b37c91f191b65251bb9d4e0b3f6.

PASS local:1039 Rust distintos (644 lib,74 clc,6 creador nuevas),90 Python,
37 checks nativos del binario real: TOML/UTF8/destinos/bytes/modos/checksums,
reproducibilidad, fuentes/outputs preservados, errores y FIFO sin bloqueo,
parents inválidos, concurrencia sin clobber/staging compartido, límites128/129,
exceso agregado sparse previo a copia, basename máximo y limpieza. Sólo inspección
del tar, sin extraerlo o aplicar contenido. Formato/build/Clippy/terminal80x24 y
RC local pasan; la sonda UID que exige Docker queda NO EJECUTADO.

Primer fixture asumía ./manifest.toml en vez del miembro manifest.toml; fallo
conservado y normalización sólo del nombre de consulta antes de reproducir.
Primer check Rust tenía by_ref ambiguo Read/Write; se explicitó Read. Revisión
añadió comprobación posterior de links/permisos/owner y una prueba de link tardío;
core y nativo se repitieron por ese cambio, sin sumar repeticiones a totales.
Evidencia externa: evidence/ptf-package-construction-20261019/VALIDATION.json.

Es staging **sin firma**. Firma/verificación, trust/key lifecycle, destinos
permitidos por autoridad, dependencias/versiones instaladas, precheck y apply/
rollback/recovery/serving siguen pendientes originales. No se ejecutaron apply,
rollback, scripts del paquete o servidor, ni se generaron claves/credenciales.
El runtime PTF heredado no acredita esos contratos. El [formato](../PTF_FORMAT.md)
se reconcilia con ese estado, sin trasladar obligaciones a v2.

Continúa la [corrección Cloud](../plan/cloud-validation-scope-correction-20261019.md):
sólo runner local, sin nuevos contenedores en este incremento. Sin instalaciones,
host/seguridad/remotos/main/tag/release; develop futuro/PR17 draft intactos.
PG actual/ISO/ARM64 protegido/BPF/ZFS/cgroups/full/otraUID real/reboot/Oracle y
cuotas actuales sin aceptación. El alcance F05/F06–F13 continúa tras checkpoint.
