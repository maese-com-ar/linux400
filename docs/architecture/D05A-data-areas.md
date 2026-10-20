# D05A — Data areas autenticadas (subconjunto inicial)

Estado: parcial F05, sin aceptación G05. El servicio comparte namespace y autoridades D01/D02/D03 y el journal de filesystem existente. No cambia el alcance maestro.

Extensión 2026-10-18: [D05AH](D05AH-logical-data-areas.md) añade flags `*LGL`
0/1 con `LEN(1)` explícito y cambios de valor completo. El contrato y formato
`*CHAR` inicial documentados abajo se conservan; no se convierten datos existentes.

Extensión metadata59: [D05AK](D05AK-decimal-data-areas.md) incorpora `*DEC`
con precisión/escala explícitas y valor completo exacto. Las restricciones
numéricas del contrato inicial siguiente corresponden al subconjunto CHAR.

Extensión2026-10-19: [D05AM](D05AM-cl-decimal-receipt.md) permite CLVAR local
*DEC con precisión/escala idénticas y lectura completa, sin conversión implícita.
La sección de recuperación siguiente conserva el contrato CHAR inicial; la ABI
CL tipada general sigue pendiente.

Continuación20/10: [D05BE](D05BE-data-area-lifecycle.md) completa CPYOBJ y
CHKOBJINT para los tres formatos existentes. Copia privada con nuevo ID y payload
exacto, snapshot canónico/metadata/autoridad compartido y journal; no repair,
adopción ni migración. Resuelve el pendiente de copia/integridad indicado en la
base histórica inferior; backups coordinados y demás parciales siguen abiertos.

## Contrato implementado

`CRTDTAARA DTAARA(lib/name) TYPE(*CHAR) LEN(1..2000) VALUE(text) TEXT(text)` crea un objeto `*DTAARA` privado, propietario autenticado, PUBLIC EXCLUDE. TYPE y LEN son obligatorios; VALUE omitido inicializa espacios. El payload ocupa longitud fija en bytes, admite ASCII imprimible y preserva espacios finales. No se admite truncamiento, Unicode/control/NUL ni tipos numéricos: fallan explícitamente. Bibliotecas/QTEMP y resolución de nombres usan contexto del servicio; el cliente no suministra identidad. Una colisión con cualquier objeto o archivo PostgreSQL rechaza creación.

`CHGDTAARA DTAARA(lib/name) VALUE(text) POS(n) LEN(n)` cambia un rango en una operación durable. POS es uno-based, default 1; LEN omitido selecciona desde POS hasta el final. VALUE debe caber y se rellena con espacios hasta completar el rango. Rangos vacíos, overflow y parámetros desconocidos/duplicados fallan antes de modificar. No existe creación implícita ni resize.

`DSPDTAARA` y `RTVDTAARA` admiten DTAARA/POS/LEN con la misma selección. La respuesta estructurada contiene TYPE, LENGTH total, POS, LEN seleccionada y VALUE, sin borrar espacios. RTVDTAARA devuelve un resultado; integración CLVAR de caracteres se describe abajo, mientras la ABI tipada general sigue pendiente. La metadata de prompting describe sólo este contrato.

Creación requiere CHANGE de biblioteca. Lectura requiere USE de biblioteca y objeto; modificación requiere USE de biblioteca y CHANGE de objeto. Revocación se revalida en cada operación. Cambios requieren lock exclusivo del catálogo; lectores toman el lock compartido. Una operación bloqueada por otro uso devuelve CPF3202; no se reintenta automáticamente. El servicio propietario mantiene el lock de root y rechaza mutaciones con recuperación pendiente.

## Persistencia y límites

Un archivo vacío privado 0600 lleva metadata y `user.l400.data_area`: magic/version L4A1, longitud u16 big endian y bytes exactos. Se valida formato, longitud y bytes al leer; corrupción no se convierte en vacío ni se reemplaza con CHGDTAARA. El payload máximo de 2006 bytes limita el tamaño de xattr; fallos del filesystem son explícitos.

Creación publica desde staging con la identidad privada y valor inicial en un Move del journal. Modificación usa Attributes para payload/timestamp y recuperación existente, con fsync antes de confirmar. Lectura conserva contenido tras reinicio; no consume. QTEMP conserva el ciclo de vida del job. No se promete compare-and-swap de una secuencia leer/modificar, rollback conjunto con SQL, ni atomicidad de múltiples comandos: cada comando es una operación independiente. La recuperación del journal no reejecuta programas.

`*DTAARA` se añade al contrato compartido sin desplazar los índices existentes. Comparte el prefijo kernel `*DTA` con DTAQ; la validación completa del nombre/tipo corresponde al runtime. No se acredita nueva diferenciación kernel ni full desde pruebas dev.

Pendientes: tipos restantes/Unicode con semántica acordada, referencias CL/FFI tipadas, locks explícitos de aplicación, vistas dedicadas, copia/integridad/backups calificados, transacciones entre objetos/datos, mensajes inquiry y spool/writers. RNMOBJ preserva payload/identidad mediante Move del journal; DLTOBJ exige CONFIRM(*YES) y ALL de objeto. El lifecycle se verifica en unit tests y el borrado en la sonda PostgreSQL. Los otros comandos de catálogo requieren validación para este tipo; añadirlo no certifica todos esos recorridos. A06/G05 siguen abiertos.

## Recuperación en CL compilado (backend C)

`RTVDTAARA DTAARA(lib/name) POS(n) LEN(n) CLVAR(&DEST)` consume CLVAR en el
compilador y delega únicamente DTAARA/POS/LEN al servicio autenticado. DEST exige
una única declaración local `DCL VAR(&DEST) TYPE(*CHAR) LEN(1..2000)` literal;
no parámetros PGM, tipos numéricos, declaraciones ambiguas ni alias con inputs.
El compilador rechaza estos casos antes de emitir objeto. LEN literal de la
selección no puede superar la capacidad destino; rangos dinámicos se validan
por el servicio y por la ABI de resultados sin truncar. La recuperación completa
hasta2000 bytes conserva espacios finales y rellena con espacios el destino más
largo. El terminador C no forma parte de LEN. El destino se vacía antes de RPC;
autoridad/transporte/rango/capacidad inválidos no dejan valor parcial ni stale.
MONMSG puede tratar el CPF; no convierte la recuperación fallida en lectura.

CLVAR no es un parámetro remoto ni un permiso: sesiones de CL/C conservan
identidad y revalidación del servicio. Sin runtime no hay fallback local. La
consulta no consume ni altera el objeto. RTVDTAARA sin CLVAR mantiene su respuesta
estructurada. La capacidad declarada se aplica a destinos de esta integración;
no se certifica el resto de DCL/CHGVAR ni la ABI tipada general por este bloque.
LLVM rechaza esta integración explícitamente. Tipos restantes, locks de aplicación,
transacciones entre objetos/datos y aceptación integrada permanecen pendientes.
