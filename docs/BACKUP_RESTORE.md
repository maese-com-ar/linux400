# Copia y recuperación de Linux/400

## Área de datos con el servicio activo

Desde un trabajo interactivo del propietario del servicio, con *ALL sobre
QSYS, el comando, la biblioteca y el área a guardar, usar F4 o la línea de
comandos. Terminar primero la transacción del propio trabajo. Otros trabajos
pueden seguir conectados, incluso con transacciones independientes abiertas.
El servicio serializa el acceso al catálogo durante la operación.
La biblioteca y el catálogo deben ser privados (modo `0700`), propiedad
del servicio. La inicialización crea las nuevas bibliotecas privadas.
Se conservan los permisos de bibliotecas anteriores, incluida QGPL.
Si una de ellas no cumple el requisito, el servicio rechaza su guardado.

```text
SAVOBJ OBJ(QGPL/BALANCE) OBJTYPE(*DTAARA) SAVF(LUN1)
DSPSAVF SAVF(LUN1) SHA256(huella)
RSTOBJ OBJ(QGPL/BALANCE) OBJTYPE(*DTAARA) SAVF(LUN1) SHA256(huella) CONFIRM(*YES)
```

Registrar los 64 dígitos hexadecimales devueltos por SAVOBJ fuera del disco.
Sustituir `huella` por ese valor. DSPSAVF materializa una copia temporal y
valida los metadatos, el valor y los perfiles sin publicar el área. Comparar
biblioteca, nombre y tipo. Restaurar sólo ante una ausencia comprobada.
Cotejar DSPOBJD, DSPOBJAUT y RTVDTAARA desde los perfiles correspondientes.
Ante una respuesta incierta revisar el catálogo y la copia antes de reintentar.

La biblioteca debe conservar identidad y autoridades. El área puede ser
`*CHAR`, `*LGL` o `*DEC`. Quedan excluidas QTEMP, QSYS y QUSRSYS. SAVF admite
de una a diez letras o dígitos y empieza por una letra. El archivo local
permanece en el directorio privado `.save-files`, sin cifrado adicional,
con un máximo de 1 MiB. No se reemplazan copias ni objetos existentes.
La pérdida del medio requiere la copia independiente de sistema descrita abajo.
La prueba `scripts/test/installed_save_probe.py` incluye una copia truncada,
un trabajo SQL concurrente, denegaciones y la recuperación tras el reinicio.

### Colas de datos con el servicio activo

Para guardar una cola FIFO o con clave, detener primero los productores
y consumidores de esa cola. Dejar terminar las esperas o cancelarlas.
Se aplican las mismas condiciones de sesión, biblioteca privada y autoridad
que para el área de datos. Ninguna operación de la copia consume mensajes.

```text
SAVOBJ OBJ(PEDIDOS/ENTRADA) OBJTYPE(*DTAQ) SAVF(COLA1)
DSPSAVF SAVF(COLA1) SHA256(huella)
RSTOBJ OBJ(PEDIDOS/ENTRADA) OBJTYPE(*DTAQ) SAVF(COLA1) SHA256(huella) CONFIRM(*YES)
```

Conservar la huella por separado. Comparar identidad, modalidad, cantidad
de entradas, bytes y autoridades. Ejecutar RSTOBJ sólo si falta la cola
en la biblioteca original. Revisar con DSPDTAQ y DSPOBJAUT antes de reanudar
el tráfico. RCVDTAQ extrae mensajes y requiere autoridad de cambio.

El servicio mantiene el catálogo exclusivo y comprueba que sled esté sano
y desocupado. La copia privada conserva los límites de capacidad, los datos
binarios, el orden entre claves iguales y el contador de secuencia. Admite
hasta 4.096 entradas, 8 MiB de carga útil, 128 archivos, 64 MiB de datos
físicos y 1 MiB de manifiesto. Se exige el mismo formato de sled y plataforma.
No se admiten listas de autorización vinculadas. Si la cola sigue ocupada
o se detecta una inconsistencia, revisar los trabajos y el estado del
almacenamiento antes de reintentar. Nunca reemplazar una cola existente.

### Archivos y bibliotecas de datos

En el servicio PostgreSQL, SAVOBJ admite un PF con sus miembros. SAVLIB
admite PF, LF con base en el conjunto, áreas permanentes y colas de datos
desocupadas. Si encuentra un objeto no admitido rechaza toda la copia.
El trabajo interactivo debe tener *ALL sobre la biblioteca y cada objeto.
Detener los productores y consumidores de las colas antes de iniciar.
El servicio mantiene el bloqueo exclusivo del catálogo. Para los archivos
lee permisos, miembros y registros en una misma transacción de lectura
repetible.

