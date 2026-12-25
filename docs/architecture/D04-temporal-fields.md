# D04 — Campos temporales

Estado: tipos DATE, TIME y TIMESTAMP disponibles en PF/LF del servicio PostgreSQL.

## Definición y representación

```text
CRTPF FILE(QGPL/EVENTOS) FIELDS(FECHA:DATE,HORA:TIME,INSTANTE:TIMESTAMP)
```

DDS admite `L`, `T` y `Z`, respectivamente, con longitud y decimales en blanco. DATFMT(`*ISO`) se admite en fechas y TIMFMT(`*ISO`) en horas; son opcionales. Otros formatos y separadores se rechazan. ALWNULL permite valores nulos. No se generan valores actuales de fecha u hora de forma implícita: los campos obligatorios requieren un valor al insertar.

| Tipo | Texto de la interfaz nativa | Dominio |
| --- | --- | --- |
| DATE | `AAAA-MM-DD` | 0001-01-01 a 9999-12-31. |
| TIME | `HH:MM:SS` | 00:00:00 a 23:59:59, sin fracciones. |
| TIMESTAMP | `AAAA-MM-DD HH:MM:SS.ffffff` | Años 0001 a 9999, con seis posiciones fraccionarias. |

La entrada nativa de TIMESTAMP permite omitir la fracción o indicar de una a seis posiciones; la salida siempre presenta seis. No se aceptan nombres relativos como `today`, infinitos, zonas horarias, formatos ambiguos, segundos intercalares ni fracciones que excedan la precisión. El motor valida el calendario, incluidos años bisiestos.

Estos formatos corresponden al protocolo de registros de Linux/400, no a una imagen binaria de un registro IBM. Los adaptadores de lenguajes deberán realizar las conversiones de sus representaciones externas. En particular, la hora de la interfaz utiliza dos puntos.

## Datos, claves y transacciones

Los valores se almacenan como tipos temporales del motor, sin conversión a coma flotante. TIME y TIMESTAMP no incluyen zona horaria. Las comparaciones de claves, límites de cursor y ordenamiento utilizan el valor tipado. DSPPFM y los cursores producen el texto nativo definido arriba, independientemente de DateStyle y TimeZone del job.

SQL conserva las reglas de PostgreSQL para literales, formatos de salida y redondeo: TIME tiene precisión cero y TIMESTAMP, seis. Las restricciones persistentes impiden guardar valores fuera de los dominios indicados, incluso mediante SQL. Los NULL conservan su significado; SQL y acceso por registros comparten datos y transacciones.

CPYOBJ conserva tipos y restricciones. CHKOBJINT verifica tipos, precisión y presencia de restricciones de rango validadas. El catálogo versión 6 identifica los nuevos tipos; las versiones 1 a 5 migran conservando las definiciones anteriores. No se admite volver a un runtime que desconozca esta versión.

## Verificación y pendientes

`test_runtime_database.py --dds` comprueba creación DDS y FIELDS, consulta SQL, fechas inválidas, límites, NULL, formato independiente de configuración, cursores, microsegundos, rollback, LF, copia e integridad. Las opciones `--catalog --authorities` añaden migraciones; el reinicio verifica persistencia. `test_dds_compiler.py` comprueba gramática y diagnósticos.

Continúan pendientes formatos externos adicionales, valores predeterminados DDS, campos con zona horaria y adaptación automática de registros de lenguajes.

Referencias: [tipos DDS de IBM i](https://www.ibm.com/docs/en/i/7.4.0?topic=44-data-type-physical-logical-files-position-35), [DATFMT](https://www.ibm.com/docs/en/i/7.5?topic=80-datfmt-date-format-keyword-physical-logical-files) y [tipos temporales de PostgreSQL](https://www.postgresql.org/docs/18/datatype-datetime.html).
