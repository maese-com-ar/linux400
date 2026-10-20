# D07AE — Consultar fechas y secuencias desde SEU

F07 y D07AD dejaban pendiente la integración de los registros fuente en SEU.
La base889272ee ya persistía fechas observadas y devolvía spans de secuencias;
la prueba de partida confirmó que F20 no abría ninguna consulta. D07AE añade esa
consulta sin cambiar datos, formato, comandos, metadata79, ABI, política o dependencias.

F20=Dates abre Source Records sobre el miembro y revisión que SEU tiene cargados,
comenzando en la línea actual. Muestra ordinal, fecha UTC o Unknown y texto fuente,
con TRACKED o LEGACY unknown visible. No infiere fechas de mtime ni adopta legados.
Una fuente modificada en el buffer se rechaza antes de consultar, conservando su
undo y contenido. SEU de sólo lectura puede consultar. Los modales de compilación,
referencias y comandos de edición conservan sus teclas y no anidan la vista.

La consulta usa la operación interna autenticada L400SRC READ, igual que SEU,
dos veces. Las dos observaciones deben coincidir con la revisión fijada y entre
sí. El servicio conserva NSS, autoridad *USE, tipo SRC, generación e integridad
como límites de acceso. L400SRC no es un comando del catálogo QSYS; no se crea
ningún *CMD para la vista. La validación del cliente exige las tres tablas del
formato existente, primera fila completa, UTF8/NUL/tamaño/revisión, resumen de
tracking/política UTC/conteo y spans canónicos completos. Rechaza datos ausentes,
versiones no admitidas, fechas gregorianas inválidas, huecos, superposiciones,
filas truncadas y fechas conocidas atribuidas a un legado desconocido.

Las secuencias siguen siendo ordinales1-based, no identificadores estables ni
números decimales editables. Los spans se mantienen compactos, con búsqueda por
índice y dibujo de la ventana visible; acepta hasta65537filas lógicas de64KiB.
Tabs se expanden por columnas, controles se muestran mediante reemplazo visible
y Unicode se recorta por ancho de pantalla. Left/Right desplaza sólo el texto.
Arrows/Page/Home/End y F13 navegan. La entrada de ordinal queda acotada al miembro;
el cursor aparece en el campo, F12 cancela el campo y F3 sale de la vista.

F12/F3 devuelve el mismo editor sin guardar ni compilar. Enter revalida de nuevo
y localiza la fila seleccionada en SEU, con columna1. F5 reconsulta la misma
revisión; cualquier error limpia primero el contenido observado. Un cambio de
fuente requiere cerrar, recargar SEU y reabrir. El snapshot es una observación
autorizada hasta la siguiente consulta, no vigilancia continua de permisos ni
snapshot global atómico. No hay cache persistente, reconexión automática,
fallback a archivos locales, reparación ni migración. El modo SEU local sin
runtime informa que la consulta necesita transporte autenticado.

## Validación y defectos corregidos

PASS1155Rust/90Python/fmt/build/Clippy/terminal;34checks nuevos nativos en SEU real
con TestBackend80x24/132x24. Cubren fila/columna inicial y retorno, locate fresco,
ordinales/límites/desplazamiento, Unicode/tabs/controles, ayuda, readonly/dirty/undo/
modales, legado genuino, cambio de contenido o metadata, corrupción, tipo fuente,
autoridad y desconexión al refrescar o localizar. El miembro consultado conserva
bytes/attrs, cero invocaciones de compilador y el mismo job. Los historiales y
cambios de owner/tipo son fixtures sintéticos privados; no son foreignUID/root0.
Regresiones refs37/options30/line48/column33/diagnostics41/source86/record49.

El primer intento agregó DSPCMD L400SRC por una suposición incorrecta: el lector
es interno y no existe como *CMD. El fallo nativo y su reproducción quedaron
guardados. Se usó la interfaz existente sin modificar controles del servidor.
Después, las regresiones detectaron que F20 había reemplazado la etiqueta F18
en la ayuda. Se agruparon F15/F18 como Errors para conservar ambas teclas visibles
a80columnas. No se debilitaron las aserciones previas. Las suites afectadas se
repitieron después de corregir; los fallos iniciales no se cuentan como PASS.

RC,21artefactos antes/después, copia comprimida recuperada y restauración nueva
sólo fullbase+delta están en evidence/seu-record-view-20261020.889272ee,95c,
bd45189,76archivos/72checkpoints anteriores,101copias físicas antiguas,19+20copias
recuperadas y18salidas originaltarget congeladas siguen preservadas. El cache
mutable/tmp se reutiliza después de verificar sus respaldos; reservas256MiB en
workspace y512MiB en/tmp, sin clonar otro entorno ni borrar datos/respaldos.

## Parciales

Se implementa consulta SEU. La edición de fecha/secuencia, numeración estable o
decimal editable y migración in-place siguen parciales. Esta tanda no requiere ni
realiza una migración; cualquier desarrollo posterior debe analizar autorización
y reversibilidad antes de modificar datos existentes. Símbolos/transitivas,
depurador, ABI/byref/ILE/SRVPGM/activación/RPG/SQL/DSPF/PRTF/aplicación y demás
originales F05–F13 continúan abiertos, sin agregar v2 ni aceptar G07 completo.

NOT_EXECUTED: ARM64 protegido CPYOBJ/RestrictSUIDSGID/root0/foreignUID/full/BPF/
LSM/ZFS/cgroups, PostgreSQL actual, ISO completa auth+C+jobs+PG+instalación+
persistencia+reinicio, Oracle y LLVM opcional. Sin GitHub/API/cuotas/fetch/push/PR/
CI/auth retry tras401, credenciales/identidad/acceso/host/seguridad/contenedores/
instalación/Andrex/main/merge/tag/release/deploy u Oracle dispatch. Las cuotas
actuales siguen desconocidas; descripción PR17 no intentada/pendiente, develop.