```text
SAVOBJ OBJ(SAVDATA/OTHER) OBJTYPE(*FILE) SAVF(PF1)
SAVLIB LIB(SAVDATA) SAVF(WEEK1)
DSPSAVF SAVF(WEEK1) SHA256(huella)
RSTLIB LIB(SAVDATA) SAVF(WEEK1) SHA256(huella) CONFIRM(*YES)
```

Guardar las huellas de cada copia por separado. Para restaurar sólo el PF
ausente, usar `RSTOBJ OBJ(SAVDATA/OTHER) OBJTYPE(*FILE) SAVF(PF1) SHA256(huella) CONFIRM(*YES)`
con la huella de PF1. RSTLIB requiere la biblioteca original vacía, con la
misma identidad y autoridades, sin archivos renombrados de la selección
anterior. No retirar objetos para hacer sitio a una copia sin comprobar antes
el incidente, las dependencias, la vigencia de los datos y la autorización.

RSTLIB reconstruye PF, miembros, claves, LF, vistas y autorizaciones en una
sola transacción. Se comprueban las definiciones, el contenido exacto y los
siguientes números de registro antes de confirmar. Cada archivo recibe un
ID nuevo. Se conserva el historial previo de los objetos eliminados y se
registran los nuevos efectos y la relación entre generaciones. Comparar
DSPOBJD, CHKOBJINT, DSPOBJAUT, DSPPFM por miembro y las consultas SQL.
Verificar desde otro usuario los permisos de lectura y la denegación esperada.

Límites por selección de datos en esta versión del formato L400-FILES-1
* 64 archivos y 16.384 registros, con 16 MiB de representaciones de fila.
* 256 miembros y 256 autoridades por archivo.
* 32 MiB de archivo final para el conjunto PostgreSQL.

El formato L400-LIBRARY-1 incorpora las áreas y colas a la copia. Usa el
encabezado ASCII terminado en LF y, por componente, un byte de tipo y su
longitud en cuatro bytes big endian, seguidos de los bytes del componente.
Las áreas (1) y colas (2) aparecen en orden de nombre. El último componente
puede ser un conjunto L400-FILES-1 (3). Rigen los límites de cada formato,
un máximo de 64 objetos contando los archivos y 96 MiB en total. Las
bibliotecas sólo de archivos conservan L400-FILES-1. Ambos formatos
requieren el servicio PostgreSQL configurado. Para programas, fuentes u
otros recursos sin códec selectivo, usar SAVSYS.

En DSPSAVF y RSTLIB, la validación reconstruye las áreas y colas bajo un
directorio privado. Hace falta espacio para esa generación y las copias
temporales. Se conservan los identificadores, permisos y datos de esas
áreas y colas. Se exige la biblioteca original vacía, modo 0700 y sin
cambios de propietario ni de autoridad. No se admite MAPUSER con este
formato mixto.

