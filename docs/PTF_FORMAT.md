# Formato PTF y estado de mantenimiento

El creador produce **staging sin firma** para revisión. Una herramienta offline
permite firmar el archivo y comprobar la firma con una clave pública explícita.
La distribución de confianza y revocaciones, carga, aplicación, reversión, recuperación
e inventario instalado siguen pendientes en R14/F09–F13.
Ver [D13A](architecture/D13A-ptf-package-construction.md) y el
[plan maestro](plan/implementation_plan.md#f09--backup-restore-migraciones-y-ptfs).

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
Quedan pendientes la autorización de destinos, la actualización segura de la lista y
la comprobación de la versión instalada.
El inventario y la TUI conservan su revisión de integridad independiente.

La prueba genera claves sintéticas en un directorio temporal y usa el creador
y verificador reales. Se ejecuta con
`python3 -B scripts/test/test_ptf_signature.py --validator "$PTF_CREATE"`.

## Contratos que siguen abiertos

- Integración de la firma con autoridades, revisión de destinos, distribución
  de claves de confianza, rotación y revocación.
- Verificación estricta antes de scripts, destinos o cualquier modificación;
  versiones, dependencias, perfiles, espacio y destinos permitidos por autoridad.
- LODPTF/APYPTF/RMVPTF/DSPPTF operacionales, revisión/inventario y auditoría con
  estados observables; mantenimiento inmediato/diferido al IPL.
- Apply atómico o recuperable, rollback compatible con datos/migraciones y cortes
  en cada etapa; pre/post scripts sólo dentro de un contrato autorizado.
- SERVICE local/remoto con transporte y validación apropiados. El servidor HTTP
  prototipo no valida firmas/checksums ni acredita distribución de confianza.
- Instalación, reboot/rescate y aceptación independiente de mantenimiento.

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
