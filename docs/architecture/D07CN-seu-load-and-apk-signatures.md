# D07CN: carga de fuentes SEU y firmas del runtime musl

Base D07CM: `a08f5f3db306f0a5836ed2020a873b1c70c1bc1f`, 23/10/2026.
Estado histórico D07CN: la instalación privada y los diagnósticos de rustc/Cargo
estaban pendientes de aprobación. [D07CO](D07CO-source-budget-native-versions.md)
registra la aprobación posterior, ensamblado y dos versiones completadas. Esta tanda no los ejecuta. El trabajo funcional independiente
corresponde a los controles de edición de fuentes originales de R08/F07.

## Defecto funcional reproducido y corregido

[STRSEU](../../os400-tui/src/screens/str_seu.rs) cargaba archivos existentes con
read_to_string(...).unwrap_or_default(). Una entrada que no era UTF-8 válido
se convertía silenciosamente en un buffer vacío editable. Escribir y guardar
ese buffer podía reemplazar el archivo que no se había podido leer.

Una prueba con un archivo sintético local reprodujo el defecto antes del cambio:
al escribir una letra, el editor marcaba el buffer vacío como modificado. La
misma prueba pasa después. No se usó una ruta denegada, cambios de permisos,
servicio instalado, interrupción de procesos o ensayo F09.

El constructor distingue un archivo nuevo (NotFound inicial, comportamiento
de creación conservado) de una carga fallida. El segundo caso conserva un
error explícito y deshabilita edición, guardado y compilación. La vista y ayuda
indican Source unavailable y las opciones F5/recargar o F3/F12/volver; el error
persiste al navegar. Las guards de save y de compilación también lo comprueban.
No se cambia read_only ni una autoridad del usuario para representar el error.

Una recarga fallida conserva las líneas, cursor, cambios y snapshot de undo que
ya estaban en memoria. No guarda sobre el archivo fallido ni lo recrea si fue
retirado. Una carga posterior válida elimina el error y restablece la edición,
respetando el modo read-only anterior. Las confirmaciones de descarte conservan
su recorrido existente. No se agrega historial, persistencia, playback o un
mecanismo de recuperación alternativo a F09.

PASS: **26 tests Rust locales** (21 del editor, 5 de comandos de línea), **5
nuevos**, Clippy de la biblioteca TUI con -D warnings y formato. Incluyen entrada
inválida, guardado bloqueado sin alterar bytes, recarga fallida con buffer/undo,
archivo nuevo, archivo ausente, error renderizado y read-only conservado.
Se probaron eventos y el render real con TestBackend, no una terminal instalada.

Las pruebas usan archivos temporales sintéticos y un L400_ROOT de fixtures
inicialmente vacío. No llaman al runtime, l400cmd o compiladores de programas. Se corrigieron
dos detalles de fixtures: el método de ayuda se llama contextual_help y un
miembro sin tipo explícito usa CLP/mayúsculas; los casos de C ahora lo declaran.
Las 467 pruebas de componentes del cierre anterior no se repiten ni se suman
como nuevas: el cambio de código de esta tanda está limitado a STRSEU.

Al cerrar se observó que el render CPF preexistente llama audit_event y escribió
957 bytes (nueve eventos TUI_CPF) en QSYS/QHST del root sintético. Se conserva
ese log mínimo como evidencia: estas pruebas no son libres de efectos de disco.
La ruta audit_event de audit.rs no invoca service::interactive_log ni el ensayo
F09; la cola sintética QUSRSYS/QEZJOBLOG no existía. No se alteró ese hook ni
se repitió/suprimió para presentar una prueba pura. No hubo servicio instalado,
catálogo o usuario real involucrado.


## Firmas APK verificadas con herramientas existentes

Se descargó como dato público la
[clave oficial Alpine](https://alpinelinux.org/keys/alpine-devel@lists.alpinelinux.org-6165ee59.rsa.pub).
PEM SHA256:
`207e4696d3c05f7cb05966aee557307151f1f00217af4143c1bcaf33b8df733f`.
SPKI DER SHA256:
`8a70fc55f1a6fb2a392ad5a3e71aff82a637b2b33659c046f6b6a909bb5d1ab7`.
No se creó una clave privada, instaló un keyring o cambió confianza del host.

OpenSSL 3.5.7 ya instalado verificó las firmas RSA/SHA1 del formato APKv2 sobre
los streams comprimidos correctos: **índice oficial, libgcc 15.2.0-r5 y musl
1.2.6-r3: Verified OK**. El índice leído tiene exactamente los bytes fijados en
D07CM. Después se verificó la cadena completa:

1. Firma del índice con la clave oficial.
2. Digest Q1 del control de cada paquete contra su entrada del índice firmado.
3. Firma propia del control de cada APK con la misma clave oficial.
4. SHA256 del payload contra datahash del .PKGINFO firmado.

Tres controles de datos firmados alterados y dos payloads alterados fueron
rechazados. Sólo se alteraron copias temporales de verificación, retiradas al
terminar; los cinco archivos comprimidos conservan sus hashes originales.
Ningún APK, script, loader, rustc o Cargo descargado fue ejecutado. Se usaron
Python de inspección y /usr/bin/openssl ya existentes.

La raíz de confianza de esta comprobación es el sitio oficial por HTTPS,
validado con las CA existentes. No se encontró un keyring Alpine previo en las
dos rutas de proyecto revisadas; no se afirma un pin offline anterior,
atestación de revocación/rotación o una cadena X.509 propia para la clave RSA.
Ese límite de bootstrap se conserva en el
[recibo de firmas](../plan/native-musl-apk-signatures-20261023.json).

La consulta documental a wiki.alpinelinux.org/wiki/Apk_spec devolvió HTTP403 y
no se reintentó ni se obtuvo por otra vía. Un path supuesto de documentación
GitLab devolvió 404, no una denegación de autorización. Estos resultados no se
confunden con las verificaciones criptográficas efectivamente completadas.

## Frontera pendiente

La [propuesta privada](../plan/native-musl-provision-proposal-20261023.json)
actualiza las firmas a PASS y conserva intactos los dos argv solicitados para
aprobación. No se ensambló toolchain/runtime ni se ejecutaron esos diagnósticos.
Native-musl/build/enlace/release siguen sin calificar; firmas válidas no prueban
compatibilidad del compilador o del programa.

La edición por columnas ya existía y no se presenta como faltante nuevo.
R08/G07 aún requiere el recorrido catalogado/autoridades/PDM-SEU/CALL instalado
y depuración nativa/multilenguaje. Las partes que atraviesan el circuito
excluido no se ejecutan ni se extraen por otra ruta. PF/LF tipados/atomicidad,
ILE general y Db2 conservan sus contratos/dependencias pendientes; no se
inventan formatos o semántica RPG/DDS de fuentes denegadas.

F09 y sus cinco archivos permanecen intactos. ISO/full/ARM64 y aceptación
instalada no ejecutados. SLS/TIMI excluidos; Code for IBM i/TN5250 futuros,
fuera del cierre actual. Misma WIP/PR17 draft/develop, sin editar PR, merge,
tags, Actions, cambios de seguridad/credenciales o nuevos backups.
