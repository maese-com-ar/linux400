# D05BF — Límite explícito por entrada de DTAQ

Incremento local del 20/10/2026 sobre `86cef3c2c0d1871f4e0504dbfb037a6ee9f68ed4`.
Implementa parte de recursos DTAQ del pendiente original R06/F05 y su validación
F11. [El plan original F05](../plan/implementation_plan.md), apartado de data
areas/DTAQ, exige completar espera/cancelación, límites y semántica ante caída
de emisor/receptor; este incremento satisface el límite por entrada persistente
y su validación, manteniendo explícitos los demás parciales. El baseline rechazaba `CRTDTAQ MAXLEN(4)` como parámetro desconocido; el
`MAXLEN` de recepción sólo limitaba la capacidad del receptor. No se declara
F05 completo ni se agrega alcance v2.

## Contrato de creación y almacenamiento

`CRTDTAQ DTAQ(QGPL/Q) MAXLEN(4)` crea una FIFO sled con capacidad de hasta cuatro
bytes por entrada. Se combina con `SEQ(*KEYED) KEYLEN(n)`; los bytes de la clave
no cuentan como payload. El rango explícito es 1..64512. Se valida el conjunto
de parámetros antes de crear el objeto. FIFO admite payload vacío; keyed mantiene
su regla previa de payload no vacío. Los constructores Rust previos mantienen
sus firmas y comportamiento; `crtdtaq_bounded` es la entrada explícita nueva.

El atributo opcional `user.l400.dtaq.maxlen` guarda el decimal canónico. Ausente
significa comportamiento legado; abrir, consultar, recibir o respaldar una cola
legada no añade el atributo ni migra datos. Los formatos FIFO1/keyed2 se conservan.
Un límite explícito requiere sled; no hay fallback a otro backend ni comando de
resize. La inmutabilidad es del contrato de API, no una afirmación de que el
propietario del filesystem no pueda editar xattrs fuera del producto. Cada handle
captura la definición al abrir y la revalida bajo el guard antes de operar; cambio,
borrado o corrupción rechazan ese handle sin reparación ni adopción implícita.
Una reapertura no acredita una migración revisada de cambios manuales.

El envío verifica el tamaño antes de `generate_id`, inserción y flush. Un rechazo
por tamaño es definitivo, sin entrada, avance del allocator ni poison. El lock
previo de envío/recepción conserva el orden entre productores. Vista y recepción
rechazan una entrada observada que viole el límite sin mostrarla ni consumirla.
`RCVDTAQ MAXLEN(n)` sigue siendo la capacidad del receptor, independiente de la
definición de la cola: un buffer menor conserva la cabeza, sin saltarla.

No se incorporan cuotas de número de entradas, bytes agregados, perfil/usuario,
espacio global o fairness. Esos límites de F05 siguen pendientes.

## Catálogo, autoridad, clientes y backup

Metadata de comandos 79 → 80 por el nuevo parámetro INT opcional, sin default.
La creación que especifica MAXLEN exige CMD CRTDTAQ vigente y *USE/NSS antes del
dispatch; las comprobaciones previas de biblioteca y objeto siguen separadas.
La creación legada y otras familias DTAQ mantienen su dispatch previo: no se
presenta esto como política CMD uniforme de todo el producto. Quince fixtures
nativos actualizan sólo la versión vigente esperada, conservando aserciones y
controles negativos. No se actualiza ningún catálogo o dataset real existente.

DSPDTAQ añade `MAX_ENTRY_LENGTH` al final del encabezado únicamente si la cola
tiene el atributo. Las columnas legadas no cambian. La TUI acepta ambas formas,
valida extensión completa/canónica y tamaños de filas, y muestra el límite en
80/132 columnas. Su rechazo de respuestas incoherentes sigue sin replay.
C/CL/COBOL usan el comando y la ABI de resultados ya existente; no se amplía la
ABI tipada general, el protocolo de mensajes ni la política 2.6.

