# D07AG — Autoridad de comandos registrados de fuentes

Estado: implementado y probado localmente el 20/10/2026, desde
8894f4d58ee2b0206312789f69bb0b3b5b68e9db, tree
ea36c410816ba03050539a8030f3687615f4e217, 685 archivos.
Completa el parcial de política de comandos fuente registrado en D07AF,
trazado a R04/R08, F07 administración de miembros y F11 caminos de autoridad.
No completa la política de todas las familias ni acepta F07/F11 o la ISO.

## Brecha comprobada

Session::execute despachaba las operaciones de miembros antes de la comprobación
general de comandos. D07AF protegía sólo CPYSRCF FROMMBR(*FIRST). El baseline
nativo de este lote demostró que CPYSRCF por nombre copiaba aun con su schema CMD
obsoleto78 o con *USE excluido sobre el comando en una raíz privada sintética.
Las autoridades de archivos permanecían activas; faltaba la decisión del CMD.
El trabajo era desarrollo local pendiente, independiente del laboratorio full.

## Contrato implementado

Los nueve comandos registrados CRTSRCPF, WRKMBRPDM, ADDPFM sobre SRC, CPYMBR,
CPYSRCF, CHGMBRD, CHGPFM, DLTMBR y RMVM pasan por authorize_compiled antes de
invocar source::execute. Sustituye el guard especial de *FIRST por el mismo
control para toda esta familia. Nombres y selectores no alteran la decisión.

El helper existente exige identidad NSS actual de la sesión, biblioteca QSYS de
tipo *LIB y *USE, y entrada regular *CMD sin symlink ni enlaces físicos múltiples.
Comprueba schema79 y definición compartida vigente: texto, autoridad declarada,
estado y parámetros; exige ID válido y estabilidad de la entrada durante lectura.
No ejecuta el payload de un comando catalogado ni repara/bootstrappea entradas.
El rechazo devuelve CPF0001, sesión conservada y ninguna tabla de datos. El
formato existente omite la clave tables cuando la colección está vacía.

Invocar el CMD requiere *USE sobre éste, incluso si su metadata declara *CHANGE
o *ALL para la operación. Las autoridades de biblioteca/archivo/origen/destino,
revisiones, límites, copia ADD/REPLACE y journal siguen en sus controles previos.
Tener *USE del CMD no concede *CHANGE o *ALL sobre los datos. La revisión sigue
validando la generación seleccionada; no se desactiva por pasar el guard.

L400SRC es una interfaz interna READ/WRITE sin objeto CMD registrado. Conserva
sus controles de archivo y no se fabrica un comando ni se le impone el catálogo
de otro comando. ADDPFM sobre PF/base de datos mantiene su dispatch previo; este
lote protege sólo su ruta SRC. Los demás módulos de comandos quedan fuera de
este incremento. Se reutiliza el helper existente, sin prometer revocación
continua, snapshot global o protección de escritores Linux externos.

CLI, alias de comando, CL compilado y API C llegan al mismo dispatch autenticado.
No hay parser alternativo, defaults, parámetros, schema, tipos, política2.6,
ABI, lockfile o dependencia nueva. El algoritmo de selección/copia/registros
fuente de D07AF/D07AD no cambia. No se migra ni modifica ningún dataset existente.

## Pruebas y recuperación

PASS local final: 1159 Rust, 90 Python, fmt/build/Clippy/terminal. Los 54 controles
nativos nuevos prueban cada uno de los nueve comandos: definición obsoleta y
*USE excluido rechazan sin tocar bytes/attrs/lista de archivos; *USE válido
permite su operación sin exigir la autoridad operativa sobre el CMD. También
cubren atributos de definición/ID corruptos o ausentes, symlink/hardlink/FIFO/
directorio/entrada ausente, tipo y autoridad QSYS, permisos independientes de
archivos y destinos, revisiones e interfaz L400SRC existente.

