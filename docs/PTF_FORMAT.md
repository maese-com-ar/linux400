# Formato PTF y estado de mantenimiento

El creador produce **staging sin firma** para revisión. Firma/verificación,
confianza y revocación de claves, carga/aplicación/reversión/recuperación e
inventario instalado siguen pendientes originales R14/F09–F13. Los prototipos
runtime/server existentes no certifican esos contratos. Un checksum no es firma.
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

## Contratos que siguen abiertos

- Envelope firmado y binding exacto de manifest/contenido/modos/autoridades,
  trust roots y lifecycle/revocación de claves.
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
