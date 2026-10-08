# D04 — Descripción y relaciones de archivos

Estado: consultas de PF/LF disponibles mediante el servicio PostgreSQL. La aceptación completa de administración de archivos permanece abierta.

## Consultas

```text
DSPFD FILE(QGPL/VENTAS)
DSPFD FILE(QGPL/VENTAS) TYPE(*MBRLIST)
DSPFD FILE(QGPL/VENTAS) TYPE(*ACCPTH *RCDFMT)
DSPDBR FILE(QGPL/VENTAS)
DSPDBR FILE(QGPL/VENTAS) MBR(OCTUBRE)
```

DSPFD admite un archivo exacto y las siguientes secciones. TYPE(`*ALL`), valor predeterminado, devuelve atributos, acceso, formato y detalle de miembros. Una lista explícita conserva el orden solicitado y rechaza repeticiones.

| TYPE | Información |
| --- | --- |
| `*ATR` | Identidad, tipo PF/LF, propietario, descripción, cantidad de campos y claves, acceso, unicidad declarada y PF base de un LF. |
| `*ACCPTH` | Campos clave en orden de significación, dirección y ubicación de NULL. Un acceso por llegada no tiene entradas de clave. |
| `*RCDFMT` | Nombre de formato DDS, cantidad de campos y texto del registro. Los archivos creados sin DDS presentan un nombre vacío. |
| `*MBRLIST` | Miembros en orden alfabético e identificación del miembro predeterminado. |
| `*MBR` | Lista de miembros, cantidad de registros y mayor RRN visible. Incluye miembros vacíos; los huecos por eliminación no se cuentan como registros. |

DSPDBR presenta los LF dependientes del archivo consultado. Las relaciones se mantienen por identidad de objeto y reflejan renombres. MBR(`*NONE`), valor predeterminado, consulta el archivo; un miembro exacto consulta su relación con los accesos lógicos. RCDFMT admite únicamente `*NONE`: Linux/400 todavía no mantiene relaciones de formatos compartidos. Un LF sin dependientes devuelve una lista vacía; su PF base se consulta mediante DSPFD.

Ambos comandos admiten OUTPUT(`*`) y devuelven texto o tablas estructuradas en la misma sesión. La búsqueda admite biblioteca explícita, `*LIBL` y `*CURLIB`. No aplican overrides de programa. La impresión, OUTFILE, archivos genéricos y otros tipos de objeto permanecen pendientes; se rechazan expresamente.

## Autoridad y consistencia

Se requiere autoridad de uso sobre el archivo y, para LF, sobre su PF base. DSPDBR omite dependientes sin autoridad de uso y objetos QTEMP de otros jobs, incluso cuando pertenecen al mismo UID. La consulta no concede acceso a los objetos relacionados.

Los atributos y dependencias proceden del catálogo confirmado. Los recuentos de miembros utilizan la conexión restringida del job: incluyen sus escrituras pendientes y respetan el aislamiento transaccional, como el acceso SQL y por registro. Cada consulta de recuentos utiliza una única sentencia. No se promete una instantánea conjunta entre el catálogo administrativo y una transacción de datos del usuario.

Las listas se limitan a 1.000 miembros o candidatos de dependencia; un exceso produce error, sin truncamiento silencioso. El resultado conserva el límite de 512 KiB de contenido. Las consultas no modifican datos, contadores ni metadatos y no sustituyen CHKOBJINT.

## Verificación

`test_runtime_database.py --catalog` comprueba atributos DDS, claves mixtas, formatos, miembros vacíos, huecos RRN, cambios pendientes, rollback, copias, renombres, aislamiento de QTEMP, límites y persistencia. `--authorities` añade autorización entre UID, dependientes ocultos, concesiones en vivo y revocación sobre el PF base.

Referencias: [DSPFD](https://www.ibm.com/docs/en/i/7.6.0?topic=ssw_ibm_i_76%2Fcl%2Fdspfd.html) y [DSPDBR](https://www.ibm.com/docs/en/i/7.6.0?topic=d-display-data-base-relations) de IBM i. El contrato operativo de Linux/400 es el especificado en este documento.
