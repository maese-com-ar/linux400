# D07AF — Selección del primer miembro en CPYSRCF

Estado: implementado y probado localmente el 20/10/2026, desde
00cc5b068757236a781dda4c0cf6258b6ed8e6bb (tree
abb1fc31c838139ec75f504e2d01894d8b528133, 683 archivos). Cierra una parte
original R08/F07 de administración de fuentes; no completa F07 ni la ISO.

## Contrato

```text
CPYSRCF FROMFILE(QGPL/QCSRC) FROMMBR(*FIRST) TOFILE(QGPL/DEST)
```

`*FIRST`, sin distinguir mayúsculas en el token, selecciona exactamente el menor
nombre canónico en orden léxico ascendente, igual al orden de nombres actual de
PDM. No afirma equivalencia con el orden físico de creación de miembros IBM.
Los nombres con punto se ordenan literalmente: A < A.C < A0 < A1. Un miembro
llamado FIRST sigue siendo un nombre literal si no lleva asterisco.

Tras autorizar biblioteca y archivo SRC para *USE, y dentro del bloqueo exclusivo
existente del catálogo, enumera como máximo 1001 entradas. Rechaza más de 1000,
el conjunto vacío, errores de directorio y cualquier nombre que no sea UTF8 o
componente canónico exacto en mayúsculas. No hay truncamiento, conversión lossy,
alias por case-fold ni selección dependiente de read_dir. Revisa todos los nombres,
pero sólo abre el contenido del miembro seleccionado. Un payload no seleccionado
corrupto no se convierte en dependencia automática.

El miembro elegido pasa por el snapshot existente: regular, un solo enlace,
nofollow, máximo 65536 bytes, UTF8 y metadata de registros íntegra. No salta un
primer miembro inválido para copiar otro. Las autoridades actuales del destino,
revisión fuente, TOREVISION, MBROPT, tipo, texto, registros y journal de publicación
mantienen su implementación anterior. TOMBR(*FROMMBR) recibe el nombre resuelto.
El éxito informa `First member selected: A.C. Member copied.`; una copia por nombre
conserva `Member copied`. El origen no se modifica.

REVISION valida la generación del miembro resuelto en esa solicitud, no una
identidad permanente del selector ni el orden de todo el archivo. Si se agrega un
nombre menor, una solicitud posterior puede seleccionar otro. Para fijar además
el nombre, el cliente debe usar FROMMBR explícito. La coordinación es la del
servicio, sin certificación de escritores externos o snapshot global.

La nueva capacidad dinámica exige también el *CMD CPYSRCF registrado, definición
actual y autoridad *USE/NSS mediante authorize_compiled. Es un comando existente,
a diferencia del lector interno L400SRC. El guard se limita al nuevo token;
la política general de dispatch de comandos fuente legados sigue parcial. No
cambia metadata79, política2.6, tipos, ABI, lockfile, dependencias ni parámetros.

No agrega *ALL, *LAST, patrones genéricos, copia masiva, selección en PDM, impresión,
conversión CCSID ni migración in-place. CPYMBR, ADDPFM, RMVM, DLTMBR y L400SRC
siguen exigiendo nombres exactos. No cambia defaults de CPYSRCF.

## Evidencia local

Baseline real: FROMMBR(*FIRST) rechazado con CPF0001 `Invalid object name: *FIRST`,
destino intacto. Tres tests Rust nuevos cubren orden, nombres y límite1000/1001.
PASS final: 1158 Rust, 90 Python, fmt/build/Clippy/terminal y 46 controles nativos
nuevos. Éstos usan servicio autenticado, CLI/alias, CL compilado y API C real,
metadata/defaults, texto/tipo/fechas, nombre literal FIRST, revisiones, ADD/REPLACE,
autocopia, conjuntos vacíos/límite/nombres inválidos, enlaces/FIFO/directorios,
tamaño/UTF8/metadata corruptos, CMD obsoleto o sin permiso, bibliotecas/origen/
destino sin autoridad y reinicio. UID propio y raíces privadas: atributos de
permisos/propietarios sintéticos no califican UID ajenos ni protección kernel.

El primer fixture falló después de 39 controles porque suponía A0 < A.C. Se
corrigió el fixture a A, conservando la aserción de cambio de selección y rechazo
de revisión vieja; el algoritmo léxico era correcto. FAIL y corrección quedaron
preservados. La suite final con guard CMD pasa 46 controles. Regresiones finales:
SEU registros34, referencias37, opciones30, registros fuente49 y servicio86,
236 controles. RC local PASS41.289s: smokes y backup/upgrade sintéticos; BPF sin
toolchain e instalación QEMU se omiten explícitamente. No aceptación instalada.

Una interrupción de acceso a Cloud recuperó el mismo workspace guardado en otro
worker y vació /tmp. HEAD00cc y los tres archivos pendientes conservaron SHA.
Los PASS de core y native46 se recuperaron por SHA de logs sin repetirlos. El cache
original congelado se copió a un nuevo /tmp y se reconstruyó offline sólo para
las cinco regresiones finales aún no iniciadas y el RC pendiente. No se instaló
ni sustituyó el entorno. Las copias previas19/20/21 se recuperaron otra vez de
sus tar persistidos con bytes/modos/SHA idénticos; no se afirma que sus antiguas
rutas físicas /tmp sigan existiendo. Pruebas originales y mapa de recuperación
se conservan. El patch pendiente tuvo además su propio tar antes del cierre.

Evidencias fuera del repo: evidence/source-first-member-20261020/VALIDATION.json,
RECOVERY-CONTINUITY.json, RECOVERED-PREVIOUS-ARTIFACTS.json y las salidas de cada
gate. Antes/después del RC se verifican 21 artefactos; copia comprimida con restore
fresco. Nuevo checkpoint incremental requiere fullbase ae4db37 y se comprueba con
clone/fetch locales, fsck y todos los blobs/modos/SHA. Sin repetir restore anterior.
Se preservan 77 archivos de historia/73 checkpoints previos, 101 copias físicas
antiguas, 18 salidas congeladas, ancestros00cc/889/95c/bd45189 y otros checkouts.
Los 54 commits históricos originales faltantes siguen faltantes. Reservas mínimas:
256MiB workspace y 512MiB /tmp.

## Pendientes y límites

Siguen parciales los demás selectores y operaciones fuente, política CMD uniforme
de comandos fuente legados, campos editables de fecha/secuencia, numeración
estable/decimal y migración revisada. No se tocó ningún dataset de usuario ni se
inició migración. Símbolos/transitivas/depurador/ABI/byref/ILE/SRVPGM/activación/
RPG/SQL/DSPF/PRTF/aplicación y pendientes originales F05–F13 continúan abiertos,
sin alcance v2 añadido.

NOT_EXECUTED: ARM64 protegido CPYOBJ/RestrictSUIDSGID, root0/foreignUID/full/
BPF/LSM/ZFS/cgroups, PostgreSQL actual, ISO completa auth+C+jobs+PG+instalación+
persistencia+reinicio, Oracle y LLVM opcional. Tests y SignOn previos no aceptan
esos gates. GitHub/API/cuotas/fetch/push/PR/CI/auth siguen suspendidos tras el
GET PR17 HTTP401 previo. PATCH de descripción no intentado/pendiente; cuotas
actuales desconocidas, sin atribuir fallos históricos a ellas. Último origen
publicado verificado a123837; PR17 último draft con integración develop.
Sin retry, credenciales/acceso/host/seguridad/contenedores/instalar/Andrex/main/
merge/force/tag/release/deploy ni dispatch Oracle.
