# D05F — Catálogo estático de mensajes


Actualización 2026-10-10: [D05I](D05I-utf8-message-variables.md) agrega variables UTF-8 explícitas, catálogo v2 y mensajes v4. El texto histórico de este contrato conserva su comportamiento literal cuando PARMS es cero.
Prototipo F05/R06, 2026-10-10. Complementa D05B; no acepta G05 ni
compatibilidad completa IBM. El servicio admite CRTMSGF MSGF(lib/name) TEXT,
ADDMSGD MSGF MSGID MSGTYPE MSG y DSPMSGD MSGF con MSGID opcional.

La creación exige *CHANGE en biblioteca y reserva un nombre libre, incluso
frente al catálogo PostgreSQL configurado. El objeto *MSGF tiene atributo MSGF,
ID estable, propietario del contexto autenticado y *PUBLIC *EXCLUDE; archivo
0600. La creación usa staging y Move del journal existente. Añadir exige *USE
en biblioteca y *CHANGE en objeto; consultar exige *USE en ambos. Las decisiones
se vuelven a tomar por petición, bajo el lock del catálogo; no se cachean grants.
Aliases simbólicos/hardlinks y tipo incorrecto se rechazan. Las actualizaciones
usan el journal de atributos, sin reemplazar el ID. Se conserva la política
existente de bloquear operaciones ante recuperación pendiente.

Payload version1 en user.l400.message_file: lista ordenada de definiciones
inmutables id/kind/text. MSGID tiene tres letras ASCII mayúsculas y cuatro
dígitos. Los únicos tipos son *INQ, *INFO y *DIAG; texto literal UTF-8 no vacío,
hasta1024 bytes; controles sólo newline/tab. Hasta16 definiciones y2000 bytes
JSON codificados, el límite que se alcance primero. Ambos límites se validan
antes de journal; no hay truncamiento, overwrite, evicción ni retry automático.
Duplicados, versión desconocida, campos desconocidos/duplicados, corrupción y
payload ausente fallan. DSPMSGD devuelve MSGID, MSGTYPE, TEXT; salida textual conserva la tabla y l400-session --structured
solicita tablas en el protocolo (independiente de --json); un ID ausente
falla, listado vacío es válido. Una definición duplicada falla aun si es idéntica.

Contrato compartido añade *MSGF al final de la lista, preservando índices.
Comparte el prefijo kernel *MSG con *MSGQ: no demuestra discriminación de tipos
por kernel ni full. Bootstrap publica automáticamente las tres *CMD desde
metadata35; no crea QCPFMSG ni cambia QSYSOPR o autoridades operativas.
WRKOBJ/DSPOBJD usan el inventario genérico y el tipo común. CHKOBJINT no
certifica el codec del payload: DSPMSGD/ADDMSGD lo validan antes de usarlo.
El save/restore existente con tar/xattrs debe preservar payload, ID, owner y
manifest de autoridad; no se certifica backup consistente ni restore completo
por estos tests. RNMOBJ/DLTOBJ/CPYOBJ siguen sin lifecycle habilitado para MSGF.

## Envío con procedencia durable

SNDPGMMSG admite una alternativa exclusiva: TOMSGQ y KEY más MSGF/MSGID;
MSG/MSGTYPE sólo pertenecen a la forma literal anterior. Mezcla, falta de un
campo, definición ausente o tipo/payload/ID corruptos fallan sin fallback ni
efecto nuevo. MSGF requiere USE en biblioteca y objeto; la cola conserva
OBJOPR+ADD. Una única identidad NSS actual y el mismo lock de catálogo sirven
para ambas decisiones, incluso en retry. No se confía en variables de entorno.

Se copia el tipo y texto de la definición al enviar. Schema3 del store de
mensajes conserva Source Inline o Definition(file_id,message_id). El ID del
catálogo es persistente hexadecimal32; no hay fallback dev/inode. Retry con la
misma cola/UID/key debe coincidir también en source/tipo/texto/perfil: no adopta
un catálogo reemplazado, aunque repita texto, ni convierte un literal en
mensaje de definición. Número, contexto original y reply se conservan tras
reinicio; autoridad del catálogo actual vuelve a validarse antes de devolver
un retry. History no se relee desde el catálogo mutable ni depende de que esté
presente para consultarla o responder por la cola autorizada.

Migración de schemas1/2 validados a3 mantiene números, secuencia, tipos, textos,
contextos y replies; sus sources son Inline, sin atribuir catálogo histórico.
Version3 exige source y kind explícitos; campos ausentes/null/duplicados,
fuentes malformadas y versiones desconocidas fallan. Decodificación final
estricta conserva deny_unknown_fields. No downgrade automático a2. Protocolo1
y tablas NUMBER/STATE y DSPMSG de7 columnas permanecen; procedencia se guarda
en el store privado. No se expone mediante una lectura local alternativa.

CL C reenvía la forma MSGF y opcional KEYVAR con el número devuelto; errores
CPF0006 no imprimen MSG como fallback. Backend LLVM la rechaza explícitamente.
Metadata36 describe ambas formas, sin defaults implícitos en servicio.

Pendientes del objetivo maestro: sustitución tipada, traducción, escape/MONMSG,
recepción/ACK, retención y lifecycle de definiciones. No se acepta G05/full ni
compatibilidad completa. Pruebas unitarias y sonda --msgf-send cubren migración,
persistencia/proveniencia, autoridad/revocación, retry/conflictos y CL real en
fixture descartable offline. Ver checkpoint para resultados exactos y límites.