El backup físico quiescente D05AY conserva el atributo dentro del catálogo de
manifest1 y valida tanto su representación como el tamaño de todas las entradas
de la copia privada. Verificación y restore rechazan metadata corrupta o un límite
menor que el payload, incluso con hash exterior recalculado. El restore es fresco,
en el mismo boot/dominio NSS/plataforma, conservando bytes/ID/allocator. Las colas
legadas siguen sin atributo. No se promete compatibilidad con validadores viejos,
backup coordinado, migración entre hosts o recuperación ante power-loss.

## Evidencia local

`evidence/dtaq-entry-limit-20261020/VALIDATION.json`, fuera del árbol Git y dentro
del checkpoint incremental, registra comandos, hashes, resultados y límites.

- PASS: 1169 tests Rust (siete nuevos), 90 Python, formato, build offline,
  Clippy estricto y terminal.
- PASS: 69 checks nativos nuevos, runtime real del UID actual, CLI/alias,
  C con canary/resultados cacheados, CL con MONMSG y proyección, GnuCOBOL,
  concurrencia, UTF8/binarios/vacío, permisos/OBJID/catálogo, corrupción,
  reinicio, vista TestBackend y backup/verificación/restore.
- PASS: 435 regresiones: FIFO recepción35/espera40, keyed43, proyección CL51,
  backup47, política fuente54, ciclo DTAARA79 y compilación86.
- PASS: RC local45.310s y hashes de22artefactos antes/después. Copia comprimida
 53518642bytes, SHA256 `7910ed468cfe226e111a508cf6510a5c593dcc1c23abf31bddbb02d4f8ced428`,
  extracción fresca de bytes/modos/SHA verificada. Restore independiente
  fullbase+delta/fsck/blobs/modos/SHA registrado en el cierre del incremento.
  No aceptación ISO instalada.

El primer build falló por omitir la variante EntryLength; se añadió el error
explícito sin mutación. Los primeros fixtures usaron un nombre incorrecto del
atributo de versión, DATA en vez de MSG y LENVAR INT en vez de DEC. El CALL COBOL
inicial terminó127 porque faltaba resolver libcob.so.4; el fixture compiló con
rpath a la biblioteca ya disponible en su sysroot privado. No se cambió loader,
seguridad ni entorno global del host. El runner de espera recibió inicialmente
un argumento no admitido: se reanudaron sólo las regresiones pendientes. Logs y
JSON de todos los intentos fallidos se conservan; no se suprimió ninguna aserción.

La limpieza previa autorizada de tres staging dirs recuperó169680896bytes;
comprimidos, historia, código, evidencia, otros checkouts y salidas congeladas se
preservaron. Se revalidó ausencia y SHA sin repetir borrados. Reservas mínimas:
256MiB workspace y512MiB tmp. El checkpoint conserva80archivos anteriores de
historia/76checkpoints y dependencias; los54commits históricos originales faltantes
siguen faltantes, sin recrear su identidad.

## Pendientes y restricciones

No ejecutado: ARM64 protegido CPYOBJ/RestrictSUIDSGID, root0/UID ajeno real,
BPF/LSM/ZFS/cgroups/full, PostgreSQL actual, ISO completa con autenticación/C/jobs/
PG/instalación/persistencia/reinicio, Oracle y LLVM opcional. Continúan recursos/
registro/políticas operacionales, mensajería/retención/writers, ABI/tipos, locks/
transacciones/quotas, backup coordinado/migración y demás F05–F13 originales.

GitHub/API/cuotas/fetch/push/PR/CI/auth permanecen suspendidos tras el GET PR17
HTTP401 anterior. Cuotas desconocidas; PATCH de descripción pendiente/no intentado.
Destino develop, último PR17 verificado draft; sin main/merge/force/tag/release/
deploy, credenciales nuevas, compra, instalación, contenedores, cambios de host o
Andrex. Desarrollo y respaldo de este incremento son exclusivamente locales.
