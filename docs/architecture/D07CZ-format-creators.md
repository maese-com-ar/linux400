# D07CZ — creación y consumo catalogado de DSPF/PRTF

Bloque de F07/R10, 24/10/2026. Se reutilizan los parsers DDS, bindings
L400TXT1, manifiesto L400FMTFILE1, autoridades y publicación normal del catálogo.
No se introduce otro almacenamiento, formato de objeto o modelo de permisos.

## Flujo implementado

```text
CRTPRTF FILE(ORDAPP/REPORT) SRCFILE(ORDAPP/QDDSSRC) SRCMBR(REPORT) TEXT('Informe')
L400DSPPRT PRTF(ORDAPP/REPORT)
CRTDSPF FILE(ORDAPP/DISPLAY) SRCFILE(ORDAPP/QDDSSRC) SRCMBR(DISPLAY)
L400DSPDSP DSPF(ORDAPP/DISPLAY)
```

El origen es un miembro UTF-8 de un *FILE/SRC catalogado y autorizado, leído
por el mismo lector usado en compilación. FILE y SRCFILE exigen LIB/FILE
explícitos; destino QTEMP privado por job no soportado y rechazado. Nombres del modelo: 1–10 A–Z/0–9/_, empezando por letra. SRCMBR
se resuelve con el contrato existente de miembros. Se validan hasta 65536 bytes
DDS y 262144 bytes de manifiesto, sin truncamiento ni filtrado de palabras DDS.
Los parsers existentes deciden el subconjunto y rechazan lo no soportado;
no se promete DDS IBM completo, DDS condicionado o SFLCTL.

El creador conserva el bloqueo exclusivo del catálogo desde la revisión hasta
la publicación. Revalida NSS/identidad, *USE del *CMD vigente, guard si existe,
cancelación, ausencia de intención pendiente, biblioteca *LIB con *CHANGE y
Add. Exige *USE de biblioteca/archivo fuente. Consulta la sesión de datos del
caller si existe para rechazar colisiones PF/LF; sus errores se propagan.
Un nombre de destino ocupado se rechaza siempre, incluso por otro tipo.
No hay REPLACE, sobrescritura, selección de owner o ampliación de autoridades.

Sólo después de validar y compilar se publica el payload canónico como *FILE
con atributo PRTF/DSPF, ID nuevo, owner de la sesión y *PUBLIC *EXCLUDE, mediante
create_catalog_payload existente. No se llama recover ni se ensaya interrupción,
replay o recuperación. Se devuelve FILE/ATTRIBUTE/OBJID/SHA256 y referencia/hash
del contenido fuente usado. El cuerpo del objeto incluye la fuente compilada;
una edición posterior del miembro no altera ese objeto.

L400DSPDSP devuelve DSPF/OBJID/SHA256/MANIFEST con las mismas verificaciones de
biblioteca/objeto *USE + Read, tipo, atributo, nombre, inode, enlaces y manifiesto
canónico que L400DSPPRT. Los lectores rechazan un atributo incompatible con el
payload. El cliente usa CompiledFile::from_manifest antes de consumir el modelo.
La metadata CMD95 necesita el bootstrap normal revisado en roots instalados
anteriores; este bloque no activa ni instala nada.

## Criterio de cierre y límites

El circuito aislado cubre crear, consultar y consumir componentes reales:
PRTF → bindings → renderer con totales exactos → L400PRTF → spool consultable;
DSPF → manifiesto → binding de registro → sesión de pantalla/entrada en memoria.
Los productores C/COBOL/RPG del bloque D07CY ahora consumen un PRTF creado por
CRTPRTF en lugar de un payload colocado directamente por el fixture.

Esto no añade glue de programa instalado, WRITE/EXFMT general, ILE/ABI general,
Worker/CALL, terminal real, writer o impresión física. No prueba instalación,
ISO/ARM64, persistencia tras reinicio, recuperación, enforcement host ni motor
Db2. La publicación namespace normal usa su journal existente; no califica sus
fallos/recovery. F09 y sus cinco archivos permanecen fuera. Pools no se reabren;
SLS/TIMI y funcionalidades futuras diferidas no cambian de estado.

DDS se procesa como texto por parsers Rust; no utiliza XML/libxml. Cualquier
aviso libxml del GnuCOBOL existente pertenece a ese runtime de fixture y no es
una validación XML ni motivo para modificar bibliotecas del host.
