# D07 — Definiciones DDS de archivos

Estado: implementación inicial para PF/LF del servicio PostgreSQL. El contrato completo de DDS y G07 permanecen abiertos.

## Compilación

`l400-dds` lee una fuente UTF-8 local y envía su contenido al servicio autenticado. El servicio analiza nuevamente la definición, verifica las autoridades y publica el archivo y su fuente en una transacción. Un objeto existente no se reemplaza.

```sh
l400-dds --input saldos.dds --kind pf --file QGPL/SALDOS
l400-dds --input indice.dds --kind lf --file QGPL/INDICE
```

Se requiere `L400_RUNTIME_SOCKET` o `--socket`. La opción `--check` verifica la sintaxis y el tipo PF/LF sin conectarse; no comprueba bibliotecas, permisos ni dependencias. La creación también admite `CRTPF FILE(...) DDS('...')` y `CRTLF FILE(...) DDS('...')`. `DDS` es una extensión Linux/400 y no se combina con las declaraciones de campos, claves o archivo base de esos comandos.

## Formato admitido

Las posiciones de las especificaciones son fijas: `A` en columna 6; `R` o `K` en columna 17; nombre en 19–28; longitud en 30–34; tipo en 35; decimales en 36–37; palabras clave desde 45. Los comentarios llevan `*` en columna 7. Se admite numeración en 1–5. Las posiciones fijas utilizan ASCII; comentarios y textos admiten UTF-8. Los nombres contienen hasta diez letras, dígitos o guiones bajos y comienzan con una letra.

- Un formato de registro por archivo; hasta 256 campos.
- Campos `A`, de 1 a 32.766 caracteres. `P` y `S`, de 1 a 63 dígitos, con decimales explícitos entre cero y la precisión. Tipo en blanco: caracteres sin decimales; decimal cuando se declaran decimales.
- Campos `L`, `T` y `Z` para fecha, hora y timestamp, con longitud/decimales en blanco; DATFMT(*ISO) y TIMFMT(*ISO) en sus tipos correspondientes. Contrato en [Campos temporales](D04-temporal-fields.md).
- Claves simples o compuestas, con dirección independiente por campo; `DESCEND` a nivel de clave invierte el orden predeterminado ascendente. Los duplicados están permitidos salvo `UNIQUE` a nivel de archivo físico.
- `ALWNULL` a nivel de campo; `TEXT` a nivel de campo o registro. Se admiten continuaciones de palabras clave y comillas simples duplicadas dentro del texto.
- LF con `PFILE`, un PF base y claves explícitas. Hereda todos los campos del PF.

`P` y `S` se almacenan como decimales lógicos exactos del motor; no definen una representación binaria packed o zoned para la ABI. El orden, NULL y transacciones siguen [D04](D04-data-engine.md).

Las fuentes tienen un límite de 65.536 bytes y las líneas, de 1.024 bytes. Las construcciones no admitidas se rechazan con línea y columna; no se omiten silenciosamente.

## Consulta y conservación

`DSPFFD FILE(QGPL/SALDOS)` devuelve formato, orden de campos, tipo lógico, longitud, decimales, nulabilidad, posición de clave, descripción y dirección `ASC`/`DESC` en la columna `ORDER`; los campos ajenos a la clave dejan esa columna vacía. Requiere autoridad de uso; para LF también comprueba el acceso al PF base. Los archivos creados con `FIELDS` se describen mediante la misma interfaz, sin nombre de formato DDS.

El catálogo versión 6 reconoce tipos temporales y conserva la fuente y las direcciones de clave junto con la definición compilada. El arranque migra las versiones 1 a 5 de forma transaccional; se conserva el orden declarado; los catálogos anteriores a la versión 5 utilizan claves ascendentes. `CPYOBJ` conserva la fuente; `CHKOBJINT` detecta discrepancias entre fuente, tipo, campos, claves y dirección de los índices. El nombre `PFILE` guardado es procedencia de compilación: el enlace vigente se mantiene por identidad del objeto, incluso después de renombrarlo. `TEXT` del registro se conserva en la fuente; no reemplaza la descripción del objeto.

## Verificación y trabajo pendiente

`test_dds_compiler.py` verifica la gramática y sus límites sin servicio; forma parte del gate de userspace.

`test_runtime_database.py --dds` comprueba compilación real, decimales, NULL, claves únicas y de dirección mixta, límites de cursor, PF/LF, consulta de campos, copia, integridad, errores sin publicación y persistencia tras reinicio. Las opciones `--authorities --catalog` incorporan migraciones y comprobaciones entre UID distintos.

La [gestión de fuentes](D07-source-members.md) permite compilar miembros DDS desde PDM/SEU mediante la sesión del servicio. Permanecen pendientes múltiples formatos, selección/omisión, proyección de LF, referencias, tipos adicionales y DDS para DSPF/PRTF. La definición de archivos se basa en la [referencia DDS de IBM i](https://www.ibm.com/docs/en/i/7.6.0?topic=dds-physical-logical-files); el alcance operativo es el especificado en este documento.

`DESCEND` sigue la [definición de IBM i](https://www.ibm.com/docs/en/i/7.5.0?topic=d-descend). Linux/400 considera NULL mayor que los valores no nulos: queda al final de una clave ascendente y al principio de una descendente. SQL requiere `ORDER BY` explícito para garantizar el mismo recorrido; la vista por sí sola no impone orden.
