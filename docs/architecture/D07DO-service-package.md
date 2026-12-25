# D07DO — paquete SRVPGM C y ciclo de catálogo local

24/10/2026. Incremento finito del contrato estático D07DJ/D07DK: productor C real,
crear/consultar/validar enlace catalogado y consumo por entradas preenlazadas.
No es una implementación general de CRTSRVPGM/BNDDIR de IBM ni un loader.

## Comprobación instalada del 24 de diciembre

La imagen incluye `/usr/include/l400_service_v1.h`. El control de distribución
compila con esta cabecera y conserva su huella en el inventario. La actualización
desde el esquema 103 sólo la instala si la ruta está libre.

`installed_toolchain_probe.py` prepara un proveedor C de prueba en un sistema
descartable con el `c400c` de la imagen. Un trabajo autenticado crea
`QGPL/DEVSRV` y el [directorio local](D07DP-language-service-packages-bnddir.md)
`QGPL/DEVLINK`. Se cotejan el contrato serializado, la versión, el símbolo,
el identificador y los bytes publicados. Se rechazan el reemplazo, una
entrada duplicada y un contrato incorrecto en cada tipo de enlace.

Un segundo usuario no puede consultar los objetos privados. El administrador
concede acceso al directorio y luego al servicio. Al quitarle el acceso al
servicio, el mismo trabajo pierde la posibilidad de validar el enlace.
El control termina al validar las referencias vivas. El código del proveedor
requiere vinculación estática de confianza para ejecutarse.

## Productor

`c400c --srvpgm --service-descriptor descriptor.json --input producer.c
--output /l400/APP/PACKAGE -I <include>` selecciona un modo separado de programa,
módulo y reporte. El descriptor es el JSON `Descriptor` completo del binder:
ABI local, provider/producer, target actual y exports con nombre/símbolo/versión,
formales ordenados y retorno. No es binder source IBM.

Se captura fuente regular, sin symlink final, un solo enlace, sin setid y hasta
64 KiB, y descriptor de hasta 32 KiB. El modo utiliza las herramientas existentes
`cc` C11/PIC y `ld -r`; no ejecuta el objeto. Una declaración C forzada exige la
convención `uint32_t entry(void *, const l400_service_call_v1 *)`. El enlace
parcial `--require-defined` requiere la definición de cada símbolo declarado;
prototipos incompatibles y exports ausentes fallan antes de publicar. Los headers
necesarios se pasan con `-I`; los includes relativos conservan el directorio de
la fuente. No se permiten links de programa ni PRTF simultáneos.

El resultado es `L400SERVICE1` existente con descriptor y payload `L400SRVC1`:
receta versionada, productor c400c, hash de fuente, hash de módulo y los bytes
ELF relocatables nativos. Se validan integridad, tamaño total de hasta 16 MiB,
forma ELF, target y receta. El hash de fuente es de esa unidad capturada;
no afirma capturar todos los headers, atestar el código o certificar ABI/estado.
La asociación con una entrada enlazada sigue siendo responsabilidad explícita
del host de confianza, como en el binder existente.

Un fallo de sync posterior a la publicación conserva el destino e informa que
puede estar publicado, para inspeccionar antes de repetir.

Standalone crea un nuevo `*FILE` atributo `SRVPKG`, no ejecutable y privado, con
manifest de toolchain. `L400_TOOLCHAIN_ARTIFACT_ONLY=1` emite sólo los mismos bytes
para su importación autorizada. El destino nunca se reemplaza implícitamente.

## Comandos CMD99

| Comando local | Contrato y resultado |
| --- | --- |
| `CRTSRVPGM SRVPGM(APP/COUNTER) FROMFILE(APP/PACKAGE)` | Lee el `*FILE/SRVPKG` autorizado, valida el paquete y crea un `*SRVPGM/SRVPKG` privado nuevo con los mismos bytes |
| `DSPSRVPGM SRVPGM(APP/COUNTER)` | Consulta identidad, firma completa de cada export, versiones, digest del contrato/artefacto y hashes de fuente/módulo |
| `L400BNDSRV SRVPGM(APP/COUNTER) CONTRACT('<digest-revisado>')` | Valida un plan de enlace estático contra el SHA256 del descriptor completo, incluyendo versiones y target; no activa un servicio ni crea BNDDIR |

El digest real se obtiene del productor o la consulta; un contrato distinto no
se acepta por compartir nombre o forma de campos. Los comandos requieren
parámetros con keywords y referencias permanentes explícitas LIB/NAME. Rechazan
QTEMP, comodines, parámetros desconocidos, texto de control y reemplazo.

