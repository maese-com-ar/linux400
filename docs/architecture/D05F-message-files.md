# D05F — Catálogo estático de mensajes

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

Pendientes del objetivo maestro: enviar desde definición con revalidación e
identidad/proveniencia durable, sustitución tipada, traducción, escape/MONMSG,
recepción/ACK, retención y lifecycle de definiciones. No se admite MSGF/MSGID
como nueva forma de SNDPGMMSG todavía: su transporte literal anterior se conserva.
Pruebas unitarias cubren límites/codec/rechazo sin mutación, autoridad y
revocación, colisión, recuperación, aliases y corrupción. La sonda nativa
--message-files usa sólo fixture descartable sin red, peers reales y reinicio.
