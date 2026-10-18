# D07D — Inputs SRC declarados para compilación C/COBOL (R08/F07)

## Decisión y alcance

Extensión Linux/400, metadata62. El circuito anterior compila sólo un miembro;
no permite integrar headers/copybooks de la misma aplicación conservando la
frontera de fuentes catalogadas. Este incremento permite seleccionar snapshots
explícitos de otros miembros SRC y registrar su procedencia. No representa un
grafo completo de dependencias, compilación incremental, módulo/SRVPGM, binder,
COPY de CL ni equivalencia general con opciones de compilación IBM.

CRTPGM y CRTCBLPGM admiten juntos:

```text
INCSRCFILE(QGPL/COPYBOOKS) INCSRCMBR(AMOUNTH NESTEDH)
```

Ambos son opcionales y deben aparecer juntos. Un archivo SRC explícito LIB/FILE,
1..8 miembros distintos, sin wildcard ni lista de rutas Linux. Se aplica la
normalización a mayúsculas del catálogo y su validación de nombres, incluidas
extensiones. Duplicados tras normalizar se rechazan. El nombre del fichero en
el worker es exactamente el del miembro normalizado: para AMOUNT.H usar
`#include "AMOUNT.H"`; para CBAMOUNT usar `COPY "CBAMOUNT".` No se crean alias,
subdirectorios o extensiones automáticas. Todos los includes transitivos que se
quieran resolver desde ese snapshot deben declararse también. CRTCLPGM rechaza
esas opciones expresamente.

La lectura exige USE sobre biblioteca y *FILE SRC del peer actual; cada miembro
usa la lectura acotada existente, O_NOFOLLOW, regular y de vínculo simple. Hasta
65536bytes UTF-8 por miembro, sin NUL: máximo512KiB para ocho includes. Fuente
principal conserva su límite64KiB. Antes de ejecutar el worker se construye el
manifiesto; si supera2048bytes se rechaza sin compilar/publicar. Nombres largos
pueden reducir el número efectivo admisible por ese límite, que es explícito.

## Implementación

El servicio mantiene el guard de escritura de catálogo de la compilación. Lee
la fuente principal y todos los miembros seleccionados antes de crear el worker,
autoriza cada acceso y captura nombre canónico, ID del SRC y contenido. Ningún
cambio por comandos del servicio puede entrar entre esas lecturas y publicación.
No se promete snapshot de modificaciones hechas por otro proceso con permisos
directos sobre el almacenamiento del servicio; ese acceso está fuera del protocolo.

En el área temporal privada del worker se crea includes/,0700, y una copia0600
por miembro. Cuando el daemon es root, fchown asigna carpeta y ficheros a la misma
identidad aislada que la fuente principal antes de lanzar el proceso. No se pasa
la ruta del catálogo ni un descriptor de SRC al compilador. Limpieza, límites,
FDs, entorno mínimo, cancelación y validación ELF conservan el circuito anterior.
`c400c --include DIR` pasa un argumento -I separado al compilador C; cob400c ya
admitía esa opción. La ruta usada por el servicio es su carpeta temporal, creada
por el daemon; el protocolo no proporciona una ruta Linux.

Esto **no crea un sandbox hermético del filesystem**. El lenguaje puede referir
otros headers/copybooks o rutas que la identidad Unix del worker ya pueda leer,
y el toolchain puede resolver librerías/headers del sistema. En el perfil dev,
daemon y worker pueden compartir UID. El test de miembro no seleccionado prueba
que falta del snapshot/search path de includes; no prueba inaccesibilidad Unix
general. No se cambian mounts, namespaces, capacidades, NSS o seguridad del host.

Si hay includes declarados, el daemon añade al manifiesto de toolchain existente:

```text
inputs_version=1
input_count=3
input_0_source=QGPL/SOURCES(INCMAIN)
input_0_file_id=<ID del SRC principal>
input_0_sha256=<SHA256 de su contenido completo>
input_1_source=QGPL/COPYBOOKS(AMOUNTH)
input_1_file_id=<ID del SRC de includes>
input_1_sha256=<SHA256 de ese miembro>
...
```

Índice0 es la fuente principal y el resto conserva el orden declarado. El daemon
asigna estos campos; no importa metadata del worker. Se publican con el ELF y
su metadata por staging/journal existentes. No se almacena payload adicional en
xattrs. El formato1 del manifiesto de toolchain admite estos campos adicionales;
el checksum del ELF y el verificador previo permanecen vigentes. CHKOBJINT no
relee fuentes ni certifica esos fingerprints como firma de confianza. Son
procedencia histórica, no autorización cacheada, firma o construcción reproducible.

OUTPUT(*PRINT) conserva esos mismos campos en su listado retenido de D07C, tanto
para ARTIFACT_READY como ERROR después de ejecutar el worker. Fuente inválida,
autoridad insuficiente, miembro ausente, opciones/límites inválidos fallan antes
de ejecutar y no prometen listado. El listado sigue sin certificar publicación.
Sin esas opciones se conserva el circuito previo y no aparecen fingerprints de
includes. Cambiar un SRC no recompila ni invalida automáticamente un *PGM. Un
rebuild explícito con REPLACE(*YES) captura nuevos contenidos/hashes; fallo de
compilación o publicación conserva las reglas de generación/recovery anteriores.

## Validación y límites pendientes

El fixture existente test_service_compilation añade C con dos headers anidados,
error sin selección y con miembro existente no seleccionado, rebuild observable
tras cambiar el header, y hashes/IDs compartidos por listado y programa. Prueba
los ocho miembros a64KiB y rechazo del manifiesto >2048bytes antes de publicación.
También nombres inválidos/duplicados/wildcard, parámetros incompletos, archivo
no SRC, miembro ausente, CL no admitido, symlink y hardlink.

COBOL usa un COPY declarado con decimal COMP-3, compara exactamente
9007199254740992.03 y detecta el cambio a .04 después de rebuild. Comprueba que
ELF/procedencia sobreviven reinicio. Se conserva la regresión obligatoria D07B/C
que recompila el *PGM CL, ejecuta las condiciones numéricas y repite CALL tras
reiniciar. No se vuelven a contar sus casos como requisitos nuevos.

La nueva integración de includes se ejecuta con peer/worker real UID1000 en
Cloud. La ruta privilegiada de fchown, Alpine/musl, rootfs instalado, ISO y ARM64
protegido no se califican con esa prueba. La regresión PostgreSQL/DDS focalizada no llegó a ejecutar casos: initdb falló
al crear base/4 con No space left on device en el volumen local Docker. Se
conservan log/resultado y no se cambia almacenamiento o infraestructura. No se
certifica ese consumidor integrado ni la matriz positiva entre namespaces.
C/COBOL/CL, unidades, Clippy, Python, terminal y RC se registran en
`evidence/cataloged-compile-inputs-20261018/VALIDATION.json` del checkpoint.

Siguen pendientes dependencias completas de toolchain/sistema, firmas, depuración,
include/binding por módulos, ABI general y demás requisitos R08/R09/F07. Hay otros
circuitos locales viables: por ejemplo RTVDTAARA decimal hacia variables CL con
validación de tipo/precisión y rechazo de truncamiento, bajo un contrato acotado.