CLI en minúsculas, alias privado, CL y C observan la misma denegación. Reiniciar
conserva el CMD obsoleto sin adoptarlo ni repararlo; restaurar explícitamente la
metadata del fixture habilita de nuevo los tres caminos. Todo se ejecuta con
UID propio, raíces nuevas privadas y cambios sintéticos de owner/grants. No
se alteran NSS, identidades reales, host ni seguridad. No acredita foreignUID.

El primer core falló en seis fixtures Rust de fuentes que sólo creaban QSYS y
QGPL vacíos. Ahora esos seis usan el bootstrap compartido real antes del servicio;
los demás fixtures mínimos y todas las aserciones originales se conservan. Se
agregó una prueba real que exige rechazo sin efectos ni reparación cuando falta
el CMD. No se relajó el guard productivo. El primer driver nativo asumió que una
tabla vacía siempre aparecía en JSON: KeyError antes del primer check. Se adaptó
la aserción a la representación vacía/omitida existente. Ambos FAIL, correcciones
y logs permanecen separados; el core y native finales pasan.

Seis regresiones vigentes PASS: FIRST46, SEU registros34, referencias37, opciones30,
registros49 y servicio C/CL/COBOL86, 282 controles. RC local42.801s PASS, con smokes
y backup/upgrade sintéticos. BPF sin toolchain y QEMU install están explícitamente
omitidos. Los 21 artefactos conservan SHA antes/después del RC y tienen copia
comprimida con extracción fresca y verificación bytes/modos/SHA.

Evidencia fuera del repo: evidence/source-command-policy-20261020/VALIDATION.json,
BASELINE.json, FIXTURE-BOOTSTRAP-CORRECTION.json,
FIXTURE-EMPTY-TABLES-CORRECTION.json y cada log/recibo. Nuevo commit local y
checkpoint incremental sobre fullbase ae4db37 se restauran independientemente
con clone/fetch locales, bundle verify, fsck y todos los blobs/modos/SHA.
No se repite el restore anterior ni se publica nada.

Se preservan 78 archivos de historia y 74 checkpoints previos, ancestros8894/
00cc/bd45189, otros checkouts, refs permanentes y 101 copias físicas antiguas.
Las recuperaciones equivalentes19/20/21 de /tmp de la fase anterior conservan
su mapa explícito; no se afirma persistencia de las antiguas rutas desaparecidas.
También se verifican las 21 copias raw del lote D07AF y las 18 salidas del cache
original congelado antes de reutilizar el cache mutable. Los 54 commits originales
faltantes siguen faltantes. Reserva workspace256MiB y /tmp512MiB, sin borrar
trabajo previo ni cambiar entorno, host o contenedores.

## Pendientes

Otros caminos de comandos requieren su propia revisión de política; este cierre
no se extiende automáticamente a ellos. Siguen parciales selecciones genéricas/
masivas de fuentes, edición de fecha/secuencia y numeración estable, migración
revisada, símbolos/transitivas/depurador, ABI/byref/ILE/SRVPGM/activación/RPG/SQL/
DSPF/PRTF/aplicación. F05–F13 aún requieren recursos/registry/políticas, mensajes,
writers, backups coordinados, recovery, multiusuario, administración, instalación
y mantenimiento firmado. Sin alcance adicional v2.

NOT_EXECUTED: protección real ARM64 CPYOBJ/RestrictSUIDSGID, root0/foreignUID/
full/BPF/LSM/ZFS/cgroups, PostgreSQL actual, ISO completa auth+C+jobs+PG+
instalación+persistencia+reinicio, Oracle y LLVM opcional. No se modificó NSS
real ni se probó el ADDPFM PostgreSQL de este lote. Tests/SignOn históricos no
certifican esos gates. GitHub/API/cuotas/fetch/push/PR/CI/auth permanecen
suspendidos tras el GET PR17 HTTP401 previo. PATCH de descripción no intentado/
pendiente; cuotas actuales desconocidas. PR17 último draft verificado a develop,
último source publicado verificado a123837. Sin retry, credenciales/acceso/
identidad alternativa, instalar/contenedores/Andrex/main/merge/force/tag/release/
deploy ni dispatch Oracle.