Reutilizan las definiciones QSYS compiladas, autoridad actual y granular,
identidad autenticada existente, lock de catálogo y guard de kernel configurado.
Crear exige CHANGE/ADD en la biblioteca y USE/READ del paquete; consultar exige
USE/READ; validar enlace añade EXECUTE del servicio. La captura mantiene FD,
identidad/metadata y directorios estables, sin seguir symlink final ni aceptar
hardlinks. No importa xattrs del paquete como autoridad del destino.

La publicación usa **únicamente la creación normal de payload catalogado ya
existente**, sin lógica nueva de recuperación o historia interactiva. Mantiene
ID, dueño y política privada normales. El dispatcher conserva el wrapper de
historia; las pruebas llaman sólo al handler de este ciclo autorizado, como
los fixtures previos DDS, nunca al wrapper F09. CMD99 requiere revisión/bootstrap
de definiciones en una instalación; no se actualizó ningún catálogo instalado.

## Flujo probado

`scripts/test/prepare_service_package_fixture.py` prepara únicamente el C de
fixture conocido del repositorio. Verifica receta/hash y extrae ese objeto del
paquete antes de cualquier catálogo; la feature de pruebas lo enlaza estáticamente
con hash fijado. El archivo usado contiene ese miembro exacto y una sola
definición del proveedor. Las pruebas comparan su hash con el paquete catalogado.
No se habilita cargar módulos del catálogo.

El fixture ejecuta el binario `c400c` construido desde este repositorio sobre
`fixture.c` real y sus headers formales C. Luego:

1. Crea y captura `*FILE/SRVPKG` generado por el compilador.
2. Crea `APP/COUNTER` con CRTSRVPGM, consulta su descriptor y DSPOBJD y valida el
   digest completo con L400BNDSRV; un cambio de versión semántica es rechazado.
3. Construye `c::registry` con las funciones C **ya enlazadas** y el payload exacto
   del paquete. Su artefacto debe coincidir byte por byte con el catalogado.
4. Hace bind/resolve A3/E2 y llama POST sobre el estado C real: retorno `2`, nota
   `NATIVE  ` y receipt `1`; cierre explícito. Los bytes del módulo del catálogo
   no se cargan ni se ejecutan.

Negativos: ABI C incorrecta, símbolo ausente, corrupción, receta de versión
incompatible aunque se recalcule el hash exterior, parámetros inválidos, alias de
archivo, atributo erróneo, comando/paquete/biblioteca sin autoridad y contención
del catálogo. No queda objeto parcial ni se permite reemplazo. La receta es
construcción verificable, no una firma criptográfica o aceptación instalada.

Los fixtures son una feature explícita `native-service-package-tests`, que
incluye los fixtures C existentes; requieren un `c400c` ya construido mediante
`L400_SERVICE_C400C` y el objeto de fixture revisado en
`L400_SERVICE_PACKAGE_OBJECT`/`L400_SERVICE_PACKAGE_MODULE_SHA256`. No añaden ese requisito al test graph por defecto.

Resultado: **68 pruebas únicas PASS**: 5 nuevas del paquete/catálogo, 1 nueva
del perfil CLI, 59 regresiones A3/E2 y 3 de metadata. Clippy estricto del core y
c400c, compilación TUI, formato focalizado y diff PASS. Generadores ignored no
cuentan como pruebas de producto.

## Código e integración aún pendientes

- Modos de empaquetado SRVPGM COBOL y RPG aún no implementados. Sus productores y
  consumidores nativos en proceso existentes no se presentan como paquetes.
- BNDDIR operativo, imports generales, constructor/disposición y representación
  de estado en un loader, resolución de dependencias/relocaciones y carga ELF
  aceptada siguen ausentes. L400BNDSRV sólo valida el plan del contrato.
- La integración instalada Session/Worker/CALL/F09 continúa excluida, sin ruta
  alternativa. No hay activación de servicios ni pruebas de impresión o jobs.
- Db2, pools físicos, ISO/full/ARM64/Alpine y XML no se califican aquí. Se conserva
  el aviso previo libcob/libxml 212/209 sin cambiar bibliotecas del host.

A3/E2 y el rechazo de firma/identidad/versión del binder se reutilizan; el paquete
no autoriza código arbitrario. Code for IBM i/TN5250 permanecen futuros y SLS/TIMI
excluidos.
