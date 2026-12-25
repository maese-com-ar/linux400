# D05BE — Copia e integridad de data areas existentes

Implementado localmente el 20/10/2026 desde
7afd919ae16147e8f2a06ff6b1441e4edb0b0a51, tree
d2924e14e1ce5afe65574f246b6c28d8812fb193, 687 archivos.

## Requisito y criterio original

R02 exige lifecycle de objetos tipados; R06/F05 exige data areas integradas al
servicio. D05A declara expresamente pendientes copia e integridad para este tipo.
F11 exige verificar caminos de autoridad, corrupción y recuperación, conservando
trazabilidad al requisito. Se eligió ese parcial ya existente, sin añadir tipos,
selectores ni otra familia de comandos. Baseline nativo: CPYOBJ rechazaba CHAR,
LGL y DEC como objetos que no eran programa/comando, y CHKOBJINT no admitía su
contenido. No era un bloqueo de hardware o PostgreSQL.

Criterio satisfecho: los tres formatos actuales se copian con valor, descriptor y
texto exactos a un objeto independiente privado; se verifica su integridad lógica
sin revelar el valor, reparar ni adoptar metadata. Autoridad insuficiente, ID
obsoleto, colisión, archivo inseguro o corrupción no alteran el origen ni publican
una copia. El journal recupera la publicación con la misma identidad y payload.
Esto no declara completos R02/R06/F05/F09/F11 ni aceptación A06/G05 instalada.

## Operación

```text
CPYOBJ OBJ(QGPL/BALANCE) OBJTYPE(*DTAARA) TOOBJ(QGPL/COPY)
CHKOBJINT OBJ(QGPL/COPY) OBJTYPE(*DTAARA)
```

CPYOBJ admite los selectores exactos, OBJID y DATA(*YES) existentes. El default
OBJTYPE(*ALL) y las formas LIB/TOLIB también reconocen DTAARA. DATA(*NO) conserva
su rechazo para objetos que no sean archivos de base de datos; no agrega resize,
conversión, reemplazo, copia masiva ni nuevos defaults. El destino debe estar
ausente, con *CHANGE sobre su biblioteca; el origen exige *USE de biblioteca y
objeto. QTEMP mantiene el contexto privado de cada job.

La copia usa el mismo journal de payload que CRTDTAARA, con comando CPYOBJ en la
auditoría. Conserva bytes exactos de user.l400.data_area y texto, crea ID nuevo,
propietario actual y *PUBLIC *EXCLUDE, y publica un carrier vacío 0600 sin bits de
ejecución. No hereda grants privados ni manifiesto de programa. CHGDTAARA sobre
la copia no cambia el origen. No se modifica ningún dataset real existente.

CHKOBJINT conserva la tabla CHECK/RESULT/DETAIL y devuelve METADATA, AUTHORITIES
y CONTENT. DETAIL describe tipo/longitud o precisión/escala, nunca el valor. No
fabrica checksum, firma o historia; verifica el formato lógico existente. REPAIR
sigue limitado a *NO y OBJID conserva la comprobación de selección previa.

## Validación compartida

Ambos caminos usan un snapshot interno de data_area/catalog.rs. Abre mediante
O_NOFOLLOW/O_NONBLOCK; rechaza symlinks en el camino, carrier no regular, múltiples
enlaces o contenido no vacío. Verifica tipo *DTAARA y atributo DTAARA, identidad,
owner/UID, tamaño cero, timestamps y versión de datos, texto acotado y coherencia
de manifest/flat/UID projection de autoridad. Se conserva la autorización del
servicio; no se aceptan identidad ni permisos del request.

Obtiene el payload por el FD y usa Area::decode/encode de los formatos actuales:
L4A1 CHAR imprimible hasta2000 bytes, L4A2 LGL0/1 y L4A3 DEC exacto hasta63 dígitos
con escala explícita. No duplica parsers ni normaliza datos corruptos. Valida
estabilidad dev/inode/mode/UID/GID/len/mtime/ctime/nlink del FD y del camino al
terminar. Es una observación coordinada por el lock de catálogo del servicio,
no attestation o snapshot global de escritores Linux externos.

