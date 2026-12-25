# Formato PTF y estado de mantenimiento

El creador produce **staging sin firma** para revisión. La firma se realiza en
una estación independiente. El instalador registra la versión de `libl400`, el
perfil, la arquitectura y las huellas de los ejecutables. Las instalaciones
con este inventario admiten mantenimiento firmado desde rescate.
Ver [D13A](architecture/D13A-ptf-package-construction.md) y el
[plan maestro](plan/implementation_plan.md#f09--backup-restore-migraciones-y-ptfs).

## Operación en el sistema instalado

En el menú principal, `WRKPTF` muestra la versión de base, el nivel confirmado
en el IPL actual y los identificadores y huellas de los parches activos.
`F5` actualiza la lectura, `F10` alterna con la revisión de paquetes sin firma
y `F12` vuelve al menú. El supervisor publica únicamente estos datos en
`/run/l400/ptf-level` después de comprobar el arranque. Si falta el comprobante,
corresponde a otro IPL o está dañado, la pantalla informa que el nivel no
está disponible. Consultar los servicios y usar `DSPPTF` en rescate.

1. Guardar y [verificar una copia del disco](BACKUP_RESTORE.md). Apagar el
   equipo con `PWRDWNSYS`. Arrancar su medio de confianza en modo de rescate
   y entrar en la opción 6. `DSPPTF` muestra el nivel confirmado, las claves
   permitidas o revocadas, el paquete cargado, las operaciones pendientes y
   los últimos eventos. La consulta monta la raíz en sólo lectura.
2. Obtener por un canal independiente la huella SHA-256 de la clave pública
   Ed25519 codificada en DER. Compararla y registrarla con `TRUST`. Se parte
   de una lista vacía. `REVOKE` es permanente para esa huella y cancela cargas
   y aplicaciones diferidas de esa clave. En una rotación, verificar y
   registrar la nueva clave por el mismo procedimiento.
3. Preparar un volumen ext4 separado, etiqueta `L400PTF`. En su raíz colocar
   `package.tar.gz`, `signature` y `public.pem`. La clave privada permanece
   en la estación de firma. `LODPTF` compara la clave con la lista local,
   valida la firma y el archivo completo, después comprueba versión, destinos,
   modos y ELF. No ejecuta código del paquete. Hay una sola carga pendiente.
4. Revisar con `DSPPTF`. Elegir `APYPTF`, el identificador y `AHORA` para
   preparar los archivos en frío, o `IPL` para diferirlos al próximo inicio.
   Para retirar el nivel superior usar `RMVPTF`. Hay que confirmar disco,
   acción, identificador y momento. `CANCEL` cancela un pedido diferido o
   recupera los archivos previos a un cambio sin confirmar.
5. Arrancar desde disco. Se comprueban archivos y servicios antes de confirmar
   el nivel. Un corte entre reemplazos revierte al último nivel confirmado.
   Si el inicio de prueba falla antes de la confirmación, el siguiente IPL
   recupera el nivel anterior. Ante un archivo de contenido desconocido, se
   bloquea el inicio del servicio y se debe revisar la copia de recuperación.

El inventario privado reside en `/var/lib/l400/maintenance`. Se sincronizan
originales, intención, reemplazos y directorios. La operación sólo modifica
archivos regulares previamente inventariados. Cada versión requiere exactamente
su predecesora, con parche creciente y la misma versión mayor y menor. El
identificador empieza con letra mayúscula y contiene hasta 32 letras mayúsculas,
dígitos o guiones bajos. Se aceptan hasta 128 niveles y 64 MiB por paquete y
por conjunto expandido. Los destinos se enumeran en
[`l400_ptf_payload.py`](../scripts/runtime/l400_ptf_payload.py). Son rutas
reales bajo `/opt/l400/bin`, modo 0755. En full el loader y
`/opt/l400/hooks/l400-ebpf` (0644) se incluyen juntos. La validación de ELF
controla arquitectura, intérprete y segmentos. El firmante sigue siendo
responsable de la compatibilidad funcional.

Este canal no modifica el núcleo Linux, el arranque, el verificador, los
usuarios o los esquemas de datos. Los cambios que los requieran necesitan
un procedimiento separado de migración y restauración. Una instalación
anterior sin inventario no se adopta silenciosamente. No se reactivaron
instaladores de paquetes sin firma, scripts de paquetes ni el servidor HTTP.

## Antecedentes de la revisión de staging

[D13B](architecture/D13B-ptf-staging-integrity.md) añade inspección readonly del
staging canónico con `l400-ptf-create --verify-staging ARCHIVE`. Comprueba
estructura/inventario/hashes/CRC con límites, sin extraer ni ejecutar scripts.
Salida válida sigue indicando firma no verificada y aplicación no autorizada.
No verifica paquetes firmados ni convierte los prototipos runtime/server en
consumidores seguros. El checksum no vincula criptográficamente origen o modos.

[D13C](architecture/D13C-ptf-before-effects.md) retira la aplicación insegura del
prototipo de biblioteca: `apply_ptf`, `rollback_ptf` y `check_ptf` validan el ID
y retornan error explícito antes de archivos/prechecks/scripts hasta disponer de
confianza firmada, inventario y recuperación. No hay apply/rollback habilitado;
CONFIRM(*YES) o integridad D13B no sustituyen esos requisitos. El servidor HTTP
prototipo continúa sin calificar y no debe interpretarse como distribución segura.

[D13D](architecture/D13D-ptf-version-planning.md) implementa planificación pura
de las versiones explícitas del manifest: origen exacto, cadena ordenada,
IDs únicos activos y retiro inverso del último nivel. Devuelve valores en memoria
con revisión protegida contra planes obsoletos; no es inventario instalado ni
permiso/garantía de aplicación o rollback de archivos/datos. No habilita D13C.
Dependencias generales y compatibilidad de upgrade/downgrade siguen pendientes.

## Staging construido y probado

```
package.tar.gz
├── manifest.toml
├── checksum.sha256
└── files/<basename> ...
```

El manifest real del creador usa destinos como strings:

```toml
[package]
id = "PTF0001"
name = "Fix authority checks"
version = "0.2.1"
origin_version = "0.2.0"
release_date = "2026-10-19"
description = "Unsigned staging archive; requires independent trusted signature and reviewed application"

[files]
"l400-bootstrap" = "/usr/local/bin/l400-bootstrap"
"os400-tui" = "/usr/local/bin/os400-tui"
```

Cada payload lleva el modo declarado en su header tar. El creador no instala
esos destinos. `checksum.sha256` contiene SHA256 de manifest.toml y cada ruta
files/nombre, relativo al root del archive. Manifest/checksum tienen modo0644;
uid/gid/mtime tar y mtime gzip0, orden estable. No hay scripts incluidos ni
prechecks ejecutados por el creador. Fecha omitida queda vacía; no se inventa.

```sh
mkdir -m 700 ptf-staging
l400-ptf-create \
  --id PTF0001 --name "Fix authority checks" \
  --origin-version 0.2.0 --target-version 0.2.1 \
  --release-date 2026-10-19 \
  --files target/debug/l400-bootstrap:/usr/local/bin/l400-bootstrap:755 \
          target/debug/os400-tui:/usr/local/bin/os400-tui:755 \
  --output ptf-staging/PTF0001.tar.gz
```

Una lista --files, sin repetir el flag. Output obligatorio en parent existente,
privado y del UID actual; nunca se reemplaza un destino existente.1..128 fuentes
regulares single-link sin symlinks/FIFO/dispositivos,256MiB/archivo y512MiB total.
Basename ASCII1..128 único, destinos absolutos normalizados únicos, modos0..0777
sin setid/sticky. Opciones ambiguas/incompletas fallan con exit2; construcción
fallida exit1; éxito real o --help exit0. Staging temporal propio único, snapshot
streaming y publicación anclada por fd/sin clobber; no limpieza de nombres fijos.

## Firma separada del staging v1

La herramienta `scripts/runtime/l400_ptf_signature.py` se ejecuta en una estación
de revisión Linux con Python 3 y `/usr/bin/openssl`. Requiere una copia de
`l400-ptf-create` de confianza, indicada por el operador. El archivo original
permanece intacto. La firma separada contiene exclusivamente 64 bytes Ed25519.
El mensaje firmado concatena el prefijo binario
`b"Linux/400 PTF staging\x00Ed25519\x00v1\x00"` con **todos los bytes del
archivo comprimido**, incluidos los que determinan los modos de los archivos.

En estos ejemplos cada estación usa su propia configuración. El firmante
indica una clave privada Ed25519 PKCS#8 PEM sin cifrar, de su propiedad y sin
permisos para grupo u otros. El revisor usa una clave pública Ed25519 SPKI PEM
obtenida por un canal independiente y protegida contra cambios. La firma y el
paquete no proporcionan claves de confianza. El directorio de salida debe ser
privado y del usuario actual. Una firma existente nunca se reemplaza.

```sh
python3 -I scripts/runtime/l400_ptf_signature.py sign ptf-staging/PTF0001.tar.gz \
  --validator "$PTF_CREATE" --private-key "$SIGNING_KEY" \
  --signature ptf-staging/PTF0001.sig

python3 -I scripts/runtime/l400_ptf_signature.py verify ptf-staging/PTF0001.tar.gz \
  --validator "$PTF_CREATE" --public-key "$TRUSTED_PUBLIC_KEY" \
  --trust-policy "$LOCAL_POLICY" \
  --signature ptf-staging/PTF0001.sig
```

`--trust-policy` agrega al control criptográfico una lista local de claves
permitidas y revocadas. Sin ese argumento sólo se comprueba la clave explícita.
El operador aprovisiona el archivo y su ruta por un canal independiente. La primera
línea debe ser `L400-PTF-TRUST-V1`. Le siguen hasta 128 líneas, cada una con
`allow` o `revoke`, un espacio y el SHA-256 de la clave pública SPKI DER en
64 dígitos hexadecimales minúsculos. Sólo se admite una entrada por huella.
Para rotar, permitir ambas claves durante la transición y luego reemplazar
la entrada vieja por `revoke`. Una clave desconocida, revocada o duplicada
impide la verificación. El archivo debe pertenecer al operador o a root sin
escritura de grupo ni de otros. El recibo incluye `policy_sha256` para
identificar la lista usada. El operador aún debe garantizar su vigencia.

La herramienta copia el archivo una vez a un directorio temporal privado y
construye el mensaje con los mismos bloques. Al firmar exige primero el
resultado de `--verify-staging` y comprueba el SHA-256 de esa copia. Al verificar
exige primero una firma válida y después la misma inspección de integridad.
El resultado describe la copia identificada por su SHA-256 y la huella SHA-256
de la clave pública SPKI en DER. Sólo `verify` puede indicar `signature=VERIFIED`.
Ambas operaciones informan `application=NOT_AUTHORIZED`. Cualquier cambio
posterior obliga a verificar nuevamente los bytes que se vayan a consumir.

El límite de entrada es 513 MiB. Se necesitan dos copias temporales del tamaño
del archivo más el prefijo y memoria suficiente para la operación de una sola
vez de [OpenSSL pkeyutl](https://docs.openssl.org/3.5/man1/openssl-pkeyutl/).
La identificación de la clave sigue [RFC 8410](https://www.rfc-editor.org/rfc/rfc8410.html).
La verificación en esta estación no concede autorización de instalación.
El inventario y la TUI conservan su revisión de integridad independiente.

La prueba genera claves sintéticas en un directorio temporal y usa el creador
y verificador reales. Se ejecuta con
`python3 -B scripts/test/test_ptf_signature.py --validator "$PTF_CREATE"`.

## Distribución SERVICE

La estación de mantenimiento posee dos herramientas de confianza.
`l400-ptf-create` valida el staging y `l400-ptf-server` distribuye PTF por
GitHub Releases, copia local o TLS mutuo. El ensamblado de userspace
genera las dos juntas. La segunda es una aplicación Python aislada,
sin servicio de red en el sistema instalado. La estación necesita Linux
con `renameat2`, Python 3.11 o posterior con TLS 1.3 y `/usr/bin/openssl`.
Para armarla por separado, en un directorio de trabajo de confianza.

```bash
umask 077
cargo build --locked --release -p l400-ptf-create
python3 -I -B scripts/build/build_ptf_server.py target/release/l400-ptf-server
```

Entregar por vía independiente el identificador, versión de origen, perfil,
arquitectura y SHA-256 del archivo comprimido firmado. La política de
firmantes descrita arriba se administra por separado en cada estación.
Conservar en `$FUENTE` los tres archivos del paquete. Usar un directorio
padre privado y un nombre nuevo en cada recepción. Por ejemplo, para
un paquete de origen 0.2.0 en x86_64, ejecutar con Bash y las variables
previamente verificadas.

```bash
service=(target/release/l400-ptf-server)
expected=(--id PTF001 --origin 0.2.0 --profile full --arch x86_64
          --sha256 "$SHA256_PTF" --trust-policy "$POLITICA")
```

### GitHub Releases

Usar la estación conectada y el repositorio privado `maese-com-ar/linux400`.
Obtener también la versión de destino por un canal independiente. La etiqueta
es `ptf-ID-origen-destino-perfil-arquitectura`. Para el ejemplo corresponde
`ptf-PTF001-0.2.0-0.2.1-full-x86_64`. No se consulta `latest`.

Guardar cada token en un archivo propio de modo `0600`, en una sola línea.
Limitarlo a este repositorio y al permiso **Contents** necesario para la
[lectura de archivos](https://docs.github.com/en/rest/releases/assets) o la
[publicación](https://docs.github.com/en/rest/releases/releases).
Las variables de los comandos contienen rutas, nunca tokens. Mantener
esas credenciales fuera de la ISO, del volumen de rescate y del código.

Para recibir el paquete en un directorio nuevo con padre privado, ejecutar

```bash
"${service[@]}" github-fetch "${expected[@]}" --target 0.2.1 \
  --token-file "$ARCHIVO_LECTURA" --output "$RECEPCION"
```

Sólo con autorización expresa para crear la etiqueta y publicar la release,
usar el SHA completo de 40 caracteres del commit aprobado en GitHub.

```bash
"${service[@]}" github-publish "${expected[@]}" --target 0.2.1 \
  --token-file "$ARCHIVO_PUBLICACION" --commit "$COMMIT" --source "$FUENTE"
```

Se rechazan etiquetas, borradores y releases existentes. La estación valida
el PTF, crea un borrador, sube y vuelve a leer los tres archivos, comprueba
la vigencia del firmante y publica sin marcar la versión como última.
Comprueba después el commit de la etiqueta. Si falla, revisar el estado
remoto por la etiqueta y el identificador antes de reintentar. Puede quedar
un borrador o una publicación sin confirmar. Nunca se borran ni reemplazan
archivos remotos automáticamente.

El máximo absoluto por archivo es **2.000.000.000 bytes**. Se conservan
los límites más estrictos del formato instalable. `package.tar.gz` admite
64 MiB comprimidos y hasta 64 MiB de contenido total, `signature` mide
64 bytes y `public.pem` admite 8192 bytes. Se comprueban los tamaños
declarados y los bytes recibidos. Si se supera un límite, preparar PTF
independientes con versiones encadenadas y firmar cada uno por separado.

Verificar el recibo, que incluye la etiqueta, la release, los identificadores
de los archivos, el SHA-256 y el firmante. El estado `NOT_AUTHORIZED`
mantiene separadas la distribución y la aplicación. Trasladar sólo los tres
archivos a `L400PTF` y continuar en rescate con `LODPTF` y `DSPPTF`.
Las pruebas `test_github_http.py` y `test_ptf_github.py` simulan GitHub
sin credenciales reales, incluida la aplicación y reversión en un árbol local.

### Copia local y TLS mutuo

Para una entrega sin conexión usar los mismos datos independientes.

```bash
"${service[@]}" copy "${expected[@]}" --source "$FUENTE" --output "$RECEPCION"
```

Para la entrega remota usar una CA dedicada y certificados individuales
con uso de servidor o cliente según corresponda. El certificado del
servidor debe incluir su IP literal como SAN. Verificar los dos certificados
por otra vía y acordar el SHA-256 de cada certificado en DER. Este valor
es diferente de la huella SPKI de la clave de firma de PTF. Mantener
las claves TLS privadas, sin contraseña, modo 0600 y separadas de la
estación de firma. Ningún extremo necesita la clave privada de firma.

Definir `service` y `expected` como arriba en ambos equipos. La dirección
corresponde a la interfaz del emisor. En el emisor ejecutar una vez.

```bash
"${service[@]}" serve "${expected[@]}" --source "$FUENTE" \
  --address "$IP" --port 9443 --ca "$CA" --cert "$CERT_SERVIDOR" \
  --key "$CLAVE_SERVIDOR" --peer-sha256 "$SHA256_CERT_CLIENTE"
```

Al recibir `SERVICE READY`, ejecutar en el receptor.

```bash
"${service[@]}" fetch "${expected[@]}" --output "$RECEPCION" \
  --address "$IP" --port 9443 --ca "$CA" --cert "$CERT_CLIENTE" \
  --key "$CLAVE_CLIENTE" --peer-sha256 "$SHA256_CERT_SERVIDOR"
```

La oferta espera hasta 120 segundos una conexión. El protocolo
`l400-ptf/1` usa [TLS mutuo](https://docs.python.org/3/library/ssl.html)
con ALPN. La solicitud tiene 32 bytes de identificador ASCII rellenado
a la derecha con ceros y 32 bytes del hash binario. La respuesta contiene
tres enteros de 32 bits en orden de red y los tres valores en el mismo
orden. Son el archivo (hasta 64 MiB), firma (64 bytes) y clave pública
(hasta 8192 bytes). Se requiere cierre TLS completo. No hay listado,
nombres de rutas en la solicitud, ni operaciones de escritura remota.

Ambos extremos validan las firmas, el contenido y la correspondencia del
paquete con el pedido. La oferta vuelve a consultar la revocación antes
de enviar. El receptor lo hace antes de publicar el directorio completo.
Durante un fallo puede quedar un directorio privado `.l400-ptf-*` sin
publicar. Ignorarlo. Si existe el destino tras un error de sincronización,
comprobarlo y repetir en un nombre nuevo. Guardar los recibos de ambos
extremos. El recibo del emisor acredita el envío, el del receptor acredita
la verificación y publicación local. Los dos indican `NOT_AUTHORIZED`.
Trasladar únicamente los tres archivos verificados al volumen `L400PTF`
y continuar desde el paso 3 de la operación de rescate. La confianza del
disco y su estado instalado se vuelven a comprobar con `LODPTF`.

La prueba `python3 -B scripts/test/test_ptf_service.py --validator
target/release/l400-ptf-create` usa loopback, una CA temporal y dos
procesos. Cubre revocación durante la oferta, credenciales de terceros,
rechazo de destino, transferencia incompleta y lectura con el validador
de rescate.

## Contratos que siguen abiertos

- Distribución central de claves y administración delegada en línea.
- Migraciones entre versiones mayores o menores, dependencias ajenas a la
  cadena lineal de parches y cambios de núcleo o datos.
- Aceptación independiente de mantenimiento con operadores humanos.

Estos requisitos son originales y no se trasladan a v2. Tapes permanecen fuera
del subconjunto SERVICE acordado. Los paths históricos de caché/backup/auditoría
no constituyen evidencia de implementación. Las pruebas Cloud de D13A sólo
inspeccionan archives sintéticos; no aplican/extraen al host, generan claves o
certifican mantenimiento firmado.

## Inventario de staging D13E

La [biblioteca y pantalla](architecture/D13E-ptf-staging-inventory.md) consumen los
archives canónicos mediante el mismo verificador readonly D13B. UNSIGNED significa
integridad de staging, no firma ni origen acreditados. Entradas inválidas/legacy
son visibles como REJECTED; no se omiten para simular un cache válido. La pantalla
no ejecuta mantenimiento ni deduce instalación por texto de auditoría. El writer,
apply/rollback, confianza firmada y aceptación instalada conservan sus fronteras.

## Revisión de contenido D13F

El [verificador e inventario](architecture/D13F-ptf-content-review.md) conservan
nombre/destino completo/modo observado/bytes/SHA256 por payload, sólo después de
verificar el archive entero. La rama CLI --verify-staging agrega filas escapadas;
F4 en consola abre su revisión con scroll y retorno. Modo0000 se conserva, no se
infiere0644 del manifest. Firmas, procedencia, permiso, estado instalado y apply
siguen sin acreditarse: el resultado es staging UNSIGNED, no confianza ni Approval.