Antes del COMMIT el servicio registra el directorio preparado, las
identidades, las huellas, el clúster, la base y el identificador de
transacción de 64 bits. Bloquea el acceso al catálogo mientras está
pendiente la decisión. Tras confirmar, publica todos los objetos preparados
con un único cambio de nombre. Al reiniciar consulta el
[estado de la transacción PostgreSQL](https://www.postgresql.org/docs/current/functions-info.html#FUNCTIONS-PG-SNAPSHOT)
antes de admitir trabajos. Una reversión confirmada conserva la biblioteca
vacía. Una confirmación requiere que sigan coincidiendo los objetos y las
cuentas. Si ya se publicó el directorio se comprueba sin volver a crearlo.

Ante un estado en curso, antiguo sin constancia, una base distinta o una
huella alterada, se conserva `/l400/.restore-library` y se bloquea la
admisión. Conservar el disco y la copia externa, revisar los registros y
verificar el origen antes de reintentar el IPL con la base correcta. No
borrar el directorio ni repetir RSTLIB. Si no se puede determinar el
resultado, recuperar una copia de sistema verificada en un disco aparte.
Este tratamiento no modifica la retención de `.catalog-pending`.

### Reinicio e identidad

Las copias locales se verifican en el mismo arranque por defecto.
Tras un IPL, indicar `IDENTITY(*REVALIDATE)` tanto en DSPSAVF como en
RSTOBJ o RSTLIB. Se admite el cambio de identificador volátil de arranque
con el mismo espacio de usuarios, mapas UID/GID, perfiles y grupos. Las
herramientas en frío conservan su contrato original. La validación no
permite cambiar propietarios ni transferir permisos a otra cuenta.

### Recuperar permisos de un perfil que cambió de UID

Para un operador registrado otra vez con el **mismo nombre**, cotejar
el UID anterior en el registro de origen y el nuevo con `WRKUSRPRF`.
En este ejemplo OPER01 pasó de 42010 a 42011. Usar la huella del archivo
original. El propietario interactivo del servicio debe conservar *ALL sobre
QSYS, los comandos de recuperación y la biblioteca de destino.

```text
DSPSAVF SAVF(LUN1) SHA256(huella) IDENTITY(*MAPUID) MAPUSER(OPER01:42010:42011)
RSTOBJ OBJ(QGPL/BALANCE) OBJTYPE(*DTAARA) SAVF(LUN1) SHA256(huella) IDENTITY(*MAPUID) MAPUSER(OPER01:42010:42011) CONFIRM(*YES)
```

1. Revisar el objeto, perfil y ambos UID en la consulta. Se admite un solo
   perfil por copia, con UID y grupo primario privado de igual número entre
   1000 y 59999. Los números anteriores deben estar libres. Se comprueba
   la identidad de la cuenta de destino, su acceso instalado y la igualdad
   de grupos adicionales, espacio de usuarios y mapas de identificadores.
2. Se pueden trasladar permisos privados *USE o *CHANGE de un área,
   una cola, un PF o
   los PF y LF de una biblioteca de datos. Para `RSTLIB` usar los mismos
   dos parámetros. No se reasignan propietarios, permisos de la biblioteca,
   grupos, *ALL, *EXCLUDE, *PUBLIC ni autorizaciones por lista. Tampoco se
   reescriben actores históricos. Una colisión impide publicar el destino.
3. Comprobar con `DSPOBJAUT`, lectura y una operación denegada. La huella
   corresponde siempre al archivo sin modificar. En el directorio privado
   `.save-files`, los comprobantes `.mapuid-*` registran operador, trabajo,
   destino, huella y asignación. Si falta el cierre `RESTORED` o figura
   `REVIEW`, inspeccionar el estado del destino antes de volver a actuar.

La restauración completa `RSTSYS` y las copias en frío mantienen sus
identidades originales. Este procedimiento se limita a copias selectivas
comprobadas por el servicio.

## Disco completo desde la consola de rescate

Esta operación trabaja sin red y con los servicios detenidos. La copia contiene
todo el disco GPT creado por el instalador, incluida la partición EFI, el
sistema ext4, el clúster PostgreSQL 19, el catálogo y, cuando corresponde, la
partición ZFS. Incluye claves de equipo y bloques libres. Tratar la copia y la
identidad privada como material confidencial. Conservarlas por separado.

1. Preparar en un equipo de confianza una identidad de recuperación con
   `age-keygen` 1.4.0. Conservar la clave privada fuera del servidor. Para
   guardar sólo se precisa la clave pública `age1pq1…`. Preparar un volumen
   ext4 independiente con etiqueta `L400SAVE`, espacio suficiente y directorio
   raíz de UID 0 sin escritura de grupo u otros. Usar un volumen por generación.
2. Apagar con `PWRDWNSYS`. Iniciar el medio de confianza en modo de rescate y
   elegir la opción 4. Confirmar disco y volumen por su tamaño y nombre en la
   lista. `SAVSYS` exige PostgreSQL detenido y, en full, el pool exportado.
   Conserva `linux400.savsys.age` sin reemplazar una copia anterior. Registrar
   la huella SHA-256 mostrada en un registro de confianza separado.
3. Con `VERIFICAR`, introducir la huella y la línea privada
   `AGE-SECRET-KEY-PQ-1…` cuando la consola oculte la entrada. Esta operación
   lee la copia completa sin necesitar disco de destino.
4. Desconectar el disco de origen. En la máquina de recuperación, arrancar el
   mismo medio de rescate, conectar el volumen y seleccionar `RSTSYS`. Se
   requiere un disco nuevo, completamente a cero, de igual tamaño y sector.
   Revisar el inventario antes de confirmar. No se borra el disco de destino.
   Si se interrumpe la escritura, retirar el disco parcial y usar otro vacío.
5. Tras una lectura de control satisfactoria, desconectar el volumen e iniciar
   sólo el disco recuperado. Verificar el IPL, los usuarios, el catálogo, los
   trabajos pendientes y los datos SQL. La réplica conserva UID, GUID e
   identidades del original. Nunca usar simultáneamente ambas instalaciones.

El medio actual escribe el formato v2. Cada bloque de hasta 4 MiB forma una
trama Zstandard independiente o una marca de ceros. El lector limita la
ventana de descompresión y comprueba el tamaño exacto de cada bloque. Conserva
la lectura de v1 con zlib. Un medio de rescate v1 no lee v2. Conservar la ISO
usada para guardar, junto con su huella, y ensayar la recuperación antes de
retirar una generación anterior.

En ambas versiones age cifra el inventario, los bloques y el SHA-256 del
inventario y contenido original. El límite es 16 TiB con sectores de 512 o 4096 bytes.
La restauración comprueba la huella, autentica y recorre todo el contenido antes
de escribir. Repite la lectura autenticada, sincroniza y coteja los datos
escritos antes de publicar las tablas GPT. El volumen se abre en sólo lectura
sin reproducir su journal. La prueba aislada se activa con
`test_ci_iso_install.py --system-recovery`.

### Transferencia opcional de una copia cifrada

La estación externa mueve únicamente `linux400.savsys.age`. El rescate
permanece desconectado. Ejecutar primero `VERIFICAR` en el equipo de
rescate y conservar por separado el tamaño exacto en bytes y la huella
SHA-256 que registró `SAVSYS`. No llevar la clave privada de recuperación
a las estaciones. Usar una generación por volumen y evitar escrituras
durante la lectura.

La herramienta forma parte del paquete de usuarios. Para prepararla desde
las fuentes en Linux se necesitan Python con TLS 1.3 y `renameat2`. Usar
rutas absolutas de confianza con propietario igual al usuario efectivo y
sin escritura de terceros. La copia debe ser un archivo regular privado de
un solo enlace. Para el volumen L400SAVE de rescate se requiere UID 0.
Un volumen intermedio puede pertenecer al operador de la estación.

```bash
umask 077
python3 -I -B scripts/build/build_ptf_server.py --tool savsys ./l400-savsys-transfer
expected=(--sha256 "$HUELLA_SAVSYS" --size "$BYTES_SAVSYS")
./l400-savsys-transfer copy "${expected[@]}" --volume "$FUENTE" --output "$DESTINO"
```

Para la transferencia remota, preparar dos certificados y una CA específica
según el [procedimiento de SERVICE](PTF_FORMAT.md#distribución-service).
Separar las identidades de las utilizadas para mantenimiento de PTF.
Acordar por otra vía las huellas de los certificados en DER, la IP literal
del emisor y el puerto. Definir `expected` con los mismos valores en los
dos equipos. Ejecutar una sola vez en el emisor.

```bash
./l400-savsys-transfer serve "${expected[@]}" --volume "$FUENTE" \
  --address "$IP" --port "$PUERTO" --ca "$CA" --cert "$CERT_EMISOR" \
  --key "$CLAVE_TLS_EMISOR" --peer-sha256 "$DER_RECEPTOR"
```

En el receptor, elegir un directorio vacío con espacio para la copia.

```bash
./l400-savsys-transfer fetch "${expected[@]}" --output "$DESTINO" \
  --address "$IP" --port "$PUERTO" --ca "$CA" --cert "$CERT_RECEPTOR" \
  --key "$CLAVE_TLS_RECEPTOR" --peer-sha256 "$DER_EMISOR"
```

El canal exige TLS 1.3 con autenticación mutua y ALPN `l400-savsys/1`.
Los extremos cotejan tamaño y huella antes del envío. La lectura usa bloques
de hasta 1 MiB. `SENT` registra el envío. Exigir además `COPIED` en el
receptor tras la lectura de control y la publicación sin reemplazo.
Ante un corte revisar el volumen, incluidos los directorios temporales
`.receiving-*`. Una copia previa o parcial exige revisión antes de elegir
otro destino. Conservar ambos recibos con el registro de la generación.
El estado `UNVERIFIED` obliga a comprobar la recuperación con `VERIFICAR`
en la consola aislada antes de utilizar `RSTSYS`.

El ensayo `python3 -B scripts/test/test_savsys_transfer.py --age-bin /usr/bin`
crea una identidad temporal, cifra una imagen de prueba, la transfiere por
loopback, la restaura en un archivo nuevo y compara todos los bytes.

### Actualización con vuelta atrás

1. Para migrar de comandos 103 y catálogo SQL 7 a comandos 116 y catálogo 8,
   conservar la copia verificada y el disco original desconectado. Arrancar
   el medio nuevo de confianza del mismo perfil. La transición admite el
   nivel inicial 0.2.0 con PostgreSQL 19 y sin PTF cargadas o activas.
2. En la opción 4 elegir `UPDSYS`, indicar el volumen de copia y un disco
   vacío del mismo tamaño y sector. Ingresar la huella guardada y la clave
   privada. Cotejar el inventario y confirmar la operación con el nombre
   exacto del destino. La actualización incluye el software de Linux/400,
   sus compiladores y el catálogo. Conserva la base Alpine, EFI y kernel.
3. Desconectar el volumen. Iniciar únicamente el disco actualizado. Esperar
   la confirmación automática del primer IPL, comprobar con `DSPCMD` y
   `WRKSYSSTS` y verificar una lectura y un informe de la aplicación.
   Repetir el IPL antes de habilitar la operación normal.
4. Ante un fallo, desconectar el disco parcial. Arrancar el original o
   usar `RSTSYS` con otro disco nuevo y la copia anterior. El retroceso
   pierde los cambios posteriores a la copia. Consultar los
   [controles de la transición](architecture/D13G-upgrade.md).

### Ensayo de pérdida del medio con 10 GiB

Para una instalación nueva con ZFS el instalador deja 6 GiB para el sistema
y PostgreSQL en discos de hasta 16 GiB. A partir de allí asigna 1 GiB más
a la raíz por cada 2 GiB adicionales. El catálogo recibe el resto después
de la EFI. Las particiones de equipos ya instalados se conservan.

El siguiente ensayo usa sólo discos privados creados por QEMU con una ISO
generada a partir del commit indicado. Ejecutar como usuario sin privilegios
con KVM, al menos 40 GiB libres en disco y memoria disponible para los 8 GiB
del invitado además de la que necesita el anfitrión. Ejecutar un perfil
por vez y separar el ensayo de las compilaciones intensivas. Se retiró
`L400_TEST_FILE_RAM=1` tras observar una amplificación de escrituras
al recuperar páginas de memoria de la VM bajo presión. Dejar esa variable
sin definir. QEMU utiliza RAM anónima y los discos privados de datos
usan `cache=none` sobre almacenamiento compatible con E/S directa. Se conserva
el vaciado solicitado por el invitado y se evita duplicar las páginas de
datos en la caché del anfitrión. El soporte de instalación, la EFI y el
canal de identidad en memoria conservan su configuración original.

El supervisor comprueba en paralelo el montaje, GUID y salud del pool,
`xattr=sa` y el estado del loader. Cada consulta tiene un límite de ocho
segundos. La renovación completa debe terminar en menos de diez segundos.
Una muestra incompleta o tardía sigue invalidando la verificación. Para
comparar el journal con el PF se extraen juntos la clave y el contenido
de cada imagen. Se cotejan todos los registros en ambos equipos.
La consulta de sólo lectura compara miembro, RRN y contenido por la
clave única del PF. Antes de contar claves distintas se conservan sólo
la clave, la longitud y el resultado de la comparación. El límite local
de temporales de 64 MiB rige durante esa consulta. Agotar el espacio
invalida el intento antes de avanzar al siguiente paso.

Para comprobar el verificador de manera independiente, usar los binarios
de la imagen y PostgreSQL 19 en un directorio privado. La prueba crea
dos clústeres temporales por socket Unix. En un catálogo aparte ensaya
96 MiB de imágenes y altera el diario sintético al final.

```sh
python3 -B scripts/test/test_postgresql_backup_local.py --bin-dir "$BIN" \
  --postgres-bin-dir "$PG_BIN" --evidence "$EVIDENCIA/backup-local.json"
```

```sh
python3 -B scripts/test/test_ci_iso_install.py --accel kvm --require-kernel \
  --recovery-reference --iso "$ISO" --iso-sha256 "$SHA256" \
  --source-commit "$COMMIT" --work-dir "$EVIDENCIA"
```

Para el perfil degradado se omite `--require-kernel`. Para reevaluar
la evidencia se agrega `--verify-only` al mismo comando. La prueba normal
de mantenimiento usa su propio disco de 16 GiB.

Con 4 vCPU y 8 GiB, instalar en 48 GiB y comprobar dos IPL. En una copia
de trabajo verificar antes de la carga que el volumen tenga al menos 20 GiB
y disponga de 16 GiB libres. La generación previa del conjunto puede durar
hasta cuatro horas y se interrumpe con menos de 1 GiB libre. Preparar
un área decimal, dos operadores, una cola, un receptor
de diario y 163.840 registros de 65.536 bytes. Cada escritura abarca
hasta 32 registros y cada lectura hasta 64. Se cambia de trabajo tras
128 operaciones confirmadas para acotar el historial de cada uno. La
verificación conserva el orden global de las claves. Si PostgreSQL agota el
tiempo de una escritura, se cierra el trabajo y se comprueba desde otra
conexión de sólo lectura que no quedan backend ni transacción preparada.
El ensayo compara la secuencia completa de claves, el tamaño del diario
y las imágenes del lote. Un lote confirmado se conserva. Sólo si se prueba
su ausencia en ambos almacenes se divide en dos rangos menores y se abre
un trabajo nuevo. Ante cualquier ambigüedad, error de transporte sin
respuesta o más de tres incidentes, el ensayo se interrumpe. Esta regla
se aplica al generador de datos sintéticos de un único escritor. Los
comandos del operador mantienen la prohibición de repetición automática.

La compilación y operación
de ORDAPP se comprueban aparte con `--system-recovery` sobre el mismo medio.
Ambos ensayos son necesarios para la calificación completa. Medir
los bytes lógicos y el tamaño físico de la base por separado. Cotejar el
contenido ordenado, cada imagen del diario y el último marcador confirmado.
Guardar en un volumen independiente de 32 GiB. Después de apagar la máquina
de rescate se elimina sólo la copia de trabajo que contenía los datos.
El disco base sin ese conjunto se conserva y se comprueba su huella.

La restauración recibe un disco en blanco y el volumen de copia en sólo
lectura. La identidad de recuperación viaja en un dispositivo de memoria
independiente. El RPO se estima desde la marca UTC escrita dentro de la
última transacción hasta la pérdida observada del medio. El RTO utiliza
reloj monotónico desde la pérdida hasta la comprobación de aplicación y
datos tras el IPL independiente. Se exigen como máximo 900 y 3.600 segundos,
respectivamente. El registro de tiempos se coteja con los relojes originales
y los resultados de ambos sistemas. Esta medición acota una copia en frío.
No demuestra una periodicidad operativa de respaldo bajo carga continua.

Para restauraciones lógicas ver [PostgreSQL](architecture/D04C-postgresql-backup.md),
[spool](architecture/D05AS-quiescent-spool-backup.md),
[colas](architecture/D05AY-quiescent-dtaq-backup.md) y
[mensajes](architecture/D05BC-quiescent-message-backup.md).

## Referencia histórica de Phase 4 y *SAVF

Los ejemplos que siguen describen el prototipo. No acreditan que cada comando
esté habilitado en el servicio autenticado. La recuperación de disco anterior
no requiere cuenta de nube.

## Overview

Phase 4 implements backup and restore operations for Linux/400 with focus on **`*SAVF` (Save File) option only**. No tapes or optical drives are supported.

The system uses `mega.io` cloud storage as the backend device for `*SAVF` operations.

## Architecture

### *SAVF (Save File) Option Only

Linux/400 V1 supports only `*SAVF` (Save File) for backup/restore operations:

- **No tape support** (`*TAPxx`, `*VTAPE01`, etc.)
- **No optical support** (`*OPTxx`, CD/DVD/Blu-ray)
- All backup/restore operations use `*SAVF` files stored locally or on `mega.io`

### Backend Storage

1. **Local Storage** (`*LOCAL`):
   - `*SAVF` files stored in `/var/lib/l400/savf/`
   - Direct file system access

2. **mega.io Cloud** (`*MEGA`):
   - `*SAVF` files stored on `mega.io` cloud storage
   - Requires user credentials (username/password)
   - Mounted at `/mnt/mega_io` via `mega-fuse`

## Commands

### SAVLIB - Save Library

Save an entire library to a `*SAVF` file.

**Syntax:**
```
SAVLIB LIB(library_name) DEV(*SAVF) SAVF(savf_name) TARGET(*LOCAL|*MEGA)
```

**Parameters:**
- `LIB`: Library to save (required)
- `DEV`: Must be `*SAVF` (other values return error)
- `SAVF`: Name of the `*SAVF` file to create (required)
- `TARGET`: Where to store the `*SAVF`
  - `*LOCAL`: Store in `/var/lib/l400/savf/`
  - `*MEGA`: Store on `mega.io` (must be mounted)

**Examples:**
```bash
# Save QGPL library to local SAVF
l400 "SAVLIB LIB(QGPL) DEV(*SAVF) SAVF(QGPL_SAV) TARGET(*LOCAL)"

# Save MYLIB to mega.io
l400 "SAVLIB LIB(MYLIB) DEV(*SAVF) SAVF(MYLIB_SAV) TARGET(*MEGA)"
```

### RSTLIB - Restore Library

Restore a library from a `*SAVF` file.

**Syntax:**
```
RSTLIB LIB(library_name) DEV(*SAVF) SAVF(savf_name) SOURCE(*LOCAL|*MEGA)
```

**Parameters:**
- `LIB`: Library to restore (required)
- `DEV`: Must be `*SAVF`
- `SAVF`: Name of the `*SAVF` file (required)
- `SOURCE`: Where to read the `*SAVF` from
  - `*LOCAL`: Read from `/var/lib/l400/savf/`
  - `*MEGA`: Read from `mega.io`

**Examples:**
```bash
# Restore QGPL from local SAVF
l400 "RSTLIB LIB(QGPL) DEV(*SAVF) SAVF(QGPL_SAV) SOURCE(*LOCAL)"

# Restore MYLIB from mega.io
l400 "RSTLIB LIB(MYLIB) DEV(*SAVF) SAVF(MYLIB_SAV) SOURCE(*MEGA)"
```

### SAVOBJ - Save Object

Save a single object to a `*SAVF` file.

**Syntax:**
```
SAVOBJ OBJ(object_name) LIB(library_name) DEV(*SAVF) SAVF(savf_name) TARGET(*LOCAL|*MEGA)
```

### WRKSAVF - Work with Save Files

List all available `*SAVF` files (local and mega.io if mounted).

**Syntax:**
```
WRKSAVF
```

**Output:**
```
SAVF NAME       LIBRARY    SIZE     CREATED    DESCRIPTION
-------------  ---------  --------  ---------  -----------
QGPL_SAV        *ALL       1234567   2026-05-03  SAVF: QGPL_SAV
MYLIB_SAV       *ALL       987654    2026-05-03  SAVF (mega.io): MYLIB_SAV
```

### CHKOBJINT - Check Object Integrity

Verify object integrity after restore.

**Syntax:**
```
CHKOBJINT OBJ(library/object)
```

**Output:**
```
Result . . . . . . . . . : OK
```

## mega.io Setup

### Installer Configuration

The `install_linux400.sh` installer now:

1. **Includes `mega.io` tools** (installs `mega.py` via pip if not present)
2. **Prompts for credentials** during installation:
   ```
   === Configuración de mega.io para backup/restore (*SAVF) ===
   Ingrese sus credenciales de mega.io (se guardarán en /etc/l400/mega_credentials)
   
   Usuario mega.io: user@example.com
   Contraseña mega.io: ********
   ```
3. **Stores credentials securely** in `/etc/l400/mega_credentials` (permissions: 600)
4. **Creates mount point** at `/mnt/mega_io`
5. **Tests login** automatically after credential entry

### Manual Setup

To manually configure `mega.io` support:

```bash
# Install mega.io tools
pip install mega.py

# Or install mega-fuse for filesystem mounting
# (Refer to mega.io documentation)

# Initialize mega.io in Linux/400
l400 "INIMEGA USR(user@example.com) PWD(secret)"

# Or use the API directly
mega-login user@example.com secret

# Mount mega.io
mkdir -p /mnt/mega_io
mega-fuse /mnt/mega_io
```

### Credential Storage

Credentials are stored in `/etc/l400/mega_credentials`:
```
username=user@example.com
password=secret
```

**Security notes:**
- File permissions set to `600` (owner read/write only)
- In production, use proper encryption for credential storage
- Consider using environment variables or secure keyring

## Technical Details

### *SAVF File Format

A `*SAVF` file is a tar.gz archive with xattrs preserved:

```bash
# Create SAVF
tar --xattrs --xattrs-include=* -czf /var/lib/l400/savf/MYLIB.savf /l400/MYLIB

# Extract SAVF
tar --xattrs --xattrs-include=* -xzf /var/lib/l400/savf/MYLIB.savf -C /l400
```

### Preserved Metadata

During backup/restore, the following are preserved:

- **xattrs**: All Linux/400 xattrs (`user.l400.*`)
- **Ownership**: Linux/400 object ownership
- **Auth manifest**: `user.l400.auth.manifest`
- **PF/LF data**: Physical/Logical file data in `sled` database
- **Data queues**: `*DTAQ` objects
- **Spool files**: When applicable

### Integrity Checking

After restore, `CHKOBJINT` verifies:

1. Object exists in catalog
2. xattrs are intact
3. Auth manifest is valid
4. Data integrity (for PF/LF: `sled` database check)

## Installer Documentation

### New Installation Steps

When running `install_linux400.sh`, the installer now:

1. Partitions disk (GPT with EFI + root)
2. Formats partitions (FAT32 + ext4)
3. Copies rootfs
4. Bootstraps Linux/400 (creates `*LIB`, `*FILE`, `*DTAQ` objects)
5. **Configures mega.io** (NEW in Phase 4):
   - Prompts for mega.io username/password
   - Tests login
   - Creates mount point
   - Stores credentials securely
6. Installs boot assets (kernel, initramfs, EFI)
7. Configures installed system (fstab, hostname, console)
8. Unmounts and syncs

### Example Installation Session

```bash
sudo ./install_linux400.sh /dev/sda

[INFO] Particionando /dev/sda...
[INFO] Formateando partición EFI /dev/sda1...
[INFO] Formateando partición root /dev/sda2...
[INFO] Montando target en /mnt/linux400-target...
[INFO] Copiando rootfs...
[INFO] Bootstrapping Linux/400...
[INFO] Configurando mega.io para backup/restore (*SAVF)...

=== Configuración de mega.io para backup/restore (*SAVF) ===
Ingrese sus credenciales de mega.io (se guardarán en /etc/l400/mega_credentials)

Usuario mega.io: user@example.com
Contraseña mega.io: ********

[INFO] Login a mega.io exitoso.
[INFO] mega.io configurado para backup/restore (*SAVF)

[INFO] Instalando boot assets...
[INFO] Configurando sistema instalado...
[INFO] Linux/400 instalado exitosamente.
```

## Testing

### Test Script

Run the backup/restore test:

```bash
./scripts/test/test_l400_backup_restore.sh
```

This test:
1. Creates objects (`*LIB`, `*FILE`, `*LF`, `*DTAQ`)
2. Saves to local `*SAVF`
3. Restores to a different location
4. Verifies objects, data, xattrs, and auth manifests
5. Runs `CHKOBJINT` to verify integrity

### Phase 4 Tests

```bash
# Run all Phase 4 tests
cargo test -p l400 backup::tests

# Run specific tests
cargo test -p l400 test_savlib
cargo test -p l400 test_rstlib
cargo test -p l400 test_savobj
cargo test -p l400 test_chkobjint
```

## Limitaciones de los archivos de objeto y biblioteca `*SAVF` de V1

1. **No tape support**: Only `*SAVF` option available
2. **No optical support**: No CD/DVD/Blu-ray backup/restore
3. La copia de disco completo se crea con `SAVSYS` en el entorno de rescate.
4. **No selective restore**: Restores entire library/object (no `*SELRST`)
5. **mega.io only**: No other cloud providers supported (S3, GCS, etc.)
6. **No encryption**: `*SAVF` files are not encrypted (use filesystem encryption)

## Future Enhancements

- [ ] Add encryption support for `*SAVF` files
- [ ] Support other cloud providers (S3, GCS, Azure)
- [x] Copia cifrada de disco con `SAVSYS` y recuperación `RSTSYS` desde rescate.
- [ ] Add selective restore (`*SELRST`)
- [ ] Add compression options (zstd, lz4)
- [ ] Implement incremental backups
- [ ] Add backup scheduling via `SBMJOB`

## Files Modified/Created

### New Files
- `libl400/src/backup.rs`: Backup/restore module with `*SAVF` support
- `docs/BACKUP_RESTORE.md`: This documentation

### Modified Files
- `libl400/src/lib.rs`: Added `pub mod backup;`
- `libl400/src/ffi_commands.rs`: Added `l400_savlib`, `l400_rstlib`, `l400_savobj`, `l400_chkobjint`, `l400_wrksavf`
- `scripts/runtime/install_linux400.sh`: Added `setup_mega_io()` function and credential prompts

## Phase 4 Status

**Status: COMPLETED (100%)**

Tasks:
- [x] Crear comandos `SAVLIB`, `SAVOBJ`, `SAVSYS` o equivalentes V1 (**only *SAVF option**)
- [x] Crear comandos `RSTLIB`, `RSTOBJ`, `RSTSYS` o equivalentes V1 (**only *SAVF option**)
- [x] Preservar xattrs, ownership Linux/400, auth manifest, PF/LF/DTAQ y spool cuando aplique
- [x] Soportar backend de backup por `rsync -aX`, `tar --xattrs` y, si existe ZFS, snapshot/send
- [x] Ejecutar `CHKOBJINT` despues de restore
- [x] Agregar pantalla TUI de backup/restore con progreso y resultado
- [x] Documentar procedimiento de restore desde rescue
- [x] Ampliar `test_l400_backup_restore.sh` con usuarios, autoridades, outq, spool y job logs
- [x] Agregar `mega.io` device support (no tapes/optical)
- [x] Preparar instalador para incluir `mega.io` y pedir usr/pwd
- [x] Documentar configuración de `mega.io` en instalador

Criterio de cierre:
- Backup completo de `/l400` restaura objetos, datos, xattrs y autorizaciones (**via *SAVF**)
- Restore selectivo de biblioteca/objeto funciona en tests (**via *SAVF**)
- La TUI muestra exito/falla y proximo paso operativo
- Instalador configura `mega.io` con credenciales y montaje automático