No cambia schemas de datos, metadata79, política2.6, tipos, parámetros, ABI,
lockfile o dependencias. Los caminos de copia/integridad PGM/MODULE/CMD y el guard
de comandos fuente D07AG mantienen su código. No se instalan herramientas ni
se cambia el host, NSS o el perfil kernel.

## Evidencia local

PASS: 1162 Rust, 90 Python, fmt/build/Clippy/terminal; 79 controles nativos nuevos.
Incluyen los tres tipos, CHAR2000, DEC63/31 y valor mayor que2^53, copia por ID,
privacidad, independencia, colisiones, DATA(*NO), selección genérica, no repair,
14payloads corruptos,12atributos corruptos, payload ausente/carrier no vacío,
symlink/hardlink/FIFO/directorio, permisos sintéticos de origen/biblioteca,
QTEMP entre sesiones, C y CL compilados, auditoría y reinicio. Los fixtures son
nuevos, privados y del UID propio; ownership/grants sintéticos no califican
identidades ajenas ni protección ARM64.

Tres tests Rust nuevos verifican copia/lectura lógica y corrupción sin reparación,
y reconstruyen dos estados de interrupción a partir del journal real de copia,
antes/después del Move para los tres formatos. Dos recover conservan payload e
ID exactos y el origen. Es inyección de estado de journal en fixture, no corte
eléctrico o caída física. No se migra formato ni se replayea un programa.

Regresiones PASS: decimal52 con C/COBOL/CL reales, escalares lógicos59, expresiones
lógicas30 y compilación86; total227. RC44.313s PASS local, smokes y backup/upgrade
sintéticos. BPF sin toolchain y QEMU install se omiten explícitamente. Los21
artefactos conservan sus SHA antes/después RC y tienen tar con recuperación nueva
verificando bytes/modos/SHA. Los oráculos incluidos no se suman dos veces.

FAIL preliminar de build: retorno opaco de fingerprint capturaba vida útil de
Metadata y causaba E0716. Se corrigió a una tupla FileState propia, sin cambiar
campos ni controles. Log y corrección preservados; core final completo y native
pasan. El formatter y ese build preliminar fueron lanzados sin esperar el fin del
formatter; ambos terminaron antes de la corrección. No se acepta ese intento:
el gate final comenzó después de fuente completa y formatter finalizado.

Evidencia fuera del repo en evidence/data-area-lifecycle-20261020/VALIDATION.json,
BASELINE.json, BUILD-CORRECTION.json y cada log/recibo. Nuevo checkpoint incremental
requiere fullbase ae4db37 y se restaura en directorio nuevo con bundles locales,
fsck y todos los blobs/modos/SHA. No se repite un restore viejo ni batch35s.
Se preservan7afd/8894/00cc/bd45189,79archivos de historia/75checkpoints previos,
101copias físicas antiguas,19/20/21recuperadas equivalentes con su mapa histórico,
21copias FIRST y21source-policy,18salidas congeladas y otros checkouts/refs. Los54
commits históricos originales faltantes siguen faltantes. Reserva256MiBworkspace/
512MiBtmp, sin borrar respaldos para acomodar el lote.

## Pendientes y aceptación externa

Data-area ABI tipada general, Unicode/tipos adicionales acordados, locks de
aplicación, transacciones conjuntas, migración y backups coordinados no se cierran
por copiar un objeto. F05–F13 siguen requiriendo recursos/registry/políticas,
mensajes/writers, recovery, multiusuario/admin, instalación y mantenimiento
firmado. F07 lenguajes/ABI/SRVPGM/SQL/DSPF/PRTF/depuración/aplicación sigue parcial.
Sin alcance v2 añadido.

NOT_EXECUTED: ARM64 protegido CPYOBJ/RestrictSUIDSGID, root0/foreignUID/full/
BPF/LSM/ZFS/cgroups, PostgreSQL actual, ISO completa auth+C+jobs+PG+instalación+
persistencia+reinicio, Oracle y LLVM opcional. SignOn y conteos históricos no
aceptan esos gates. GitHub/API/cuotas/fetch/push/PR/CI/auth suspendidos tras el GET
PR17 HTTP401 previo; PATCH de descripción no intentado/pendiente, cuotas actuales
desconocidas. Último source publicado verificado a123837, PR17 último draft a
develop. Sin retry, credenciales/acceso/identidad alternativa/Andrex/main/merge/
force/tag/release/deploy ni Oracle dispatch.
