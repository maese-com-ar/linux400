## 2026-12-25 UTC · Distribución de PTF

La auditoría de las 23:51 UTC tiene SHA-256
`fee05409dbf6e4e5a57954c8a2b124a0a30fb17b699529fdb8317194123918cf`.
Se actualizó `proc-macro2` de 1.0.107 a 1.0.108 en nueve locks.
Se comprobaron las 61 entradas, 31 dependencias directas y 231 versiones
del registro, Berkeley DB, Alpine, insumos nativos y herramientas de medios.
Rust estable sigue en 1.101.0. El nuevo transporte usa la biblioteca
estándar de Python y el verificador de firma existente.

La resolución de los 13 locks usó una copia privada del índice de Cargo y
la auditoría cotejó las versiones con los registros en línea. En la segunda
comprobación en línea expiraron dos consultas. Al repetir `cargo update
--dry-run --verbose` para la raíz y `rpg_frontend/native_example` ambas
resolvieron cero cambios. Se mantienen las 81 restricciones de las
[29 transitivas pendientes](#restricciones-transitivas). N08 sigue abierto.
Los 25 ensayos de GitHub pasaron con Python 3.14.8 y OpenSSL 4.0.3 del
equipo, y con el SDK aislado de Python 3.15.3 y OpenSSL 4.1.1.

## 2026-12-25 UTC · Revisión para la aceptación de RC18

La consulta de las 20:56 UTC, con los 13 locks, Berkeley DB, el caché
actualizado de Alpine y las herramientas de medios, tiene SHA-256
`b9cc110b5267b26b1e083dfda5376e666ab022d0b74104a2898ed753880bc656`.
Sólo cambiaron los horarios frente al informe de las 19:55. Se cotejaron
las 61 entradas, las 31 dependencias directas y las 231 versiones del
registro. Cargo mantuvo los 13 locks. Coinciden los 81 límites de versión
de los consumidores de las [29 transitivas pendientes](#restricciones-transitivas).
N08 sigue abierto hasta poder actualizar los consumidores y volver a probar.

Para reproducir RC18 se usa el [informe de las 17:54](#insumos-0be8d35f)
del índice de Alpine con el que se generaron ambas ISO. El inventario de
Cargo coincide en los 248 paquetes. Se cotejaron las huellas de las 16
declaraciones locales pendientes con sus manifiestos de origen.

## 2026-12-25 UTC · Diagnóstico de carga

El [informe por ronda](architecture/installed-capacity.md#diagnóstico-por-ronda)
usa la biblioteca estándar y el verificador de la prueba existente. La
consulta completa de las 19:55 UTC tiene SHA-256
`708f5000d21d0750c398f03ae4c084b1dd019dcdcb28d093bb902deae7b7b59c`.
Frente a la de las 19:39 UTC sólo cambiaron los horarios. Se cotejaron
61 entradas, 23 manifiestos y 13 locks. Se mantienen las 31 dependencias
directas, los 81 rechazos para las 29 [versiones transitivas](#restricciones-transitivas)
y el índice actualizado de Alpine en el caché separado.
Se probó el lector con Python 3.14.8 y con el SDK privado de Python 3.15.3.

## 2026-12-25 UTC · Guía de comandos y copia del índice de Alpine

La consulta de las 19:38 UTC detectó un nuevo índice x86_64 de
`community` en Alpine 3.25. Se conservó el caché de las ISO de
`0be8d35fa85e` y se actualizó una copia para el siguiente trabajo.
El índice de `main` se mantuvo. El de `community` pasó a
`73cc800aa68f9a3a0ed4ed2766be7d90a5c19dbd2acf5e2fbd33151767e01f1d`.

Se compararon entradas completas de los dos índices y los SHA-256 de
los archivos de ambos cachés. Cambiaron 14 nombres de las familias
`librime` y `mpd`. Los 187 paquetes de `main` y los cinco de
`community` en el caché mantuvieron versiones y contenido. El constructor
aislado aceptó los dos índices sin red y `apk verify` verificó age, cpio,
gnucobol, libcob4 y shadow. Índice local de esta comparación
`145396fcf0c74973f261d02efbdd4a5009a842610bd1d3d26bbd15511d8c49f9`.

La repetición con el nuevo índice, iniciada a las 19:39 UTC, dio
`24330953c936bd06ad9e3d144ceb8b1b709a0c28f5db9dee66a47d2846078292`.
Se comprobaron 61 entradas, 23 manifiestos y 13 locks. El cambio frente
a las 17:54 UTC se limita a los horarios y a `alpine.community`.
Las 31 dependencias directas siguen vigentes. Persisten las
[29 versiones restringidas por terceros](#restricciones-transitivas)
con 81 rechazos de Cargo. Para verificar las ISO anteriores, usar el
informe que incluye el índice con el que se construyeron.

<a id="insumos-0be8d35f"></a>

## 2026-12-25 UTC · Identidad de los sistemas de archivos

La consulta de las 17:54 UTC produjo
`6559f6a8ddb813bf6ecfba4b6ae0bdf2379f28c28df9150878086107ebbbce44`.
El único cambio desde las 17:33 UTC son las dos marcas de tiempo. Se
comprobaron los 61 insumos, 23 manifiestos, 13 locks, los índices de
Alpine, los paquetes nativos, las herramientas de imagen y Berkeley DB.
Siguen vigentes las 31 dependencias directas y la excepción de las
29 transitivas que Cargo rechazó en 81 resoluciones.

Con `libc 0.2.192`, el tipo de `statfs.f_type` difiere entre los
destinos GNU y musl de x86_64. El análisis de musl detectó cuatro
conversiones redundantes. La lectura común mantiene el descriptor
abierto y compara los dos tipos mediante una conversión sin pérdida.
Para comprobar ambos destinos con la misma resolución de Cargo,
configurar el enlazador de musl y ejecutar

```sh
cargo clippy -p l400 --locked --all-targets -- -D warnings
cargo clippy -p l400 --locked --all-targets --target x86_64-unknown-linux-musl -- -D warnings
cargo test -p l400 --locked --lib persistence:: boot_id:: service::peer_namespace:: cgroup::
```

## 2026-12-25 UTC · Control de trabajos CL

La auditoría de las 17:33 UTC produjo
`33f46118af1c53c3b3865b15ca00f871d5693a206b2ed411d4e601213f598063`.
Cambian sólo los horarios respecto de la consulta de la terminal de las
16:47 UTC. El arbitraje de admisión usa la biblioteca estándar de
Rust 1.101.0. Se verificaron 61 entradas, 23 manifiestos y 13 locks,
incluidos los insumos de los medios y Berkeley DB. Las 31 dependencias
directas siguen vigentes. Se conservaron los 81 rechazos de Cargo para
las 29 [versiones restringidas](#restricciones-transitivas).

## 2026-12-25 UTC · Terminal y medios de recuperación

Al revisar la terminal apareció `kasuari 0.4.14` en el índice oficial.
Las [notas de versión](https://github.com/ratatui/kasuari/releases/tag/v0.4.14)
describen el nuevo desempate entre soluciones de distribución de pantalla.
Se actualizó la dependencia de `ratatui-core 0.1.2` en los tres locks
afectados. Las dos descargas, para desarrollo y construcción nativa,
coinciden con el SHA-256 del registro
`82a1d2c63c83d511300a4f78d20b31379a10a8196501907b3a15fa18b6ed8278`.

```sh
for manifest in Cargo.toml dspf_tui/Cargo.toml source_tools/Cargo.toml
do
  cargo update --manifest-path "$manifest" -p kasuari --precise 0.4.14
  cargo tree --locked --manifest-path "$manifest" -i kasuari
done
```

La siguiente consulta detectó un cambio del índice x86_64 de Alpine
3.25 en `community`. Se conservó el caché original. En una copia
independiente se instaló el índice de SHA-256
`10580989ab771277613bfd7b9a80ea2c417b8586924d362ccb9e95076db75f09`.
`apk` comprobó ambos índices sin red y las firmas de los cinco paquetes
de `community`. Las versiones de age, cpio, gnucobol, libcob4 y shadow
seguían vigentes. El índice de `main` mantuvo
`08967caab1901336c6c3378bb9130cb275f2bcebe99ba616685adef7dfd469da`.

El inventario de las 16:47 UTC tiene SHA-256
`946eee70c73ba8804a4a30ad022c473e7f00480234e700d2e7ed4f883d188355`.
Se cotejaron 61 entradas, 23 manifiestos, 13 locks, los dos destinos
de Alpine, Berkeley DB, los insumos nativos y las herramientas de
preparación de las ISO. Las 31 dependencias directas estaban al día.
Quedan 29 de las 231 combinaciones de paquete y versión con límites
de sus consumidores. Se conservaron los 81 rechazos de Cargo y el
[detalle de las restricciones](#restricciones-transitivas).

## 2026-12-25 UTC · Verificación de imágenes de diario en N06

La comprobación de las 15:11 UTC con PostgreSQL 19.0, Berkeley DB,
el caché Alpine de los dos medios y las herramientas de construcción
produjo `ab0bd82ac7e630e6ebbe116481cedb138cb26af0d42ddb81c96c4b3e31c1dcad`.
Los 61 archivos coinciden con el commit de las ISO. Sólo cambiaron las
marcas de inicio y fin respecto de la auditoría de construcción. Continúan
las 29 restricciones transitivas. El verificador sigue usando psql de
PostgreSQL 19 y la biblioteca estándar de Python.

## 2026-12-25 UTC · Calificación de los dos perfiles y del compilador CL

El inventario `754490d1e79a6ccf199a307abbf846e104b5ecdf7708bf444781c21638483080`
corresponde a la segunda consulta para `0885105e38a4`. Salvo las horas
de inicio y fin, coincide con el informe usado para construir los medios
(`d6d1513df9278ce7d490b408f738e1f12c1602af0ec8a5e27568e2c04ea8b6e9`).
Se cotejaron las 61 entradas con el commit, los 23 manifiestos y los
13 locks con Cargo. Las 31 dependencias directas estaban en sus versiones
estables. Entre las 231 combinaciones de paquete y versión del registro
persisten 29 excepciones por límites de sus consumidores, con 81 rechazos
al pedirle a Cargo la versión estable superior. Se mantiene el criterio
de actualizar en cuanto se disponga de una resolución compatible y repetir
las pruebas del componente afectado.

El GCC privado de desarrollo en Linux x86_64 incluía los archivos de C.
Al enlazar `clc` con LLVM faltaba el nombre de enlace `libstdc++.so`.
Se extrajeron [libstdc++-16-dev](https://archive.ubuntu.com/ubuntu/pool/universe/g/gcc-16/libstdc++-16-dev_16.2.0-3ubuntu1_amd64.deb)
y [libstdc++6](https://archive.ubuntu.com/ubuntu/pool/main/g/gcc-16/libstdc++6_16.2.0-3ubuntu1_amd64.deb)
de Ubuntu amd64, revisión `16.2.0-3ubuntu1`. Se cotejaron las dos
sumas SHA-512 con el índice de APT. El archivo compartido del paquete
coincidió byte por byte con el instalado. Se mantuvo aislado el directorio
de desarrollo. Para repetir con ese SDK, en un proceso con `gcc` y `cc`
de GCC 16.2, definir `SDK_CXX` como la raíz de extracción de ambos paquetes
y `LLVM_SYS_231_PREFIX` como la raíz de LLVM.

```sh
export LIBRARY_PATH="$SDK_CXX/usr/lib/gcc/x86_64-linux-gnu/16"
export LD_LIBRARY_PATH="$LLVM_SYS_231_PREFIX/lib:$SDK_CXX/usr/lib/x86_64-linux-gnu"
test "$(realpath -e "$(cc -print-file-name=libstdc++.so)")" = \
  "$SDK_CXX/usr/lib/x86_64-linux-gnu/libstdc++.so.6.0.36"
cargo test --locked -p clc --features llvm-backend -- --test-threads=1
cargo build --locked -p clc --features llvm-backend
cargo clippy --locked -p clc --features llvm-backend --all-targets -- -D warnings
```

Se verificaron 158 pruebas, la construcción y Clippy. El registro
inicial conserva el fallo del enlazador. Los medios usan sus propias
bibliotecas de Alpine.

## 2026-12-25 UTC · Entrega de respuestas CL por socket Unix

A las 12:35 UTC se cotejaron las 61 entradas de `ec216c4e4eb4`,
incluidos los 13 locks, los insumos nativos y los medios. Se confirmó
Rust estable 1.101.0 y la vigencia de las 31 dependencias directas.
Se usó la interfaz de `libc` ya resuelta. Se mantienen 29 versiones
transitivas pendientes y los 81 rechazos de Cargo por rangos de terceros.
SHA-256 del informe
`11bb027979a95b9ed69ad1cfaf13af4a40531bbb8dd010438d77171a4776f58c`.
Se repitió el control a las 12:46 UTC antes de iniciar la nueva
construcción. Se verificaron los mismos insumos y limitaciones.
SHA-256 `d6d1513df9278ce7d490b408f738e1f12c1602af0ec8a5e27568e2c04ea8b6e9`.

## 2026-12-25 UTC · Compilación nativa y filas de la consola

El informe de las 11:40 UTC aún registraba `cc` 1.15.0. La auditoría
de las 11:53 detectó [cc 1.16.0](https://crates.io/crates/cc/1.16.0),
publicado a las 11:43 UTC. Se actualizó el requisito de construcción
de `libl400`, el lock del espacio de trabajo y el de `cl_compiler`.
El índice, la API y las dos descargas de Cargo para Linux y Alpine
coinciden en SHA-256
`7739e4728d64ba8d226aaa7b43327ae0f9c96845bd55e846e2611132900b3be4`.
Ambos árboles resuelven el cambio sin conexión.

La TUI usa directamente `unicode-segmentation` 1.14.0 para distinguir
columnas visibles de posiciones en UTF-8. Esta versión ya estaba
resuelta por Ratatui. No se añadió otro paquete al lock. Se repitió
el control de los 23 manifiestos, los 13 locks, las 31 dependencias
directas, las 231 versiones de registro, las herramientas nativas y
los insumos de los medios. Persisten los mismos 81 rechazos para 29
versiones transitivas. Sin otros cambios de versión compatibles.

| Auditoría UTC | SHA-256 |
| --- | --- |
| 11:40 inicial | `3e5c06210029eb2f62e5ef1e0a907ba959e65e0894de0c4bd0d3177151cea8f7` |
| 11:53 actualización disponible | `4319afae2722f25462307c3e44e1ce76088d00823ab05c77c1f879a08610f6e3` |
| 11:55 posterior al cambio | `af7106ad78254122d96732a1a82ca175466dae90616da63f227d5de319bb78d2` |
| 12:08 insumos antes de construir los medios | `c19aaf4927394b255bc11e5bfaffa7878229be001f12cde25ee6f39898b0f929` |

## 2026-12-25 UTC · Clasificación batch con PostgreSQL 19

Se cotejaron con Git los informes de las 11:27 y 11:33 UTC. SHA-256
`38879283ac14ca1a98660b48ae5d812ba150ae899d97feb917e62b1ddfa7bdd8`
y `ce63be39362b21c9b1421cdf3b8612933a313b21f879ff1110e8b2c8d9856d06`.
Las 61 entradas incluyen los 13 locks y los insumos del SDK y de los
medios. Sin actualizaciones compatibles. Continúan las mismas 29
versiones transitivas limitadas en 81 resoluciones. Se comprobó la
imagen privada de PostgreSQL 19.0 sobre Alpine para las pruebas
locales del servicio. Rust estable 1.101.0. SHA-256 del índice del
SDK de `a4c18a8dcae2`
`49a8fd473af5bed34895e2edaea9d8b91d04d091e66cd9672d758ffbcfa3ae2d`.

## 2026-12-25 UTC · CALL privado y plazos de batch

Auditoría de las 11:19 UTC. SHA-256
`778c9a6c73d30550003c7e1efb5d20216e578530280431831e979e24d0aec552`.
Se verificaron 61 entradas, 23 manifiestos y 13 locks, incluidos
los SDK nativos y el entorno de los medios. Las 30 dependencias
directas están al día. Se conservan las 29 versiones transitivas
restringidas por los consumidores con 81 rechazos de Cargo.
La causa del corte se obtiene del contexto existente del servicio.

## 2026-12-25 UTC · Adaptador DSPF de la consola

Los informes de las 11:13 y 11:17 UTC registran el modelo en las pruebas
de la TUI y la reutilización de su adaptador en la aplicación. SHA-256
`bd7a463e9c8607919bd2841a019c5d7d068afc510fc438e1d5bd0ac71bb522f7` y
`a546c5db2f5c2cd77da68a54dfd129ff26dccc31dfe77c320a6b7242239fb5ec`.
Los 13 locks mantienen las 231 versiones de registro comprobadas.
Crossterm 0.29.0, Ratatui 0.30.2 y ratatui-core 0.1.2 ya están
en las versiones estables comprobadas. Persisten las mismas 29
versiones limitadas por los consumidores en 81 resoluciones.

Se incorporó `l400-dspf-tui` al lock principal como dependencia local.
El componente conserva su espacio de trabajo y su lock para las pruebas
independientes. El constructor de RPG registra su manifiesto entre las
entradas de Cargo. El lock principal tiene 248 paquetes. En los metadatos
de Cargo hay 17 paquetes locales y 16 sin declaración de licencia o
archivo de licencia, incluido el adaptador. Pendiente de decisión del
titular para G13.

## 2026-12-25 UTC · Consultas de versiones con demoras de red

Se conservaron los tres informes incompletos por tiempos de espera en
`objc2-core-foundation`, `palette` y el establecimiento de TLS para GRUB.
La auditoría anterior al cambio terminó completa con SHA-256
`4ef30e971a33adf6c0502cc2b8d8a6b27f1c1b633f8a7b25e081d72eacf54014`.
Se repitió desde las 11:11 UTC con el comprobador actualizado. SHA-256
`44e9bbfd33cc036d3067c00a63d34fd2de235fec697cd6511cc650a177d951ce`.

Cada GET de metadatos que vence admite otros dos intentos con la misma
URL. Una respuesta parcial se descarta. Las respuestas HTTP, incluidos
403 y 429, y los errores de confianza no se reintentan. Tras el último
vencimiento el dato sigue pendiente. Python 3.14.8 y 3.15.3 reprodujeron
los casos de consulta sin agregar dependencias. Se revisaron 61 entradas,
los 13 locks y 30 requisitos directos. Las 29 versiones transitivas
siguen limitadas por 81 resoluciones.

## 2026-12-25 UTC · Compilación de referencias nativas

La auditoría iniciada a las 10:36 UTC cotejó las mismas 61 entradas.
SHA-256 del informe
`8b60c24e11cd7102191d36438184fa00a222934df83df6a519ec41d2add475af`.
Rust 1.101.0 resolvió los 13 locks sin cambios compatibles. Las
29 versiones transitivas siguen pendientes por los límites de los
consumidores. Se comprobó el flujo ELF de RPG, C y COBOL con
[GCC 16.2.0](https://gcc.gnu.org/releases.html),
[GnuCOBOL 3.2](https://gnucobol.sourceforge.io/) y
[GNU Binutils 2.47](https://sourceware.org/binutils/) en el entorno
privado. Los scripts consumen los mensajes JSON de Cargo y usan
la biblioteca estándar de Python.

## 2026-12-25 UTC · Cobertura de la TUI

La auditoría de las 10:30 UTC cotejó los 23 manifiestos, los 13 locks
y las herramientas de compilación y de medios. SHA-256 del informe
`59da14a205634976f23bb4fdc028a12ef45b81e04af33734bcf70b0edf3835ab`.
Ninguno de los 30 requisitos directos requería actualización. Se verificó
el rechazo de las 81 resoluciones exactas de las 29 versiones transitivas
pendientes. El informe de cobertura usa Python estándar, Rust 1.101.0
y las herramientas privadas `llvm-cov` y `llvm-profdata` 23.1.8. Se
contrastó el identificador de LLVM de ambos programas con `rustc -vV`.

## 2026-12-25 UTC · Teclado compartido con DSPF y navegador de fuentes

El registro agotó el tiempo de consulta de tres dependencias. Se repitió
la auditoría completa a las 10:50 UTC. SHA-256 del informe válido
`1076a8840cfb0bd34eb910a4accf668819fb7db7c29db1a0f590337f08bf6ef3`.
Se cotejaron las 61 entradas, los 13 locks y 231 pares de crate y versión.
Rust 1.101.0 y las 30 dependencias directas están al día. Persisten las
29 versiones transitivas con restricciones en 81 resoluciones.
La TUI usa el lector de eventos de Crossterm 0.29.0. DSPF y el navegador
reutilizan la traducción de teclas con la opción `events` sin activar
la lectura de terminal ni cambiar sus dependencias.

## 2026-12-25 UTC · Teclado de la consola y ayuda

Los cotejos iniciados a las 10:10 y 10:20 UTC incluyeron Rust 1.101.0,
los 23 manifiestos, los 13 archivos de bloqueo y las herramientas de
construcción. SHA-256 de los informes
`da7b6e5c907982b985ba02fad3adf99df9c4cbe93b521b77827c11b89208d0d2`
y `e48e574b460725dd5df3930a3559f9aee55242db9fb26561b7b7dae25618fb27`.
Se comprobaron las mismas 61 entradas. Los 30 requisitos directos ya
usaban las últimas versiones estables compatibles. Se reprodujo la
recepción de una flecha en entregas separadas de la terminal con
Crossterm 0.29.0 y se ensayó la TUI con Ratatui 0.30.2. Siguen
pendientes las 29 versiones transitivas que Cargo rechazó en 81
resoluciones exactas. Incluyen las restricciones de Crossterm sobre
`parking_lot`, `signal-hook` y `signal-hook-mio`.

## 2026-12-25 UTC · Comprobación del proceso de la demo

Se volvió a contrastar el conjunto completo de 61 entradas a las
09:49 UTC. SHA-256 del informe
`ad1d55e920a254b6b893bff36ba75914a7fe1a634a0c18e9f838f539f7c20f69`.
Se comprobaron los hashes de las entradas, las 13 resoluciones de Cargo
y las herramientas del sistema de pruebas. No hubo cambios compatibles.
Siguen las 29 versiones transitivas limitadas por sus consumidores.
La revisión de las pantallas usa la biblioteca estándar de Python.

## 2026-12-25 UTC · Validación de permisos antes de ejecutar CL

El primer sondeo no completó la conexión TLS a GNU para GRUB, Mtools
y xorriso. La repetición de las 09:34 UTC contrastó las 61 entradas con
las fuentes y el registro, las herramientas de medios, los dos destinos
de Alpine y Berkeley DB. Se verificaron Rust 1.101.0, los 30 requisitos
directos y los 13 archivos de bloqueo. Siguen pendientes las mismas
[29 versiones transitivas](#2026-12-25-utc--versiones-transitivas-y-rangos-de-terceros)
con 81 rechazos de Cargo. SHA-256 del informe completo
`ee26aa9b4d676d2b6bcaff2734c15ddcf1f63bf5f472e66818627bf100253d83`.

## 2026-12-25 UTC · Acciones de integración

Se actualizó [Docker Login](https://github.com/docker/login-action/releases/tag/v4.8.0)
de 4.6.0 a 4.8.0 en las comprobaciones de PR y el empaquetado.
Ambas referencias usan el commit publicado
`8aa5831fb8d48d8f76594c7ddde61ae58019f550`. El SHA-256 de
`action.yml` en las dos versiones coincide y es
`e65e6bdc57fc10adcee036a393229aae6b9a9f451b69528f4ff50d4b0e93f156`.
Se conservaron las cinco entradas, el directorio temporal de Docker y
el entorno de ejecución Node 24.

Se contrastaron las referencias con las publicaciones estables de
[checkout 7.0.1](https://github.com/actions/checkout/releases/tag/v7.0.1),
[cache 6.1.0](https://github.com/actions/cache/releases/tag/v6.1.0)
y [upload-artifact 7.0.2](https://github.com/actions/upload-artifact/releases/tag/v7.0.2).
Se comprobaron también los manifiestos separados de restore y save.
Las referencias móviles de Rust y OpenCode se conservan por separado.

El control local usó [actionlint 1.7.12](https://github.com/rhysd/actionlint/releases/tag/v1.7.12)
y [PyYAML 6.0.5](https://pypi.org/project/PyYAML/6.0.5/) en un
directorio privado. Las dos definiciones modificadas pasaron con los
valores predeterminados. Para las cinco juntas se declararon al validador
las etiquetas existentes `oracle-linux400`, `infra-prepared` y
`maese-standard-arm64-v1`. Esas tres etiquetas generaban los seis avisos
previos de la definición de configuración. La comparación con
`b4f62788df15` confirmó únicamente las dos referencias. Se verificó
el inventario de las publicaciones con SHA-256
`c815d83b50aac9e55c52be5cbb33c6aeeae6e6bc82bc003bc1af93d809dd8f46`
y la auditoría local completa de 61 entradas con SHA-256
`32d133344e652b2a50507a91ccd784afa38c6bb193a01aa404d8f2e028ea74a8`.
No se inició sesión ni se ejecutó ningún flujo remoto.

## 2026-12-25 UTC · Revisión de registros de arranque

Se usó la biblioteca estándar de Python 3.14.8 y 3.15.3. La auditoría
completa iniciada a las 09:18 UTC comprobó las mismas 61 entradas, con
SHA-256 `6a3ae2cb384a4093560786bb1d389bc575b10891b36fdb56331899f08a904852`.
Las 29 versiones transitivas siguen requiriendo cambios en los consumidores.
El revisor compara el inventario de herramientas de cada medio con las
huellas de QEMU y de los dos archivos de firmware, incluso sin red.

## 2026-12-25 UTC · Cancelación de CL

El primer sondeo de las 09:12 UTC agotó el tiempo de lectura de
`crypto-common` en el índice de Cargo. La repetición completa de las
09:14 UTC pasó las comprobaciones de 61 entradas, con el inventario
`533ea8e9a28f2afcdf59e8263f00701aea07bb709ac50fa0411ae0fc6c58d2e9`.
No se detectaron versiones compatibles atrasadas. Persisten las 81
restricciones de actualización para los 29 pares de nombre y versión
transitivos. Se usó Rust 1.101.0 con los archivos de bloqueo verificados.

## 2026-12-25 UTC · Pruebas live en QEMU

A las 09:04 UTC se repitió la auditoría completa de 61 entradas.
SHA-256 `603e6c9e66f9c4606cbb23445130a4b7e1f8463e16b6a7d988891e17ea0b99b9`.
Se conservan las 29 versiones transitivas que Cargo no resuelve en su
última versión con los consumidores actuales. Se usó QEMU 11.2.0 local
y el firmware del inventario del medio. El verificador y su reproducción
requieren sólo la biblioteca estándar de Python.

## 2026-12-25 UTC · Consola e instalación

Se repitió la auditoría con `--check-locks --media-tools --berkeleydb`
al revisar la consola del medio. SHA-256 del informe de las 08:59 UTC
`45af31bc285694fb748fab25a11461799b76528d4d1029b64f528416a64ec0dd`.
Se cotejaron 61 entradas, 23 manifiestos y 13 archivos de bloqueo.
Los 30 nombres directos están al día. Persisten las 29 versiones
transitivas bloqueadas por los consumidores que se detallan más abajo.
La corrección del menú y el control de la raíz del medio reutilizan las
herramientas de construcción auditadas.

## 2026-12-25 UTC · Imágenes de prueba y archivos de LLVM y bpf-linker

Para trabajar sobre contenedores, eBPF o LLVM se agregó
[`--native-inputs`](../scripts/README.md#auditoría-de-dependencias). El
control de medios también lo ejecuta. El primer informe completo de esta
ampliación se obtuvo en una copia privada a las 08:39 UTC. Su SHA-256 es
`30bf5efb1826e9037a9b81252b86204f040231296cd72127a2c7efbf970397e8`.
Se cotejaron las 61 entradas, incluidas las cinco nuevas. No hubo cambios
compatibles. Siguen vigentes las 29 restricciones de la tabla.

- Se compararon la última [publicación de LLVM](https://api.github.com/repos/llvm/llvm-project/releases/latest)
  23.1.8 y la de [bpf-linker](https://api.github.com/repos/aya-rs/bpf-linker/releases/latest)
  0.13.0 con las cuatro huellas de `fetch_native_tool.sh`. Se exigieron
  archivos subidos a la ruta y versión esperadas para x86_64 y aarch64.
  El [registro de bpf-linker](https://crates.io/api/v1/crates/bpf-linker)
  confirmó la misma versión. Se comprueban metadatos de las dos
  arquitecturas. Los ensayos de ejecución locales corresponden a x86_64.
- El origen de Ubuntu es la [lista de versiones publicadas](https://changelogs.ubuntu.com/meta-release).
  Se tomó la serie soportada más reciente y se verificó el
  [índice 26.10](https://hub.docker.com/v2/repositories/library/ubuntu/tags/26.10).
  El Dockerfile y las pruebas usan la misma huella. El contenedor de
  desarrollo declara el mismo Rust 1.101.0 que el proyecto.
- La [versión vigente de PostgreSQL](https://www.postgresql.org/versions.json)
  determina el tag exacto. Se compararon los índices publicados para
  [Debian](https://hub.docker.com/v2/repositories/library/postgres/tags/19.0) y
  [Alpine](https://hub.docker.com/v2/repositories/library/postgres/tags/19.0-alpine).
  Los dos índices 19.0 incluyen amd64 y arm64, y corresponden a las
  huellas que usan las pruebas. Un cambio de índice también requiere una
  actualización aunque el número de versión se mantenga.

El revisor sin red comprueba esas entradas contra el informe y los
archivos locales. Para las ISO de `84c7dd564fab` se conserva su informe
de 56 entradas con el revisor `94382d1adc27`. La comparación ampliada
es una comprobación adicional del desarrollo. Se descartó un informe
con dos tiempos de espera en GNU. En la repetición estricta de las
08:54 UTC se confirmaron todas las fuentes y las 29 incompatibilidades
con SHA-256 `ea5750b9a2f2d027900d6c62ba5fc63fe7f9e5f7997d0f0a4485ccb93dc5d151`.

<a id="restricciones-transitivas"></a>

## 2026-12-25 UTC · Versiones transitivas y rangos de terceros

El [control de versiones](../scripts/README.md#auditoría-de-dependencias)
inspeccionó 56 entradas, las 30 declaraciones directas y 13 archivos de
bloqueo. El informe de las 07:33 UTC tiene SHA-256
`3c4fd292bd9d5bba746afe515a4b6d46066ca5c1cefd1c5cb7001bb67fc4dc1b`.
La repetición de las 07:55 UTC con las mismas 56 entradas dio el mismo
resultado para la integración nativa y los medios. SHA-256 del informe
`e6ae58e592555fa70d656be0cadc82ee93e3cb47b41f3a75ae0a8ff404bd39d6`.
A las 08:17 UTC, para la [revisión conjunta de medios](plan/gates/README.md),
se confirmaron las mismas 56 entradas del commit `84c7dd564fab`, incluidas
las 23 declaraciones de paquetes y espacios de trabajo. El informe
`e3d87bef4e0b17be9dba15d50e2a1871ce7d4b23e3fcd610aaa1a00866e5975b`
tiene las mismas 81 restricciones. El nuevo cotejo sin red verificó
también los datos del sondeo estricto de las 07:34 UTC. Ambos indican las
29 versiones pendientes de la tabla. Las pruebas de inventarios reales del
medio anterior se limitaron al contenido de Cargo, Rust y Alpine.
No hay cambios compatibles según Cargo. Esa respuesta por sí sola no
detectó las diferencias de la tabla.

El cotejo con el [índice de crates.io](https://doc.rust-lang.org/cargo/reference/registry-index.html)
incluyó 231 pares de nombre y versión sin duplicar los compartidos entre
locks. Se verificaron sus sumas y su vigencia. Hay 202 en la última estable
y **29 por adaptar**. En cada una de las 81 apariciones se pidió a
[Cargo](https://doc.rust-lang.org/cargo/commands/cargo-update.html)
la versión exacta en seco. La tabla muestra el primer consumidor que
Cargo identificó en cada archivo. Puede haber otros. Las filas incluyen
dependencias opcionales, de compilación y de otras plataformas.
`all_registry_versions_current` es falso.

| Paquete | Resuelta | Estable | Locks | Consumidor y rango exigido |
| --- | --- | --- | ---: | --- |
| allocator-api2 | 0.2.22 | 0.4.0 | 3 | hashbrown 0.17.2 (^0.2.9) |
| approx | 0.5.1 | 0.7.2 | 3 | palette 0.7.7 (^0.5.0) |
| bitflags | 1.3.2 | 2.13.2 | 2 | redox_syscall 0.2.16 (^1.1.0) |
| compact_str | 0.9.1 | 0.10.0 | 3 | ratatui-core 0.1.2 (^0.9) |
| convert_case | 0.10.0 | 0.12.0 | 1 | derive_more-impl 2.1.1 (^0.10) |
| fallible-iterator | 0.2.0 | 0.3.0 | 2 | postgres 0.19.15 (^0.2) |
| itertools | 0.14.0 | 0.16.0 | 3 | ratatui-core 0.1.2 (^0.14) |
| libredox | 0.1.25 | 0.2.3 | 2 | whoami 2.1.3 (^0.1.17) |
| lock_api | 0.4.14 | 0.5.0 | 4 | parking_lot 0.11.2 (^0.4.5), parking_lot 0.12.5 (^0.4.14) |
| lru | 0.18.5 | 0.19.2 | 3 | ratatui-core 0.1.2 (^0.18) |
| object | 0.40.0 | 0.41.1 | 1 | aya 0.16.0 (^0.40) |
| parking_lot | 0.11.2 | 0.13.0 | 2 | sled 0.34.7 (^0.11.2) |
| parking_lot | 0.12.5 | 0.13.0 | 4 | crossterm 0.29.0 (^0.12), tokio-postgres 0.7.19 (^0.12) |
| parking_lot_core | 0.8.6 | 0.10.0 | 2 | parking_lot 0.11.2 (^0.8.4) |
| parking_lot_core | 0.9.12 | 0.10.0 | 4 | parking_lot 0.12.5 (^0.9.12) |
| phf | 0.13.1 | 0.14.0 | 2 | tokio-postgres 0.7.19 (^0.13) |
| phf_shared | 0.13.1 | 0.14.0 | 2 | phf 0.13.1 (^0.13.1) |
| redox_syscall | 0.2.16 | 0.10.0 | 2 | parking_lot_core 0.8.6 (^0.2.8) |
| redox_syscall | 0.5.18 | 0.10.0 | 4 | parking_lot_core 0.9.12 (^0.5) |
| signal-hook | 0.3.18 | 0.4.6 | 3 | crossterm 0.29.0 (^0.3.17) |
| signal-hook-mio | 0.2.5 | 0.3.0 | 3 | crossterm 0.29.0 (^0.2.4) |
| smallvec | 1.16.7 | 2.0.0 | 4 | parking_lot_core 0.8.6 (^1.6.1), parking_lot_core 0.9.12 (^1.6.1) |
| syn | 2.0.119 | 3.0.10 | 3 | derive_more-impl 2.1.1 (^2.0.45), palette_derive 0.7.7 (^2.0.13) |
| unicode-truncate | 2.0.1 | 3.0.0 | 3 | ratatui-core 0.1.2 (^2) |
| wasi | 0.11.1+wasi-snapshot-preview1 | 0.14.7+wasi-0.2.4 | 4 | mio 1.2.6 (^0.11.0) |
| wasip2 | 1.0.4+wasi-0.2.12 | 2.0.2+wasi-0.2.12 | 2 | wasi 0.14.7+wasi-0.2.4 (^1.0.1) |
| windows-link | 0.2.1 | 0.101.0 | 4 | windows-sys 0.61.2 (^0.2.1) |
| windows-sys | 0.61.2 | 0.101.0 | 4 | mio 1.2.6 (^0.61), tempfile 3.27.0 (>=0.52, <0.62) |
| wit-bindgen | 0.57.1 | 0.64.1 | 2 | wasip2 1.0.4+wasi-0.2.12 (^0.57.1) |

La adaptación parte del consumidor que fija el rango. Actualizar su
versión estable cuando admita el cambio, resolver los locks involucrados
y repetir la comparación estricta. Si el consumidor está detrás de otro
rango incompatible hay que avanzar desde la dependencia directa. Para el
runtime comprobar concurrencia de sled, cursores y transacciones PostgreSQL.
Para la consola verificar eventos y ambas geometrías. Para eBPF comprobar
el objeto, la carga y la política en full. Para macros, plataformas y
compiladores repetir las variantes nativas y la construcción de ambos
medios. No se publicaron versiones privadas de estas dependencias.

La imagen de prueba `ubuntu:26.10` se cotejó con el registro de Docker.
Su índice vigente es
`sha256:29ac5e68db830ab61b7d77c1ffdb78c73f0631de88a5d77bf4399868f64f38dd`.

## 2026-12-25 UTC · Auditoría del medio y pruebas PostgreSQL

Dos sondeos anteriores recibieron HTTP 504 al consultar las publicaciones
de SquashFS y EDK II. Se verificaron de forma independiente los destinos
oficiales de [SquashFS 4.7.5](https://github.com/plougher/squashfs-tools/releases/tag/4.7.5)
y [EDK II estable de noviembre](https://github.com/tianocore/edk2/releases/tag/edk2-stable202611).
Si la API responde 502, 503 o 504, el auditor ahora registra ese código y
consulta `releases/latest` por HTTPS. Exige una respuesta 302 con una única
etiqueta estable del mismo repositorio. Los errores de permisos, cuota o
metadatos inválidos siguen bloqueando la verificación.

A las 07:20 UTC la API respondió directamente. Se cotejaron las 55 entradas
del informe `ef475446bcb3707171790421169766f632108b0464cadafe65a4158447d8fb42`.
Las 30 dependencias directas, los 13 locks sin cambios ni restricciones,
Rust 1.101.0, Berkeley DB 18.1.40, los SDK, los índices de Alpine, las
herramientas del medio y el firmware coincidieron con las fuentes previstas.

## 2026-12-25 UTC · Trabajos, consola y verificación de lenguajes

El informe de las 06:43 UTC tiene SHA-256
`d99614422168bc4cd23d46c4a0f708cba8c4002b28704e9c42af14a31cea8ef3`.
Se cotejaron sus 55 entradas y las versiones estables de las 30
dependencias directas. Los 13 locks quedaron sin cambios ni versiones
retenidas por restricciones. Rust 1.101.0, GCC 16.2.0 y Python 3.15.3
se usaron en el entorno de desarrollo. En Docker se verificaron los
digests de PostgreSQL 19 para Alpine 3.25 y Debian trixie con el registro.
La auditoría incluye los índices de Alpine, los útiles del medio y
Berkeley DB. Se conservan las diferencias de plataforma documentadas
más abajo.

## 2026-12-25 UTC · Berkeley DB de desarrollo

El SDK opcional usa el [código 18.1.40](https://download.oracle.com/berkeley-db/db-18.1.40.tar.gz)
con SHA-256 `0cecb2ef0c67b166de93732769abdeba0555086d51de1090df325e18ee8da9c8`.
La auditoría contrasta la versión de [Oracle](https://www.oracle.com/database/technologies/related/berkeleydb-downloads.html)
con la URL y la suma del tarball en la [fórmula de Homebrew](https://formulae.brew.sh/api/formula/berkeley-db.json).
La ejecución de las 06:21 UTC verificó las 55 entradas de la auditoría,
las 30 dependencias directas y 13 locks sin cambios ni versiones
restringidas. SHA-256 del informe local
`0b086f163fea34f1a1ae056b366dd1839a314805f3157cab05f7355339c48faf`.

Se compiló con GCC 16.2.0 en modo GNU17, biblioteca estática PIC y sin
replicación. El [uso multihilo](https://docs.oracle.com/database/bdb181/html/programmer_reference/program_mt.html)
emplea `DB_THREAD`, buffers propios y cursores locales bajo exclusión.
Se cotejan tanto el encabezado como la versión devuelta por la biblioteca.
La versión 5.3.28 se usa sólo como testigo de compatibilidad histórica.
El SDK conserva el archivo LICENSE de la fuente (AGPLv3) y las huellas
del encabezado, la biblioteca y la licencia. [Preparación y pruebas](../scripts/README.md#berkeley-db-opcional).
La variante nativa permanece fuera de los medios y de los binarios
predeterminados. Su prueba privada no autoriza redistribución.

## 2026-12-25 UTC · Compilación nativa de lenguajes

Con Rust 1.101.0 se comprobó el enlace de C, COBOL y RPG en el SDK de
desarrollo con GCC 16.2.0 y GnuCOBOL 3.2. La biblioteca de enlace de COBOL
y la cargada en ejecución tienen que identificar el mismo archivo. En RPG
se coteja la identidad de tipos de la biblioteca Rust y su SHA-256. Las
herramientas de cada perfil se copian antes de compilar la siguiente
variante para que Cargo no sustituya un ejecutable durante el ensayo.

Se revisaron las 13 resoluciones Cargo y las 30 dependencias directas en
la auditoría de las 05:44 UTC, sin cambios ni restricciones pendientes.
La integración usa ocho selecciones de funciones de `l400` y tres pruebas
de `cob400c` con SQL. Berkeley DB se evalúa por separado.

## 2026-12-25 UTC · Runtime y control nativo CL

La auditoría de las 05:35 UTC comprobó Rust estable 1.101.0, los 30
crates directos, las 13 resoluciones Cargo y los insumos de ambos medios.
No quedaron cambios ni versiones restringidas en esos locks. SHA-256
del informe local `40c92dc99242ceb2f4ced5950954e577ed1177e7c41d2cf368bae820172933da`.

El [control privado CL](architecture/cl-native-control.md) usó el target
`x86_64-unknown-linux-musl`, el enlazador musl con GCC 16.2.0 y la imagen
local Alpine 3.25.1 `sha256:390b8816895e4aee924df1263666a78e97a6c7ff84e05557b93199f29ada8157`.
Los cinco procesos registraron GCC 15.2.0, versión de la rama de Alpine.
Se conserva la diferencia con el compilador del SDK de desarrollo.

## 2026-12-25 UTC · Herramientas de CI en Oracle

El canal estable de Rust es 1.101.0 para compilador, Cargo y componentes.
Los dos scripts nativos contrastan el archivo regular `scripts/ci/rust.version`.
El [auditor](../scripts/dev/audit_dependency_versions.py) incluye su SHA-256 y
falla ante una diferencia con el canal del proyecto. El selector exige que
el coordinador haya revisado el blob de la versión junto con los scripts.

Se verificó [actions/checkout v7.0.1](https://github.com/actions/checkout/releases/tag/v7.0.1)
en `3d3c42e5aac5ba805825da76410c181273ba90b1`, ya fijado en el workflow.
Las pruebas locales usaron Git 2.98.0 y [PyYAML 6.0.5](https://pypi.org/project/PyYAML/6.0.5/)
con Python 3.15.3. El archivo de PyYAML para este SDK privado se cotejó
con SHA-256 `0ad91b16a4731b59f48a9cf700b05bd47d4d32f12a86ea239c31e7154c435fc6`.
El entorno del runner ARM continúa sin comprobar.

## 2026-12-25 UTC · Contratos de pedidos y terminal

La serie del control rápido se ensayó con Rust 1.101.0, GCC 16.2.0,
binutils 2.47, Git 2.98.0 y Python del host y del SDK 3.15.3. El
cotejo de dependencias de las 04:46 UTC no encontró actualizaciones
en los 30 crates y 13 locks. El repositorio temporal de los contratos
se crea sin plantillas, configuración global ni acceso remoto. No hay
dependencias Python nuevas en el control rápido.

## 2026-12-25 UTC · Identidad de la máquina de ensayo

El cotejo de las 04:46 UTC verificó Rust 1.101.0, 30 crates, 13 locks,
cinco entradas Alpine y once herramientas de medios. Los 61 controles
de protocolo de capacidad, instalación, referencia, formulario y candidato
pasaron con Python 3.14.8 y con el SDK privado 3.15.3. Se conservó el
mismo QEMU de la instalación y la capa externa sólo usa módulos estándar.

## 2026-12-25 UTC · Planilla de aceptación

El cotejo de las 04:26 UTC verificó Rust 1.101.0, 30 crates directos,
13 locks, cinco entradas Alpine y once herramientas de medios.
La generación sólo requiere la biblioteca estándar de Python. La planilla
es autónoma y no instala paquetes. La prueba usó un entorno privado con
[Node 26.15.1](https://nodejs.org/dist/index.json),
[npm 12.2.3](https://registry.npmjs.org/npm/latest),
[Playwright 1.66.1](https://registry.npmjs.org/playwright/latest) y
[Chrome 159.0.8154.112](https://googlechromelabs.github.io/chrome-for-testing/last-known-good-versions.json).
Se usó la versión estable del motor para la CLI 0.1.27 en lugar de su
referencia preliminar. Las herramientas del navegador no forman parte
del producto ni de sus dependencias de construcción.

## 2026-12-25 UTC · Demostración de trabajos

El cotejo de las 03:53 UTC verificó Rust 1.101.0, los 30 crates
directos, los trece locks y las herramientas de medios. El ejemplo
usa la biblioteca estándar y `/bin/sh` del entorno POSIX. Ya no lee
un shell de inicio ni necesita `sleep`. No agregó dependencias.

## 2026-12-25 UTC · Pruebas del cliente nativo SQL

El cotejo de las 03:46 UTC confirmó Rust 1.101.0, los 30 crates
directos y los trece locks sin restricciones, además de las cinco
entradas Alpine y las once herramientas de medios. Las etiquetas
[oficiales](https://hub.docker.com/_/postgres) `19-trixie` y
`19-alpine3.25` coinciden con los dos digests fijados. El ensayo
`--libpq` usó [PostgreSQL 19.0](https://www.postgresql.org/support/versioning/)
en ambos extremos. El cliente devolvió 190000 con SHA-256
`44167a345720d9bf03279f41cab89f0b5a58d7d675c07402f1ba936faffc8755`.
El host conserva su biblioteca original.

## 2026-12-25 UTC · Informe para el operador

La consulta de las 03:37 UTC agotó el tiempo de conexión TLS a los
registros de [mtools](https://ftp.gnu.org/gnu/mtools/) y
[xorriso](https://ftp.gnu.org/gnu/xorriso/). El cotejo completo de
las 03:40 UTC, con exactamente las mismas entradas, confirmó mtools
4.0.50, xorriso 1.5.8, las otras nueve herramientas de construcción
y entrega, los cinco insumos de Alpine y Rust 1.101.0. Se verificaron
30 crates directos y trece locks sin cambios ni restricciones
informadas por Cargo. La preparación de notas usa la biblioteca estándar
de Python. El verificador transportable conserva sus dependencias.

## 2026-12-25 UTC · Pruebas de compilación e inspección de servicios

A las 03:13 UTC pasaron los controles de Rust estable 1.101.0, las 30
dependencias directas y los 13 locks. La misma consulta cotejó los
cinco insumos de Alpine y las once herramientas de medios y entrega.
El ensayo local usó [GCC 16.2.0](https://gcc.gnu.org/releases.html),
[GnuCOBOL 3.2](https://gnucobol.sourceforge.io/) y Cargo sin red.
El cambio de estrategia de pánico se limita a la biblioteca RPG auxiliar.
Los perfiles de compilación de la distribución se conservan.

## 2026-12-25 UTC · Verificación de aplicaciones e inventario de pruebas

El control de las 03:01 UTC pasó para 30 dependencias directas,
13 locks, Rust 1.101.0, cinco insumos de Alpine y las once herramientas
de medios y entrega. En el registro de las
[imágenes de PostgreSQL](https://hub.docker.com/_/postgres) las etiquetas
`19-trixie` y `19-alpine3.25` resolvieron a los SHA-256 ya fijados
en `test_private_pg_lifetime.sh` y `fixture_images.py`. Se cotejó la
[versión 19.0](https://www.postgresql.org/support/versioning/).

La sonda del disco degradado usa la misma versión de QEMU y los mismos
insumos de arranque que la prueba de carga. Con cada uno de Python 3.14.8
y 3.15.3 se reconstruyeron las tres capas privadas con permisos iniciales
022 y 077. Para un mismo caso los hashes resultaron idénticos.

## 2026-12-25 UTC · Estaciones de transferencia y armado

A las 02:48 y 02:57 UTC se repitió el cotejo de Rust estable 1.101.0,
30 dependencias directas, 13 locks, cinco insumos de Alpine y once
herramientas de medios y entrega. Ambos controles pasaron.
Se contrastó [age 1.4.0](https://github.com/FiloSottile/age/releases/tag/v1.4.0)
con los ejecutables de rescate. Las estaciones reutilizan la biblioteca
estándar de Python, [TLS de Python](https://docs.python.org/3/library/ssl.html)
y `renameat2` de Linux. No incorporan paquetes de PyPI.

Se verificaron el canal y la restauración con age en la imagen de prueba
Alpine 3.25.1, con Python 3.14.11 y OpenSSL 3.5.10 de esa rama. La misma
prueba pasó en el SDK privado con Python 3.15.3 y OpenSSL 4.1.1.
Se mantienen separados los insumos del sistema base y de la estación.

## 2026-12-25 UTC · Prueba de administración instalada

El control de las 02:38 UTC confirmó 30 dependencias directas de Rust,
13 locks, Rust estable 1.101.0, cinco insumos de Alpine y once herramientas.
Se conserva la misma imagen de instalación y los mismos binarios para
repetir el diagnóstico con la revisión de permisos que registró la consola.

## 2026-12-25 UTC · Recuperación de bibliotecas de datos

A las 02:15 UTC se cotejaron de nuevo Rust 1.101.0, 30 dependencias
directas, 13 locks, cinco referencias de Alpine y once herramientas.
No hubo diferencias. La prueba con bibliotecas mixtas utilizó PostgreSQL
19, su consulta de decisiones por XID de 64 bits y el ejecutable musl
del servicio. La publicación sin reemplazo usa el adaptador de Linux
ya compartido por el proyecto. El enlazador del SDK musl no exporta la
función C `renameat2`. Se comprobaron el enlace estático y el uso desde
el servicio en un contenedor sin red.

## 2026-12-25 UTC · Distribución de mantenimiento

A las 02:04 y 02:09 UTC se cotejaron 30 dependencias directas, 13 locks,
Rust 1.101.0, los cinco insumos de Alpine y las once herramientas
de medios y entrega. Ambos controles pasaron. El segundo incluye
la baja del prototipo HTTP sin dependencias externas. La herramienta
SERVICE se empaqueta con la biblioteca estándar de Python para reutilizar
el mismo validador de rescate. Las diez pruebas se ejecutaron también
en un espacio de red aislado con Python 3.15.3 y OpenSSL 4.1.1.
Se conserva la declaración MIT OR Apache-2.0 del componente de distribución
en el código fuente. Esta declaración no cubre otros componentes.

## 2026-12-25 UTC · Reconstrucción del ensayo de carga

A las 01:56 UTC se comprobó también [GNU cpio 2.15](https://ftp.gnu.org/gnu/cpio/)
en el índice de herramientas. Pasó la comparación con 30 crates directos,
13 locks, cinco referencias de Alpine, siete herramientas de medios y
cuatro de verificación. `cpio --reproducible` evita que los identificadores
de archivos temporales alteren la medición. La reconstrucción sobre las
ISO de diagnóstico y referencia, con umask 022 y 077 y Python 3.14.8
y 3.15.3, produjo hashes idénticos dentro de cada perfil.

## 2026-12-25 UTC · Acta de jornada

A las 01:49 UTC se repitió la auditoría de Rust 1.101.0, 30 crates directos,
13 locks, cinco referencias de Alpine y diez herramientas. Sin diferencias.
El índice del acta usa la biblioteca estándar de Python. Para las pruebas
sin red del revisor y la entrega se usaron Python 3.15.3 y OpenSSL 4.1.1.

## 2026-12-25 UTC · Preparación y verificación de la entrega

El control de las 01:40 UTC, con `--media-tools`, cotejó también las
versiones objetivo para la estación de entrega. Pasaron los 30 crates,
13 locks, cinco referencias de Alpine, siete herramientas de medios y
tres referencias nuevas. Al tomar este componente, revisar en el JSON
tanto `media_tools` como `release_tools`. El cotejo de referencias no
actualiza el PATH ni reemplaza la prueba con los ejecutables reales.

Se compiló [Git 2.98.0](https://www.kernel.org/pub/software/scm/git/) con
GCC 16.2 y Rust 1.101.0 en un directorio privado externo al workspace.
Se usó sólo para operaciones locales, sin transporte HTTP. Se cotejaron el
[índice firmado](https://www.kernel.org/pub/software/scm/git/sha256sums.asc)
y la firma de `git-2.98.0.tar`. SHA-256 del xz
`e47d8a27b093a7f1c3bb7dd0b11af9a9f187b14b62349033f45e7e3c7ad15725`.
El archivo de manuales y ORDAPP del commit `5aee5e4ed356` resultó
idéntico al de Git 2.55.0. Se probaron el productor y el verificador
con [Python 3.15.3](https://www.python.org/downloads/) y
[OpenSSL 4.1.1](https://openssl-library.org/source/) privados. Para el
verificador portátil se aisló el sistema de archivos y la red y se
montó el binario 4.1.1 en la ruta de confianza dentro de la prueba.
El anfitrión conserva su instalación.

## 2026-12-25 UTC · Herramientas para medios y máquinas de prueba

A las 01:22 UTC coincidieron 30 dependencias directas de Cargo, 13 locks
sin cambios ni restricciones pendientes, las cinco referencias de Alpine
y siete herramientas. Repetir con Rust 1.101.0 desde el repositorio.

```bash
python3 -B scripts/dev/audit_dependency_versions.py --check-locks \
  --alpine-cache "$L400_APK_CACHE" --media-tools --output target/dependencies.json
```

Se actualizaron en un directorio privado [mtools](https://ftp.gnu.org/gnu/mtools/)
4.0.49 a 4.0.50 y [GNU xorriso](https://ftp.gnu.org/gnu/xorriso/) 1.5.6
a 1.5.8. Se verificaron las firmas con el [llavero de GNU](https://ftp.gnu.org/gnu/gnu-keyring.gpg).
Las huellas de los firmantes fueron `51A23D9D7C4DF41AA48FA893E99CF5537790B839`
y `44BC9FD0D688EB007C4DD029E9CBDFC0ABC0A854`. Para la prueba UEFI se
sustituyó la copia privada del firmware 2026.05 por
[edk2 estable 2026.11](https://github.com/tianocore/edk2/releases/tag/edk2-stable202611).
Se cotejó [ovmf-generic 2026.11+ds-1](https://deb.debian.org/debian/pool/main/e/edk2/)
contra el índice firmado de Debian unstable. Se extraen únicamente las
dos imágenes ordinarias de 4 MiB en conjunto. Se conservan los SHA-256
de paquetes y firmware en [media_tools.py](../scripts/build/media_tools.py).

```bash
# Ruta absoluta nueva, en un directorio privado existente.
export L400_MEDIA_TOOLS="$HOME/.cache/linux400/iso-tools-202611"
python3 -B scripts/build/media_tools.py "$L400_MEDIA_TOOLS" --cache "$CACHE_MEDIOS"
python3 -B scripts/build/media_tools.py --verify "$L400_MEDIA_TOOLS"
export PATH="$L400_MEDIA_TOOLS/bin:$PATH" L400_OVMF_DIR="$L400_MEDIA_TOOLS/OVMF"
```

La caché debe contener `mtools-4.0.50.tar.gz`, `xorriso-1.5.8.tar.gz` y
`ovmf-generic_2026.11+ds-1_all.deb`. Al omitir `--cache` se descargan por
HTTPS. Se necesitan compilador C, make, tar y dpkg-deb. El instalador
verifica el conjunto antes de extraer o compilar. La generación del RC
revisa la ruta indicada y la usa también para las pruebas. En el PATH se
requieren además [GRUB 2.14](https://ftp.gnu.org/gnu/grub/),
[SquashFS 4.7.5](https://github.com/plougher/squashfs-tools/releases/tag/4.7.5),
[QEMU 11.2.0](https://download.qemu.org/) y
[util-linux 2.42.4](https://www.kernel.org/pub/linux/utils/util-linux/v2.42/).
Al actualizar una referencia, verificar la procedencia del paquete y
repetir el ensayo del medio. La consulta a los índices sólo compara versiones.

## 2026-12-25 UTC · Cierre de la consola

La auditoría de las 01:03 UTC comprobó Rust 1.101.0, 30 crates directos,
13 locks sin cambios ni versiones restringidas y las cinco referencias de
Alpine. El cierre de la terminal y la eliminación de la escritura de CPF
desde la pantalla usan las mismas dependencias. Se probó el binario
x86_64 musl con QEMU 11.2.0 y KVM en un disco de prueba.

## 2026-12-25 UTC · Inventario de distribución

La consulta de las 00:49 UTC comprobó [Rust estable](https://static.rust-lang.org/dist/channel-rust-stable.toml)
1.101.0, 30 crates directos y 13 locks sin actualizaciones ni restricciones
pendientes. Coincidieron las dos bases de [Alpine](https://dl-cdn.alpinelinux.org/alpine/latest-stable/releases/),
el constructor fijado por hash y los índices firmados de main y community.
La extracción de la base secundaria del kernel volvía a introducir
apk-tools y libapk 3.0.12, busybox, busybox-binsh y ssl_client 1.38.0-r9.
Se actualizan por separado a 3.0.15 y 1.38.0-r13 respectivamente antes de
añadir los módulos, sin red ni ejecución de scripts de instalación del kernel.

El [inventario](../scripts/build/media_inventory.py) de cada RC construido
con `L400_APK_CACHE` registra por separado los paquetes realmente presentes
en el sistema, los insumos del kernel y el constructor. En una prueba de
lectura de las bases había 145 paquetes de usuario, 33 de kernel full,
31 de kernel degraded y 42 del constructor. También se contrastaron 248
entradas del Cargo.lock raíz con los metadatos locales de Cargo. Incluye
dependencias opcionales, de pruebas, de construcción y de otras plataformas.
El SHA-256 de cada paquete local corresponde a su Cargo.toml y el del registro
al archivo de la crate. Se conservan la revisión del árbol, las huellas de
los manifiestos RPG y SDK y la del compilador. Ningún registro declara que
todas las bibliotecas del lock estén enlazadas en cada ejecutable.

De 17 componentes locales sólo los dos proyectos de PTF declaran licencia
en su manifiesto. Los otros 15 quedan abiertos para que el titular aclare
sus términos antes de publicar. Revisar también las obligaciones de las
licencias declaradas y los avisos que deben acompañar a la distribución.

## 2026-12-25 UTC · Módulos nativos de C y CL

Se comprobó la cadena del SDK con [GCC 16.2.0](https://gcc.gnu.org/releases.html)
y [GnuCOBOL 3.2](https://gnucobol.sourceforge.io/) en directorios privados,
con los binarios de producción local de Rust 1.101.0. Las cinco pruebas
de compiladores, ABI y E/S decimal indexada pasaron también en el catálogo
115. La evidencia registra el ejecutable GCC 16.2.0 y su SHA-256.
Las cuatro suites de módulos pasaron 143 controles adicionales. Los
trabajadores que restablecen su PATH utilizan el compilador del sistema
de ensayo, GCC 15.3. La imagen conserva el [GCC 15.2.0-r9 de Alpine 3.25](https://pkgs.alpinelinux.org/package/v3.25/main/x86_64/gcc).
Verificar la actualización de esa rama con sus bibliotecas y repetir las
pruebas de enlace nativo antes de cambiar el compilador de la distribución.

## 2026-12-25 UTC · Mediciones de capacidad

Revisión de las 00:31 UTC. Rust, crates, locks y Alpine se mantuvieron
al día. Para las pruebas de almacenamiento se compilaron en un directorio
privado `findmnt` y `lsblk` de [util-linux 2.42.4](https://www.kernel.org/pub/linux/utils/util-linux/v2.42/).
El SHA-256 del archivo fuente coincidió con la
[lista de kernel.org](https://www.kernel.org/pub/linux/utils/util-linux/v2.42/sha256sums.asc)
y vale `fbd62a100ab7bb8746ba0661255c3c48185b1e9021507c624da01fbc696330ec`.
El ensayo de lectura identificó ext4 y almacenamiento no rotativo en
ambas rutas. La instalación original del anfitrión sigue en 2.42.2.

## 2026-12-25 UTC · Verificación del medio y de la salida

A las 00:21 UTC se cotejaron las dependencias Rust y los índices de
Alpine, sin cambios respecto del control de las 00:12 UTC. La revisión
de transcripciones y la prueba del writer usan la biblioteca estándar
de Python. Se compiló el [QEMU 11.2.0](https://www.qemu.org/download/)
verificado abajo, con KVM en x86_64 y sin TCG, en un directorio privado.
Se comprobaron QMP, la apertura de un disco qcow2 y `qemu-img check`.
El ensayo sin disco pasó los 180 controles con el kernel del medio
`0073ca52` y los binarios de `d9920dda`. Esta combinación es una prueba
de compatibilidad de las herramientas.

## 2026-12-25 UTC · Catálogo 115 y colas

La revisión de las 00:12 UTC verificó Rust 1.101.0, 30 crates directos,
13 resoluciones sin nuevas versiones compatibles ni restringidas y los cinco
controles de Alpine. La recuperación selectiva usa el formato existente
de [sled 0.34.7](https://crates.io/crates/sled/0.34.7). No se añadió un
segundo motor ni se cambió la representación de los mensajes. Se comprobó
la copia entre procesos de la misma plataforma con el servicio activo.

## 2026-12-25 UTC · Dependencias de la terminal

La declaración de [Ratatui 0.30.2](https://crates.io/crates/ratatui/0.30.2)
activa explícitamente Crossterm, widgets, macros y la caché de geometría.
Se comparó `cargo tree -p os400-tui --locked -f '{p} {f}'` con la revisión
anterior en el host, `--target all`, `x86_64-unknown-linux-musl` y
`aarch64-unknown-linux-musl`. Las únicas diferencias de funciones activas
están en la declaración principal. El núcleo y el adaptador Crossterm
conservan `underline-color`. La prueba de campo activo comprueba el color
y el subrayado en la salida de ese adaptador.

El lock pierde 66 paquetes opcionales, incluidas las ramas de Termwiz
y Termina. Deja de resolver `crypto-common` 0.1.7 y su dependencia exacta
de `generic-array` 0.14.7. Se mantiene `crypto-common` 0.2.2 en la rama
activa. La auditoría de las 00:01 UTC encontró 30 versiones directas
estables y 13 locks sin cambios compatibles ni versiones restringidas
informadas por Cargo. El análisis del grafo para aarch64 es independiente
de las pruebas de ejecución en x86_64.

## 2026-12-25 UTC · Recuperación y herramientas de laboratorio

Para el ensayo de recuperación se repitió la auditoría de Rust, Cargo y
los cinco controles de Alpine a las 00:01 UTC. La prueba usa módulos de
la biblioteca estándar de Python y QEMU con KVM. El emulador del host es
11.0.3. Se verificó la firma de [QEMU 11.2.0](https://www.qemu.org/download/)
en un directorio privado con la huella
`CEACC9E15534EBABB82D3FA03353C9CEF108B584`. El SHA-256 del archivo es
`baae6eac4a6dbeffaff194e23f0fe7f72514480071bb2d0f0e9b70c3b4aaded5`.
La firma identifica el archivo fuente. La ejecución de ese binario se
verifica por separado.

## 2026-12-24 · Auditoría de componentes

A las 23:36 UTC se cotejaron 41 entradas locales, 30 crates directos,
13 locks y cinco controles adicionales de la distribución. Se leyó la
versión estable de Alpine en [x86_64](https://dl-cdn.alpinelinux.org/alpine/latest-stable/releases/x86_64/latest-releases.yaml)
y [aarch64](https://dl-cdn.alpinelinux.org/alpine/latest-stable/releases/aarch64/latest-releases.yaml).
Las dos huellas de minirootfs y los dos constructores corresponden a
[Alpine 3.25.1](https://hub.docker.com/v2/repositories/library/alpine/tags/3.25.1).
Los índices de main y community coinciden con los del constructor x86_64.

Para validar esos insumos junto con Cargo, usar la caché privada que se
va a montar en la compilación. Debe contener
`{main,community}/x86_64/APKINDEX.tar.gz`.

```sh
python3 -B scripts/dev/audit_dependency_versions.py --check-locks \
  --alpine-cache "$APK_CACHE" --output target/dependencies.json
```

El informe incluye hora UTC de inicio y fin y un SHA-256 por manifiesto,
lock y script controlado. Si cambian durante la consulta, repetirla. La
comparación con los índices oficiales detecta cambios de la distribución.
Los constructores conservan la validación de firmas de apk y el control
de paquetes desactualizados con la red deshabilitada.

A las 23:21 UTC, antes de preparar los nuevos medios, se comprobaron el
canal de Rust, los 30 crates directos, los 13 locks y ambos índices APK.
Se actualizó la caché privada del constructor nativo con las seis versiones
de la familia WebAssembly resueltas anteriormente y se verificó el grafo
para x86_64 musl con `cargo metadata --locked --offline`.

A las 23:09 UTC se repitió el control de componentes para la distribución
del SDK C y los enlaces de servicios. Rust estable 1.101.0, los 30 crates
directos y los 13 locks se mantienen al día dentro de los requisitos
documentados. La cabecera `l400_service_v1.h` es parte del SDK del proyecto.
El ensamblado usa las herramientas de Alpine 3.25 verificadas en este corte.

Las verificaciones de las 22:47 y 22:58 UTC cubren la gestión de colas
y del journal, el historial interactivo y la verificación del candidato.
Se confirmaron Rust estable 1.101.0, las 30 dependencias directas y
los 13 locks. Esos cambios reutilizan la biblioteca estándar de Python,
serde, serde_json y las dependencias ya resueltas del servicio. A las
23:02 UTC se cotejaron de nuevo ambos índices APK oficiales de Alpine
3.25 con los que se usan sin red en la construcción. Coincidieron
byte por byte.

Al implementar las autoridades especiales y la pantalla de perfiles se
repitió la verificación a las 22:37 y 22:41 UTC. Se confirmaron el canal de
Rust 1.101.0, los 30 crates directos y los 13 locks. El primer intento
agotó el tiempo en el ejemplo nativo de RPG. Los índices firmados de Alpine
3.25 main y community coincidieron con las descargas oficiales de las
22:35 UTC. Se reutilizan serde, libc y Ratatui sin nuevas dependencias.

Las verificaciones de autorización, actualización y recuperación de las
21:54, 22:03, 22:11 y 22:28 UTC volvieron a confirmar Rust 1.101.0, 30 dependencias
directas y 13 locks sin cambios compatibles. El medio de rescate usa
la biblioteca estándar de Python de la imagen y conserva las herramientas
de recuperación y PostgreSQL 19 del perfil. Los dos niveles de catálogo
se comprueban por separado de las versiones de los paquetes.

El control de las 21:32 UTC encontró nuevas publicaciones compatibles de
`wasm-bindgen`, `wasm-bindgen-macro`, `wasm-bindgen-macro-support` y
`wasm-bindgen-shared` (0.2.131) y de `js-sys` y `web-sys` (0.3.108).
Se actualizaron los locks de la raíz y de `cl_compiler`. La nueva arista de
`js-sys` usa el Tokio ya resuelto. No se añadió un destino WebAssembly al
producto instalado. La repetición con los registros oficiales a las 21:34 UTC
confirmó las 30 dependencias directas y los 13 locks. Se descargaron las
seis versiones nuevas con `cargo fetch --locked`.

Las revisiones del catálogo de autorizaciones y de PostgreSQL a las
20:54 y 21:13 UTC comprobaron Rust 1.101.0, las 30 dependencias directas
y los 13 archivos de bloqueo. Los cambios reutilizan las bibliotecas de
xattrs, serialización y acceso a PostgreSQL ya verificadas. Siguen vigentes
las restricciones de resolución y de paquetes de distribución de este corte.

Desde la raíz, con acceso a los registros oficiales, ejecutar al tomar un
componente y al cambiar su grafo de dependencias

```sh
python3 -B scripts/dev/audit_dependency_versions.py --check-locks --output target/dependencies.json
```

El informe compara el canal estable de Rust, crates.io y la resolución en seco
de cada lock. Una consulta fallida impide darlo por actualizado. Para los cambios,
revisar primero las versiones mayores y sus ABI, actualizar el manifiesto y
ejecutar `cargo update --manifest-path RUTA/Cargo.toml` en cada proyecto
afectado. Repetir la auditoría y las pruebas con `--locked`, incluidas las
features opcionales y las herramientas nativas. Comprobar por separado las
imágenes por digest y los paquetes estables de la distribución.

- A las 14:12 UTC del 24 de diciembre, el canal estable ya ofrecía
  Rust 1.101.0 (4fe83d837). Se actualizaron el proyecto, la imagen de desarrollo
  y `cargo-platform` 0.3.5 de la cadena de compilación de Aya. Se verificaron
  el compilador GNU, el destino musl y el compilador nativo musl de Rust.
  La auditoría inicial pasó para 29 de 29 crates directos y los 13 locks.
  La pantalla de alta de operadores usa `zeroize` 1.9.2 para limpiar los
  dos campos de contraseña al salir del formulario. Con ese cambio pasaron
  los 30 crates directos y 13 locks (19:12 UTC). Al exponer el analizador
  de CL como biblioteca interna de la TUI se repitió la auditoría con los
  mismos resultados (20:54 UTC). Las pruebas de CL incluyeron LLVM 23.
  Al volver a revisar la TUI durante el desarrollo, Cargo detectó
  `line-clipping` 0.3.9. Se actualizó desde 0.3.8 y se repitió la resolución
  de los 13 locks sin más actualizaciones compatibles. La dependencia
  transitiva `generic-array` 0.14.7 queda fijada por `crypto-common` 0.1.7.
  Cargo rechazó 0.14.9 al probar `--precise` en seco. La ruta de
  `ratatui-termwiz` hacia `termwiz`, `sha2` 0.10 y `digest` 0.10 es opcional y
  no se compilaba en la TUI. La revisión del 25 de diciembre retira esa ruta.
- En la revisión de perfiles a las 20:25 UTC se volvió a verificar el canal
  estable de Rust y los locks. La admisión de conexiones instaladas usa
  `zeroize` 1.9.2 para limpiar la memoria temporal de la consulta de estado.
  Los dos locks afectados incorporan esa versión. Se comprobó BusyBox
  1.38.0 con el índice del proyecto y la revisión r13 en Alpine 3.25.
  En el mismo índice se confirmaron musl 1.2.6-r7, OpenSSH 10.6_p2-r0,
  PostgreSQL 19.0-r1 y Python 3.14.11-r0 con su módulo zstd.
- En la misma jornada se verificaron los dos índices APK de Alpine 3.25
  contra el origen oficial. La imagen inicial de los constructores incluía
  BusyBox r9 y apk-tools 3.0.12. Los dos entornos efímeros se actualizan
  desde la caché firmada antes de compilar. También se actualiza el
  minirootfs de destino. Se aborta si `apk -q version -l '<'` informa
  paquetes atrasados. En la prueba sin red se instalaron 145 paquetes
  del perfil full, con BusyBox 1.38.0-r13 y apk-tools y libapk 3.0.15-r0.
  Conservar el índice y las actualizaciones de los paquetes base junto con
  las dependencias de las herramientas en la caché de cada construcción.
- CL con Inkwell 0.11, `llvm23-1`, `llvm-sys` 231.0.6 y SDK LLVM 23.1.8
  (`LLVM_SYS_231_PREFIX`). Para obtener el SDK y bpf-linker 0.13.0 se usa
  `scripts/build/fetch_native_tool.sh` con `llvm` o `bpf-linker` y un destino
  absoluto nuevo. Verifica SHA-256 y versión. El compilador estable se usa para
  espacio de usuario. La construcción eBPF con nightly es independiente.
- Alpine 3.25.1, GnuCOBOL 3.2 y PostgreSQL 19.0. La imagen de prueba inicial
  usó el paquete Rust de Alpine 1.100.1. El SDK oficial 1.101.0 tiene un
  triple distinto, `x86_64-unknown-linux-musl`. El 24 de diciembre se
  recompilaron productor y bibliotecas de RPG con el SDK oficial. Pasaron
  `scripts/build/rpg_native.sh build` y `gate` sobre el mismo paquete.
  La copia lógica identifica la versión principal del servidor y exige que
  herramientas, origen y destino coincidan. Se probó también con 18.7.
  Las imágenes de ensayos están identificadas en
  `scripts/test/fixture_images.py` y `scripts/test/test_private_pg_lifetime.sh`.
- En la imagen se verificaron las revisiones ofrecidas en la rama estable
  Alpine 3.25 para [Python 3.14.11](https://pkgs.alpinelinux.org/package/v3.25/main/x86_64/python3),
  [OpenSSL 3.5.10](https://pkgs.alpinelinux.org/package/v3.25/main/x86_64/openssl),
  [zlib 1.4](https://pkgs.alpinelinux.org/package/v3.25/main/x86_64/zlib),
  [util-linux 2.42.4-r3](https://pkgs.alpinelinux.org/package/v3.25/main/x86_64/util-linux)
  y e2fsprogs 1.47.4. En una compilación local aislada se verificaron los
  SHA-256 oficiales de [Python 3.15.3](https://www.python.org/downloads/release/python-3153/)
  y [OpenSSL 4.1.1](https://github.com/openssl/openssl/releases/tag/openssl-4.1.1).
  Pasaron las 17 pruebas de mantenimiento y formato de imagen con esas dos
  versiones. La imagen conserva la ABI de Python y libcrypto de su rama
  firmada. Verificar el salto al cambiar la base de distribución.
- El medio de rescate instala [python3-zstd 3.14.11-r0](https://pkgs.alpinelinux.org/package/v3.25/main/x86_64/python3-zstd)
  y [zstd-libs 1.6.0-r1](https://pkgs.alpinelinux.org/package/v3.25/main/x86_64/zstd-libs).
  Se comprobó el APK con las claves de la distribución y la instalación
  contra su índice firmado. Las diez pruebas de lectura y escritura de imagen
  pasaron también dentro de Alpine sin red. El constructor comprueba que la
  extensión está disponible antes de generar la ISO.
- La recuperación usa [age 1.4.0](https://github.com/FiloSottile/age/releases/tag/v1.4.0)
  y `age-keygen` del mismo [paquete estable de Alpine](https://pkgs.alpinelinux.org/package/v3.25/community/x86_64/age).
  Se verificaron el paquete con el índice firmado, la versión del ejecutable y
  el cifrado y descifrado con una identidad de prueba en el entorno de rescate.
- [OpenSSH 10.6_p2-r0](https://pkgs.alpinelinux.org/package/v3.25/main/x86_64/openssh)
  coincide con el paquete del índice firmado de Alpine v3.25, comprobado el
  24 de diciembre. El [perfil de terminal](architecture/ssh-terminal-entry.md)
  usa el cliente, el servidor y `ssh-keygen` del medio. No requiere un servicio
  SSH en el anfitrión de las pruebas.

- A las 16:20 UTC se confirmó nuevamente Rust 1.101.0, los 29 crates y los
  13 locks. El loader usa `sha2` 0.11.3, ya presente en el workspace, para
  contrastar el ELF original con la imagen instalada. La compilación BPF
  requiere `target-cpu=v3` por las operaciones atómicas del registro de
  autoridades. La prueba de carga coteja el hash antes de la relocación.

- A las 17:19 UTC se repitió la auditoría para ORDAPP, PRTF, spool y
  las pruebas de capacidad. El canal estable conserva Rust 1.101.0,
  los 29 crates directos están al día y los 13 locks resuelven sin
  cambios. El informe COBOL usa la biblioteca estática musl de la
  compilación optimizada. Las pruebas nativas de reportes requieren
  el entorno preparado por `scripts/test/test_workspace.py`.

## 2026-12-23 · Rust 1.100.1 y Aya eBPF 0.3.0

El auditor `python3 -B scripts/dev/audit_dependency_versions.py` contrastó
el compilador con el canal estable de Rust y las dependencias directas con
crates.io. Coincidieron el compilador y 28 de las 29 declaraciones auditadas.
Se actualizaron los locks y el toolchain de la imagen de desarrollo. Para
Aya eBPF se adaptaron las llamadas a mapas que ahora requieren referencias.
La compilación especializada con nightly, rust-src y bpf-linker y el examen
del ELF son independientes de la activación en el kernel.

El auditor aún devuelve 1 por `llvm-sys` 231.0.6. El backend opcional de CL
usa Inkwell 0.11 con `llvm22-1` y ABI estricta, resuelta en el lock como
221.1.1. El cambio de ABI requiere migrar a la vez el SDK y los bindings,
y repetir las pruebas de generación y ejecución de CL. Esta auditoría no
acredita los paquetes de plataforma ni dependencias transitivas actuales.

## 2026-11-12 private PostgreSQL fixture exception

Official image18.6-trixie was selected by immutable digest
`sha256:e3d24f6906d0760bf4da0dae872415391ededefad23fd471c47dc53b0ddf3c42`
for the [real Original/close fixture](plan/postgres-original-lifetime-20261112.md).
[PostgreSQL versioning](https://www.postgresql.org/support/versioning/) lists18.7
released today; an official18.7-trixie manifest lookup returned no such manifest
at preparation time. The [Docker Official Images library](https://github.com/docker-library/official-images/blob/master/library/postgres)
then advertised18.6-trixie; upstream Docker source revision was
e00e1bd34ec5c8a8e7ad89b273b3d42efaf6d5bc. This is a dated fixture availability
exception, not a product compatibility upgrade, latest-version claim or18.7 PASS.
Cargo.lock and unrelated crate pins were not changed in this SQL block.

## LLVM22: composición lógica cerrada, dependencias intactas — 29/10/2026

[Predicados enteros conocidos *NOT/*AND/*OR](plan/llvm-known-logical-20261029.md):
157 Rust,47 ejecuciones nativas/92 rechazos y Clippy estricto PASS. Misma cache/
perfil/SDK, sin rebuild de dependencia.13 locks/22 bundles/6 deps/401 nodos
preservados. No cierra LLVM23/otros tipos/inputs/status dinámicos o gates globales.

## LLVM22: anidación cerrada, sin rebuild — 29/10/2026

61ad233 conserva Rust1.99.1/SDK22.1.8/perfil LLVM/dev y13 locks. Seis dependencias,
C/runtime/guards y401 nodos build/tests/Clippy por hash intactos;144 Rust y consumidor
privado PASS. Excepción LLVM23 pendiente. Próxima compilación bloqueada por presupuesto
de capacidad, sin bajar reserva ni podar. [Calificación](plan/llvm-nested-if-20261029.md).

## LLVM22: IF en MONMSG, misma cache — 29/10/2026

da99c0c conserva Rust1.99.1/SDK22.1.8/perfil LLVM/dev y13 locks. Seis dependencias,
C/runtime/guards y401 nodos build/tests/Clippy mantienen hash, sin rebuild.
139 Rust y consumidor privado PASS; excepción LLVM23 pendiente.
[Contrato y recursos](plan/llvm-handler-if-20261029.md).

## LLVM22: IF entero cerrado, mismas dependencias — 29/10/2026

4e6eb33 conserva Rust 1.99.1/SDK 22.1.8/perfil LLVM/dev y 13 locks. Sin rebuild de
dependencia; seis archives/dependencias, C/runtime/guards y 401 nodos build/tests/
Clippy conservan hash. 135 Rust y consumidores privados PASS; LLVM23 sigue como
excepción pendiente. [Calificación y presupuesto](plan/llvm-closed-if-20261029.md).

## LLVM22: RETURN cerrado, subgrafo conservado — 29/10/2026

3650219 conserva Rust 1.99.1, SDK 22.1.8 y 13 locks, sin rebuild de dependencia.
Los 401 nodos build/tests/Clippy mantienen metadata; C/runtime y seis dependencias
calificadas por hash intactos.129 Rust y consumidor privado PASS; LLVM23 sigue
como excepción pendiente. [Alcance y presupuesto](plan/llvm-closed-return-20261029.md).

## LLVM22: status conocido y modos de cache — 29/10/2026

2d663db conserva Rust1.99.1, SDK22.1.8 y13 locks. Seis artifacts/runtime y C
preservados por hash. Clippy recompuso unidades host/check locales omitidas por
el inventario de limpieza; no rebuild de archives calificados ni registry nuevo.
Conservar build/tests/Clippy y build scripts al inventariar futuros caches.
[Calificación y límites](plan/llvm-cpf-monmsg-retention-20261029.md).

## LLVM22: copias CHAR y LEN, misma cache — 29/10/2026

ef4ad2e/434c7e9 conservan Rust1.99.1, SDK22.1.8, LLVM/dev y13 locks. Seis
artifacts, C predeterminado/runtime y guards verificados por hash; ninguna
dependencia recompilada.120 Rust, Clippy all-targets y consumidor compacto PASS;
no adaptación LLVM23 ni reconstrucción global.
[Calificación y capacidad restante](plan/llvm-char-copy-len-20261029.md).

## LLVM22: CHGVAR literal, mismas dependencias — 29/10/2026

a041a7a conserva SDK22.1.8, Rust1.99.1, perfil LLVM/dev y13 locks. Seis artifacts
y C predeterminado verificados por hash; ninguna dependencia recompilada. 113
Rust, Clippy all-targets y consumidor compacto PASS; LLVM23 sigue como excepción.
[Recursos y límites](plan/llvm-literal-assignment-20261029.md).

## LLVM22: inicialización CHAR cerrada con cache reutilizado — 29/10/2026

a4543cd conserva SDK22.1.8, ABI221/InkWell0.11,13 locks y artifacts de dependencias
verificados.109 pruebas y consumidor real PASS; no rebuild de dependencia, otro
perfil, versión nueva o LLVM23. El presupuesto específico no aplica a un rebuild.
[Calificación y límites](plan/llvm-closed-character-20261029.md).

## LLVM22: literal posicional, mismo perfil/dependencias — 29/10/2026

fc26667 extiende sólo la forma de literal posicional existente en C; SDK22.1.8,
ABI221/Inkwell0.11 y13 locks permanecen.104 pruebas CL/LLVM y consumidor real
PASS, Cargo Clippy all-targets estricto PASS. No adaptación23 ni lowering completo.
[Calificación con presupuesto medido](plan/llvm-positional-capacity-20261029.md).

## LLVM22: avance funcional acotado posterior — 29/10/2026

Se implementa/califica MSG literal informativo con el SDK22.1.8 existente,
sin cambiar pins/manifests/13 locks ni migrar ABI23.230 pruebas focalizadas y
consumidor real PASS; resto de lowering pendiente. La excepción23 se conserva.
[Detalle y limitaciones de capacidad/lint](plan/llvm-literal-info-20261029.md).

# Versiones estables y excepciones verificadas

Calificación acotada LLVM22 posterior29/10: SDK oficial22.1.8 privado, enlace
mediante llvm-sys con ABI estricto y rechazo del lowering no implementado.
762 Rust distintas +4 Python y Clippy base/LLVM PASS;13 locks byte-idénticos.
La semántica positiva LLVM se limita al programa sin operaciones, enlazado y
ejecutado con retorno0. Mensajes/CALL/valores/control/módulos siguen sin lowering
LLVM; el compilador C normal quedó restaurado. La migración LLVM23 y el gate
completo permanecen pendientes, con excepción explícita de versión conservada.
[Contrato, TDD, SDK y rollback](plan/llvm22-bounded-qualification-20261029.md)
· [Auditoría posterior](plan/dependency-audit-llvm22-20261029.json).

Actualización Aya posterior29/10: Aya0.16.0/aya-obj0.6/object0.40 incorporados;
757 Rust distintas +4 Python, siete Clippy y compilación BPF/offline consumers PASS.
Auditoría oficial de29 crates/Rust: `unresolved=[]`, exit0, con excepción LLVM
explícita pendiente. Nightly/linker/Clang23.1.4 privados sirven al build BPF;
el backend CL sigue en ABI22 y no está adaptado/calificado para23. Verificador
kernel/attachment, VM e integración instalada no ejecutados ni aceptados.
[Compatibilidad, TDD, artefacto y rollback](plan/aya-loader-bpf-validation-20261029.md)
· [Auditoría actual](plan/dependency-audit-aya-20261029.json).

Los siguientes son checkpoints históricos:

Actualización userspace posterior29/10: cc1.10.0, rustix1.1.6, xattr1.7.0 y
unicode-width0.2.3 incorporados conjuntamente en tres manifests/cuatro locks.
**752 pruebas Rust distintas +4 Python, formato, auditor estático y Clippy de
siete consumidores PASS.** Auditoría oficial:29 crates/Rust vigente; sólo Aya
permanece en `unresolved`. El gate global sigue FAIL, con Aya0.14→0.16 y la
excepción LLVM22→23 pendientes de adaptación/calificación separada.
[Diferencias oficiales, recibo, límites y rollback](plan/userspace-dependency-upgrade-20261029.md)
· [Auditoría posterior](plan/dependency-audit-userspace-20261029.json).

Checkpoint previo, conservado como histórico:

Auditoría29/10: Rust1.99.1 vigente. El auditor ahora reconoce pins exactos
`=versión` y conserva las declaraciones originales; cuatro tests de regresión
PASS. Las actualizaciones reales pendientes son aya0.16.0, cc1.10.0,
rustix1.1.6, unicode-width0.2.3 y xattr1.7.0; el gate de últimas versiones
sigue FAIL hasta actualizarlas/validarlas. LLVM23 conserva su excepción de ABI22,
sin aceptación opcional nueva. No se cambiaron manifests ni locks en esta tanda.
[Salud agregada, fuentes y plan de adaptación](plan/candidate-health-20261029.md)
· [Metadata oficial fechada](plan/dependency-audit-20261029.json).
Los PASS históricos siguientes no sustituyen esta auditoría actual.

Actualización22/10: [D11F](architecture/D11F-concurrency-batch-rc.md) repitió la
auditoría oficial PASS, RC completo y casos PG/batch/concurrencia. El código
userspace y los locks de D11E no cambian; la excepción LLVM opcional sigue abierta.
BPF compiló con nightly/rust-src ya instalados; no se afirma ejecución kernel.
Los apartados anteriores conservan las observaciones y excepciones fechadas.

## Integración Andrex21–22/10/2026 — pins actualizados, calificación parcial

Metadata oficial recuperada mediante el auditor: Rust stable1.99.1 (manifiesto
15/10), cc1.9.0, libc0.2.191, serde_json1.0.154, sha2 directa0.11.1,
tokio1.54.1 e Inkwell0.11.0. Se actualizan declaraciones compatibles y ambos
lockfiles como bloque; la integración y sus resultados se registran en resume.
Build userspace, gate rápido y recorridos nativos/PG acotados PASS según [D11E](architecture/D11E-andrex-native-integration.md). RC completo, concurrencia y regresión batch siguen abiertos; no es calificación completa de todas las features.
El alias stable instalado informa exactamente Rust1.99.1; se usa con observación
registrada y RUSTUP_TOOLCHAIN=stable para evitar instalar otra copia nominal.
El pin del proyecto y Dockerfile pasan a1.99.1; no se cambia el default del host.

**Excepción actualizada, no upgrade/gate aceptado:** Inkwell0.11.0 ya soporta
LLVM23 y conserva llvm22-1, según su metadata oficial. Se retiene llvm-sys221.1.0
con la selección opcional LLVM22; latest estable es231.0.1, que exige cambiar
el ABI seleccionado y preparar LLVM23 nativo. El host sólo tiene LLVM18/21,
sin LLVM22/23 apropiado. No se instala LLVM ni se certifica el backend opcional.
Plan: preparar LLVM23 autorizado, cambiar conjuntamente feature/llvm-sys,
adaptar build.rs/lowering y validar compilación/CALL nativos por ese backend.
El motivo histórico «Inkwell no soporta23» de la tabla inferior queda superado;
el auditor ya no lo repite y sólo reconoce esta excepción para selección22/221
frente a231. Usuariospace C predeterminado y requisitos eBPF se califican aparte.

Fuentes de versiones: manifiesto oficial Rust y APIs crates.io usadas por el
auditor; features de [Inkwell0.11.0](https://crates.io/api/v1/crates/inkwell/0.11.0)
y [llvm-sys231.0.1](https://crates.io/api/v1/crates/llvm-sys/231.0.1).
La evidencia conserva respuestas oficiales, errores iniciales y logs separados.

Revisión: 2026-10-20. Aplicar la regla de [AGENTS.md](../AGENTS.md): comprobar
fuentes oficiales, actualizar declaraciones/lockfiles compatibles en bloques,
adaptar código y probar funcionalidades importantes al cerrar. Latest no
significa preview/nightly. No actualizar herramientas ajenas al proyecto.

## Auditoría oficial20/10/2026 — actualizaciones pendientes

Al recuperarse lectura externa autorizada se ejecutó el auditor existente sobre
28 crates directos y manifiesto Rust.22 declaraciones coinciden con latest
stable, llvm-sys conserva su excepción previa y cinco crates más Rust requieren
actualización. La auditoría devuelve FAIL para esa tarea; las versiones probadas
no se presentan como latest ni como actualización aceptada.

| Componente | Pin probado | Stable oficial observada | Estado / siguiente bloque |
| --- | --- | --- | --- |
| Rust | 1.99.0 | 1.99.1, manifiesto15/10 | Nueva toolchain no instalada bajo restricción vigente; actualizar pin/Dockerfile y validar cuando se permita preparar esa toolchain. |
| cc | 1.6.0 | 1.9.0 | Actualización pendiente en siguiente bloque coherente; revisar MSRV/build scripts, ambos locks y features especializadas. |
| libc | 0.2.190 | 0.2.191 | Actualización pendiente; repetir contratos de UID/FD/límites/ELF y caller nativo. |
| serde_json | 1.0.151 | 1.0.154 | Actualización pendiente; verificar bytes/digests legacy, snapshots y protocolo sin perder compatibilidad. |
| sha2 | 0.11.0 directa | 0.11.1 | Actualización pendiente; verificar digests/manifiestos/recibos; sha2 transitiva0.10 no se fuerza a otro major. |
| tokio | 1.53.2 | 1.54.0 | Actualización pendiente; revisar runtime/cancelación y PostgreSQL actual cuando haya instancia autorizada. |

Fuentes: [manifiesto Rust](https://static.rust-lang.org/dist/channel-rust-stable.toml),
[cc](https://crates.io/api/v1/crates/cc),
[libc](https://crates.io/api/v1/crates/libc),
[serde_json](https://crates.io/api/v1/crates/serde_json),
[sha2](https://crates.io/api/v1/crates/sha2),
[tokio](https://crates.io/api/v1/crates/tokio). No se deduce compatibilidad sólo
por el número ni se cambia el resolver de una tanda ya probada para publicarla.
La actualización de crates no se ejecutó en este cierre: requiere su propio
bloque de adaptación/locks/regresión. No es una excepción de compatibilidad
aceptada ni un cierre de G02; la preparación de Rust está además bloqueada por
la prohibición de instalaciones de esta fase. Esta nota no autoriza instalar.

D07R se califica con1.99.0/lock existente,1116 Rust y90Python, no con las nuevas
versiones. El informe completo quedó en evidencia privada de publicación, sin
subir outputs/entorno/credenciales; este resumen versionado contiene sólo
metadata pública. Se conserva a continuación la evidencia histórica fechada.

## Bloque histórico de actualización08/10/2026

`rust-toolchain.toml` y Dockerfile usan **Rust 1.99.0**, stable oficial del
2026-10-01: [manifiesto Rust](https://static.rust-lang.org/dist/channel-rust-stable.toml).
El pin reproducible debe avanzar cuando se verifique una nueva stable; no
congelarlo por omitir auditorías. Cargo.lock raíz es el contrato principal;
cl_compiler/Cargo.lock conserva el workspace histórico separado y también se
regenera. Ambos carecen de paquetes prerelease después de esta actualización.

Ejecutar desde la raíz:

```sh
python3 scripts/dev/audit_dependency_versions.py --output output/dependency-audit.json
cargo update --workspace
cargo update
```

El auditor consulta el manifiesto oficial Rust y `max_stable_version` de
[crates.io](https://crates.io), muestra declaraciones/resoluciones de ambos
lockfiles y falla ante faltantes/errores no documentados. No instala ni cambia
red/credenciales. En esa auditoría08/10:28 crates directos,27 declarados en su última
stable observada entonces; llvm-sys tiene la excepción siguiente. Cargo resuelve las últimas
transitivas compatibles, sin forzar majors ajenos contra contratos upstream.
No afirmar que todo paquete transitivo está en el último major global.

| Componente | Excepción / límite | Plan |
| --- | --- | --- |
| llvm-sys | Latest stable **231.0.0** corresponde a LLVM 23; Inkwell latest stable **0.10.0** sólo anuncia features hasta LLVM 22. Se usa **221.1.0** con `llvm22-1`, eliminando la mezcla previa LLVM 20/22. | Adoptar LLVM 23/llvm-sys 231 cuando Inkwell publique soporte compatible y verificar lowering/ABI; no declarar actualización completa mientras tanto. |
| LLVM del backend opcional | Última release oficial LLVM **23.1.3**; sysroot privado usa paquete Debian firmado **22.1.8**, compatible con Inkwell. | Misma dependencia de soporte LLVM 23; Docker userspace normal no certifica el backend opcional ni su lowering incompleto. |
| generic-array | Cargo rechaza **0.14.9** porque crypto-common **0.1.7** exige exactamente **0.14.7** en la rama transitiva termwiz → sha2 0.10 → digest 0.10. | Esperar/adaptar actualización upstream compatible; no deshabilitar funcionalidades ni forzar override sin verificar toda la cadena. |
| eBPF target | Rust stable 1.99 rechaza `-Z build-std=core`; no están instalados bpf-linker ni core precompilado del target. Host check/Clippy con Aya 0.2.1 comprueban API, no bytecode/verifier/LSM. | Preparar/calificar toolchain BPF específico antes de full. Nightly requerido por el build actual es una excepción explícita, no selección automática de latest ni nueva instalación autorizada por inferencia. |
| Alpine / kernel / GnuCOBOL / PostgreSQL upstream | Consultas oficiales devolvieron 403; no se eludieron ni se cambiaron pins por suposición. | Habilitar lectura autorizada de las fuentes oficiales y contrastar últimos estables antes de actualizar pins de distribución/kernel/datos. No certificar latest global ni ISO final con este bloqueo. |

LLVM 23 se contrastó con la [release oficial](https://github.com/llvm/llvm-project/releases/tag/llvmorg-23.1.3).
Las features Inkwell y el motivo de rechazo generic-array constan en evidencia
de registry/resolver, no en una suposición de compatibilidad. El repositorio
Debian ya configurado se refrescó con metadata firmada sin agregar repositorios;
GnuCOBOL instalado **3.2.0**, paquete candidato **3.2-3** coincide con ese canal.
Esto no resuelve la comprobación de última versión upstream que recibió 403.
PostgreSQL **18.6** usado en fixtures sigue siendo una versión de prueba
identificada, no afirmación de última upstream o migración operacional.

Los paquetes LLVM se descargaron/extrajeron sin root en
`/workspace/.linux400-env/llvm22`; hashes y logs están en
`output/validation/cloud-stable-dependencies-20261008/`. No se instaló nada en
el host ni se cambiaron sus permisos. Para el backend opcional en este cloud:

```sh
source /workspace/.linux400-env/env.sh
unset L400_RUNTIME_SOCKET L400_RUNTIME_FD L400_ROOT L400_RUN_DIR L400_SPOOL_DIR
export PATH=/workspace/.linux400-env/llvm22/usr/lib/llvm-22/bin:$PATH
export LLVM_SYS_221_PREFIX=/workspace/.linux400-env/llvm22/usr/lib/llvm-22
export LD_LIBRARY_PATH=/workspace/.linux400-env/llvm22/usr/lib/x86_64-linux-gnu:$LD_LIBRARY_PATH
export LIBRARY_PATH=/workspace/.linux400-env/llvm22/usr/lib/x86_64-linux-gnu
cargo test -p clc --features llvm-backend --locked --frozen
```

Enlace y 19 tests pasan. Los tests existentes de generación C no acreditan
lowering LLVM completo: ese backend conserva prototipos/alcance pendiente.
Restaurar build de features default antes de ejecutar sondas del producto C.
Aya eBPF 0.2.1 se adapta a `ctx.arg` seguro y APIs genéricas de mapas; no elimina
los unsafe necesarios de acceso a memoria/helper ni certifica políticas kernel.

GitHub Actions del proyecto usan releases estables verificadas: checkout
**v7.0.1**, cache **v6.1.0**, upload-artifact **v7.0.2**, github-script **v9.0.0**,
action-gh-release **v3.0.3**. Se contrastaron manifests oficiales y inputs del
repositorio; Node 24, refs sólo, resto de workflows byte-equivalente. No se
ejecutó branch protection, release ni publicación de assets. OpenCode es
herramienta externa de asistencia y conserva su configuración. La ejecución de
estos nuevos refs en CI debe verificarse al publicar el commit exacto autorizado.

Evidencia: `official-audit.json`, `actions-stable.json`, manifests de actions,
`workflow-check.json`, logs Cargo/LLVM/apt y `summary.json` en el directorio de
validación. Errores quedan registrados; no se ocultan mediante rollback de
tests, exclusiones nuevas, overrides o éxito ficticio.

CI del SHA `c23aa1459dbce0794c117c67810919d41e9807df` terminó success
en [37840748528](https://github.com/andrescastiglia/linux400/actions/runs/37840748528),
Tests + smoke y Build ISO, con los refs actualizados. No acepta full/kernel,
instalación ni ISO final.


## CI image pull quota (2026-10-09)

The supplied Docker125 stderr confirms anonymous Hub pull-rate exhaustion before
the Alpine rootfs script. Andrés subsequently requested `alpine:latest` as
the Docker tool image (2026-10-09); no alternate registry/account
rotation. PR CI caches a legally acquired Docker save archive and observed
RepoDigest/config identity, verifies integrity before load, and uses exact ID
with `--pull=never`. Cache is scoped Actions data, not registry signature proof.
A cold cache needs an available original image or an explicit elapsed six-hour
cooldown, then one pull with no automatic retry; elapsed time is not an available
quota guarantee. Save cache before later rootfs steps so subsequent failures do
not discard the legal acquisition. The mutable latest selector has an exact UTC-day cache bucket and acquisition
date/digest provenance; restore is not a fresh remote tag resolution. The
rootfs script still pins minirootfs/repositories to Alpine3.23 independently.

Existing credential names could not be inspected (403); no login assumptions or
new CI persistent access. One explicitly requested Cloud device-login attempt
failed to start web login and was cancelled at Username without credentials.
No code issued. Cloud login does not authenticate GitHub Actions. Proposed
DOCKERHUB_USERNAME/DOCKERHUB_TOKEN secrets require user configuration/approval
and a separate official runner login; do not copy Cloud credentials.
If existing authorized names are provided, use official
Docker login only with those secrets and ephemeral runner configuration; no
new account/token or credential values in chat. Otherwise wait for quota.
Official sources: [pull limits](https://docs.docker.com/docker-hub/usage/pulls/),
[save](https://docs.docker.com/reference/cli/docker/image/save/),
[load](https://docs.docker.com/reference/cli/docker/image/load/),
[run pull policy](https://docs.docker.com/reference/cli/docker/container/run/),
[scoped cache restore/save](https://github.com/actions/cache).
No ISO/full gate accepted until actual build passes.


## Authorized existing Docker Hub CI credentials (2026-10-09)

Andrés confirmed DOCKERHUB_USERNAME/DOCKERHUB_TOKEN already configured in GitHub
and authorized their use for pulls. Workflows consume only the existing secret
references through official docker/login-action4.6.0, pinned to commit
dbcb813823bdd20940b903addbd779551569679f (official release metadata checked).
No values are read/copied by this agent, no account/token/access is created.
PR authentication is confined to the image job, same-repository PRs and non-
Dependabot actors, with contents:read and private runner.temp DOCKER_CONFIG;
no new events/id-token/package rights. Normal immediate logout and action post-
logout remove authentication; configuration is outside cache/artifacts/container.
Packaging retains its existing triggers/permissions and never runs on this WIP.
No image pushes or credential transfer to Cloud/other repositories.

Successful login explicitly authorizes one cold Alpine pull now; without success
PR preparation uses --no-pull. Archive/digest/configID/date checks, daily mutable-
latest cache and --pull=never execution remain. Credential/action scopes for
Buildx do not authenticate docker pull, so no misleading Buildx scope is applied.
Actual PAT permissions remain those configured by Andrés; workflow only pulls.
The secret-free provenance JSON is uploaded independently and digest/date are
recorded as a public check notice; never upload Docker configuration.
Login/pull/ISO outcomes and resolved Alpine digest remain pending exact-SHA CI.
Official action: https://github.com/docker/login-action/releases/tag/v4.6.0

## Alpine latest observado en cloud — 2026-10-10

Docker Hub oficial, por ruta permitida, resolvió alpine:latest a
sha256:294b683cb724975bec92580e1e685676bd4b50bda910ddb8c51d4cabeaec77e6;
configID sha256:320994c3b997e2ec6433f717f153e108023c5bec8fefa8d76b83451d16d05ea8.
La ejecución offline de esa imagen leyó /etc/alpine-release=3.24.2. Latest es
mutable; ésta es la observación fechada, no garantía de una versión futura.
El builder default pasa a release3.24.2/repositorios3.24, coherentes y explícitos;
ALPINE_RELEASE permite otra release y ALPINE_VERSION incompatible falla antes
de red. Ya no mezcla latest3.24.2 con minirootfs/repositorios3.23.

Sólo el base image está disponible por esta ruta. El CONNECT403 del CDN oficial
de Alpine sigue vigente: no se cambió endpoint/red/credenciales ni se reintentó
para eludirlo. No se descargó minirootfs ni se comprobó disponibilidad de
postgresql18 u otros paquetes de3.24. La actualización de inputs no certifica
rootfs, ISO ni compatibilidad completa. Herramientas Debian de usuario y QEMU
TCG/OVMF están preparadas; sonda admite --firmware-dir y --qemu-data-dir sin
cambiar defaults, límites, assertions ni perfil. Sin push hasta nuevos minutos
Actions conforme instrucción vigente.

## GnuCOBOL y contrato del rootfs —2026-10-18

[GNU oficial](https://gnucobol.sourceforge.io/) sigue publicando3.2 como release
actual. Las sondas nativas usan el GnuCOBOL3.2 ya cacheado, sin nueva instalación.
[Metadata Alpine edge](https://pkgs.alpinelinux.org/package/edge/community/x86_64/gnucobol)
reporta gnucobol3.2-r0 y gcc/gmp-dev/musl-dev/libcob4; sólo confirma nombre y
contrato de ese canal. Las páginas v3.24/x86_64 y aarch64 no fueron accesibles:
no se presume disponibilidad ni se cambia la rama estable seleccionada.
D07A incorpora gnucobol al pedido obligatorio y exige compilación C/COBOL real
con los artefactos instalados antes de anunciar rootfs listo. En Cloud se
verifican artefactos glibc privados y staging, no paquetes Alpine/musl. Apk falta
en el host y el preflight falla antes de descarga/build/reemplazo. No se instala
apk, agrega emulación o usa edge/mirrors para sortear bloqueos. El CONNECT403
anterior permanece histórico; no acredita una cuota actual. Sin pulls, GitHub
ni cambios de dependencias Cargo, herramientas de host o infraestructura.
