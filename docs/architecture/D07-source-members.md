# D07 — Miembros de fuente y edición

Estado: fuentes y compilación DDS integradas con el servicio. R08 y G07 permanecen abiertos.

## Operación

```text
CRTSRCPF FILE(QGPL/QDDSSRC) TEXT('Definiciones de archivos')
ADDPFM FILE(QGPL/QDDSSRC) MBR(SALDOS) SRCTYPE(PF)
WRKMBRPDM FILE(QGPL/QDDSSRC)
CRTPF FILE(QGPL/SALDOS) SRCFILE(QGPL/QDDSSRC) SRCMBR(SALDOS)
```

Los archivos de fuentes se catalogan como `*FILE`, atributo `SRC`. Contienen miembros UTF-8 con tipo y descripción. Se conserva la estructura de directorios y miembros utilizada por las fuentes existentes. El tipo de un miembro antiguo, sin atributo específico, se obtiene de su extensión.

CRTSRCPF admite FILE y TEXT. ADDPFM, sobre un archivo SRC, admite FILE, MBR, SRCTYPE y TEXT. No reemplaza miembros existentes. La lectura requiere `*USE`; agregar, guardar o cambiar la descripción requiere `*CHANGE`; eliminar miembros requiere `*ALL`. El archivo nuevo pertenece al solicitante, con autoridad pública `*EXCLUDE`. QTEMP mantiene fuentes privadas por job.

PDM consulta las bibliotecas y archivos accesibles mediante el catálogo del servicio, incluido QTEMP; utiliza la sesión autenticada para listar y agregar miembros. SEU utiliza la misma sesión para leer y guardar. F14 selecciona CRTPF o CRTLF según el tipo PF/LF del miembro y compila su contenido mediante el servicio PostgreSQL. La compilación exige SRCFILE y SRCMBR, y rechaza combinaciones con definiciones inline. En CRTLF, SRCFILE sin SRCMBR conserva el uso anterior de archivo físico base.

Los comandos y atributos toman como referencia [CRTSRCPF](https://www.ibm.com/docs/en/i/7.4.0?topic=ssw_ibm_i_74%2Fcl%2Fcrtsrcpf.htm) y [ADDPFM](https://www.ibm.com/docs/en/i/7.4.0?topic=ssw_ibm_i_74%2Fcl%2Faddpfm.html). Los parámetros disponibles son los declarados aquí. [D07AD](D07AD-source-records.md) añade fechas UTC observadas y secuencias ordinales mediante metadata separada del UTF8; no reproduce el formato binario IBM. Los legados conservan fechas desconocidas y su copia explícita inicia tracking sin inventar historia. L400SRC conserva su primera tabla y añade resumen y spans de fechas. [D07AE](D07AE-seu-record-view.md) permite consultar esas fechas/secuencias con F20 desde SEU; edición de campos y numeración editable siguen parciales.

## Administración de miembros

| Comando | Comportamiento disponible |
| --- | --- |
| CPYSRCF | Copia un miembro exacto o `FROMMBR(*FIRST)` por orden léxico canónico entre archivos SRC. FROMFILE, FROMMBR y TOFILE son obligatorios; TOMBR admite un nombre o `*FROMMBR`. MBROPT permite `*REPLACE`, predeterminado, y `*ADD`. |
| CHGPFM | Cambia SRCTYPE y TEXT sin modificar el contenido. Admite `*SAME`, `SRCTYPE(*NONE)` y `TEXT(*BLANK)`. |
| RMVM | Elimina un miembro exacto y su contenido, conservando los demás miembros del archivo. |

[D07AG](D07AG-source-command-policy.md) exige definición QSYS vigente y `*USE` del objeto `*CMD` para CRTSRCPF, WRKMBRPDM, ADDPFM sobre SRC, CPYMBR, CPYSRCF, CHGMBRD, CHGPFM, DLTMBR y RMVM. La autoridad operativa declarada por el comando no sustituye los permisos sobre datos. L400SRC interno no tiene CMD y conserva sus controles de lectura/guardado. ADDPFM sobre PF/base de datos y otras familias de comandos mantienen sus rutas previas.

La copia exige `*USE` sobre el origen y `*CHANGE` sobre el destino. Un miembro nuevo recibe el tipo y texto del origen. En un destino existente se conservan por defecto; `SRCTYPE(*FROMMBR)` y `TEXT(*FROMMBR)` permiten copiarlos. El agregado conserva el límite de tamaño y separa las líneas cuando el destino no termina en salto de línea. Se rechaza copiar un miembro sobre sí mismo.

Los nombres y operaciones toman como referencia [CPYSRCF](https://www.ibm.com/docs/en/i/7.6.0?topic=c-copy-source-file), [cambio de atributos de miembros](https://www.ibm.com/docs/en/i/7.5.0?topic=files-changing-member-attributes) y [RMVM](https://www.ibm.com/docs/en/ssw_ibm_i_76/cl/rmvm.htm). El alcance actual se limita a fuentes SRC, miembros exactos y `FROMMBR(*FIRST)` de [D07AF](D07AF-source-first-member.md). El selector elige el menor nombre canónico en el orden léxico de PDM, no afirma orden físico de creación IBM; exige catálogo CPYSRCF vigente y autoridades existentes. No admite selecciones genéricas, `*ALL`, `*LAST`, impresión ni conversión de CCSID.

PDM ofrece 3=Copia, 4=Eliminación y 7=Tipo/texto. La eliminación exige confirmación en pantalla; F12 cancela. Las acciones comprueban la revisión mostrada antes de modificar el miembro. La copia desde PDM sólo crea un miembro nuevo.

Las extensiones `REVISION` y `TOREVISION` permiten comprobar las generaciones de origen y destino. `TOREVISION(*NEW)` exige un destino inexistente. Sin revisión, el comando opera sobre el miembro vigente bajo el bloqueo del servicio. Los comandos anteriores del proyecto se conservan como extensiones: CPYMBR copia sin reemplazo, CHGMBRD modifica la descripción y DLTMBR elimina con `CONFIRM(*YES)`.

## Guardado y recuperación

Cada lectura entrega una revisión del miembro. El guardado exige esa revisión; si otro editor modificó o sustituyó el miembro, se rechaza y conserva el buffer local. SEU no cierra ni compila cuando falla el guardado. F5 vuelve a cargar el contenido vigente.

El servicio prepara la nueva generación, sincroniza su contenido y registra la publicación en el journal de catálogo. Conserva la generación anterior hasta confirmar la nueva ubicación. El reinicio completa las publicaciones pendientes antes de admitir sesiones. Los cambios de fuente no participan en COMMIT o ROLLBACK de datos SQL.

`L400SRC` es la interfaz interna de lectura y escritura utilizada por SEU. No permite rutas arbitrarias ni creación implícita. Se rechazan enlaces simbólicos, enlaces físicos múltiples, archivos no regulares, NUL y miembros mayores de 65.536 bytes. El listado admite hasta 1.000 miembros; se rechazan resultados mayores. La coordinación protege a los clientes del servicio; no califica escritores externos ni el perfil kernel completo.

## Verificación y pendientes

La suite Rust verifica revisión obsoleta, sustitución del miembro, enlaces, límites, QTEMP y persistencia tras terminar el proceso del servicio. Las pruebas del journal ejercitan cada etapa de un guardado o una eliminación interrumpidos. La integración PostgreSQL prueba permisos entre UID, compilación PF/LF desde miembros y operación de PDM/SEU mediante las pantallas reales.

La compilación de CL, C y COBOL mediante el servicio se describe en [Compilación de fuentes](D07-source-compilation.md). D07AE integra la consulta de los registros en SEU. Permanecen parciales la edición de campos, numeración editable y migración in-place según D07AD/D07AE. También siguen pendientes selecciones y operaciones de miembros aún no admitidas, RPG, listados, referencias y depuración. Las rutas locales anteriores de PDM/SEU siguen disponibles para desarrollo sin servicio. La integración actual no completa el entorno de desarrollo del plan.
