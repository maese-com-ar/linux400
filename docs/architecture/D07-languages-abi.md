# D07 — Lenguajes y enlace con el runtime

Estado: integración inicial de COBOL mediante GnuCOBOL. D07 y G02 permanecen abiertos.

[D07I](D07I-cl-scalar-declarations.md) añade al backend C de CL capacidad
CHAR/UTF-8, DEC(p,s), INT(2/4/8), validación de asignaciones/entrada y símbolos.
No cambia el transporte textual ni la ABI pública; la referencia/salida,
estructuras y adapters de lenguajes continúan pendientes. Las descripciones de
los incrementos previos siguientes conservan su alcance histórico.

[D07J](D07J-cl-logical-conditions.md) añade grupos y *NOT/*AND/*OR al backend C,
con cortocircuito y CPF preservado. No implementa aritmética ni cambia la ABI.

[D07K](D07K-cl-exact-arithmetic.md) incorpora VALUE/VAL aritmético exacto en C,
con dominio acotado, precedencia, grupos/unarios y preservación de destino/CPF.
La ABI de referencia y los adapters generales continúan pendientes.

[D07B](D07B-cl-numeric-conditions.md) corrige la comparación numérica del
backend C de CL, sin cambiar la ABI de resultados o parámetros. La representación
numérica tipada general sigue pendiente.

[D07E](D07E-cl-assignment-bounds.md) comprueba capacidad antes de DCL/CHGVAR
y argumentos del backend C, conserva el destino ante overflow con CPF0006 y
permite autocopia. No amplía el tamaño de variables ni completa la ABI tipada.

[D07F](D07F-cl-parameter-binding.md) conserva argumentos suministrados durante
la inicialización DCL del backend C, distingue ausente de vacío y rechaza firmas
ambiguas. Sigue siendo transporte textual, sin coerción ni referencia general.

[D07G](D07G-cl-relational-validation.md) diagnostica operadores relacionales
desconocidos o dinámicos con CPF0006 y ubicación, antes de emitir artefactos.
Preserva comparaciones/aliases existentes, sin ampliar expresiones o ABI.

[D07H](D07H-cl-variable-targets.md) valida VAR de DCL/CHGVAR antes de artefactos;
el [inventario de continuidad](../plan/cl-abi-static-review-20261019.md) identifica
las decisiones y pruebas pendientes, sin confundirlas con implementaciones.

## Publicación C/400

[D07O](D07O-c400-output-publication.md) corrige pérdida de salida ante fallo del
linker nativo. `c400c --output` exige destino nuevo en modo directo y artifact-only;
compila en privado, completa metadata cuando corresponde y publica por hardlink
sin reemplazo. Un archivo/alias/directorio existente se conserva, también si
aparece durante compilación. El servicio CRTPGM conserva `REPLACE(*YES)` con
staging propio; la reconstrucción directa debe elegir otra ruta. Esta diferencia
de CLI evita sobrescritura implícita. Sin módulos ni ABI por referencia nueva.

[D07P](D07P-cl-output-publication.md) aplica staging privado y destino nuevo a
`clc`, incluyendo objeto/C generado. Conserva la validación situada antes de
rechazar destino existente y reutiliza AST preparado; la fachada de compilación
de objeto no cambia. `CRTCLPGM REPLACE(*YES)` sigue la publicación controlada del
servicio. CLI directo no deja objetos vecinos ni reemplaza implícitamente un PGM.

## Módulos C nativos

[D07Q](D07Q-native-c-modules.md) agrega `c400c --module` para ELF relocatable
`*MODULE/C`, no ejecutable, y `--link` repetido para enlace estático con un main C.
Las entradas se copian antes de compilar, con límites16MiB/cada una,8/64MiB
agregados, tipo nativo y fingerprints de bytes ordenados en manifiesto directo.
No importa autoridad de los archivos ni habilita CALL de módulos; el servicio
autenticado aún no ofrece CRTCMOD ni binding catalogado. Contrato comúnv2.6
incorpora el tipo al final del allowlist; kernel/ARM64 instalados no calificados.
Reemplazar o borrar el módulo original requiere reconstruir para cambiar el PGM.
Service programs, firmas de exports y ABI por referencia permanecen originales
pendientes; este subconjunto no cierra R08/R09 ni F07.

[D07R](D07R-catalog-c-modules.md) incorpora CRTCMOD al servicio y MODULE
opcional en CRTPGM con fuente C principal obligatoria. Captura *MODULE/C con
*USE actual, ID y checksum; enlaza copias privadas y revalida dependencias,
comando/NSS, biblioteca y generación destino antes de publicar por journal.
El manifiesto registra fuente principal aun sin includes y dependencias lógicas
ordenadas, sin rutas del worker. Módulos permanecen0600, no CALL. Reemplazo,
CPYOBJ/RNMOBJ/DLTOBJ, listados, callers CL/C/CLI y reinicio tienen evidencia.
Cambiar/revocar/borrar módulo no revoca copias ya enlazadas; reconstruir es
explícito. Metadata76 compartida, sin ABI C nueva; no binder sin fuente, módulos
CL/COBOL, SRVPGM/exports/firmas/byref/activation completos. Esos pendientes
permanecen en F07 original.

## Compilación COBOL

`cob400c` utiliza GnuCOBOL para generar un ejecutable nativo enlazado con `libl400.a`. Admite fuentes libres y fijas, copybooks y fuentes u objetos adicionales. Ejecuta el compilador con la identidad del usuario. Publica el resultado como `*PGM`, atributo `ELF`, con manifiesto de toolchain y checksum. El manifiesto identifica al constructor; no constituye una firma de confianza.

El resultado se construye en un directorio privado del filesystem de destino. Sólo se publica después de compilar y catalogar. Un error de compilación no deja un programa parcial; una ruta existente no se reemplaza.

```sh
cob400c --input cierre.cob --output CIERRE \
  --include /usr/include --link servicio.o
```

Requisitos: GnuCOBOL, compilador y enlazador C, biblioteca `libcob` compatible y runtime Linux/400. `COBC` permite seleccionar el compilador y `L400_LIB_PATH` la ubicación de `libl400.a`. `--source-format fixed` selecciona formato fijo; el predeterminado es libre. El empaquetado de estas dependencias para la distribución se completa en D09.

## Interfaz de comandos y resultados

La declaración C está en `libl400/include/l400_runtime.h`; el copybook de campos está en `libl400/include/l400-runtime.cpy`.

- `l400_command_buffer` recibe una orden CL en UTF-8 con longitud explícita. Acepta espacios finales, utiliza la gramática compartida y devuelve el código CPF numérico. No imprime el resultado.
- `l400_command_keywords` conserva la interfaz C por parámetros. Ambas funciones comparten una conexión persistente por proceso.
- `l400_result_field` obtiene un campo por índices de tabla, fila y columna, desde cero. Los decimales se entregan como texto exacto. NULL se distingue de una cadena vacía.
- `l400_result_message` obtiene el diagnóstico del comando. La lectura de resultados no cambia el CPF ni repite la operación.

Longitudes, índices y estados de esta interfaz son enteros nativos sin signo de 32 bits. COBOL utiliza `CALL STATIC`, `BY VALUE SIZE 4` para esos valores y `BY REFERENCE` para buffers y longitudes de salida. Los buffers contienen UTF-8 con relleno de espacios, sin terminador NUL. Las longitudes se expresan en bytes. La calificación actual corresponde a Linux x86_64.

Los lectores devuelven 0 para un valor, 1 para NULL, 2 para un resultado inexistente, 3 para capacidad insuficiente y 4 para un buffer inválido. Con estado 3 informan la capacidad requerida sin modificar el buffer. NULL y resultado inexistente dejan el buffer intacto e informan longitud cero. Cada hilo conserva su último resultado hasta ejecutar otro comando.

Los programas iniciados fuera del servicio abren una conexión propia. Los ejecutados mediante CALL reciben un canal heredado hacia el job del llamador. Las llamadas entre ejecutables CL/C/COBOL conservan QTEMP, cursores y transacción. Un fallo de transporte termina el contexto; no se reconecta ni se reenvía una escritura automáticamente. El contrato se describe en [Llamadas a programas](D07-program-calls.md).

## Datos y límites

Las operaciones integradas utilizan los PF/LF y SQL del servicio, con sus autoridades y control de transacciones. Los archivos secuenciales o indexados propios de GnuCOBOL no representan PF/LF Linux/400. El acceso mediante comandos no sustituye todavía el contrato COBOL de `SELECT`, `FD`, `READ`, `WRITE` ni SQL embebido.

La interfaz de [cursores de registros](D04-record-cursors.md) permite lectura secuencial, posicionamiento por clave y modificación con bloqueo desde la misma API de buffers. El programa COBOL de prueba utiliza CHAIN para leer un registro escrito por C en su QTEMP. El mapeo automático de las sentencias de archivo del lenguaje permanece pendiente.

Permanecen pendientes los adaptadores de registros y FILE STATUS, SQL embebido, DSPF/PRTF, parámetros por referencia, módulos y programas de servicio, depuración y listados IBM. [D07C](D07C-compiler-listings.md) conserva un listado Linux/400 acotado en spool y verifica recompilación CL; no cierra esos requisitos generales. La compilación desde PDM/SEU utiliza el servicio. RPG requiere su frontend y corpus de aceptación. No se considera cerrado R09 por compilar un programa COBOL.

Las definiciones iniciales PF/LF y su consulta de campos se describen en [DDS](D07-dds.md); la edición y compilación desde miembros, en [Fuentes](D07-source-members.md). No generan todavía declaraciones de archivo de los lenguajes.

## Verificación

`test_runtime_database.py --cobol` compila y ejecuta COBOL y C reales contra el servicio PostgreSQL. Comprueba un importe superior al rango entero exacto de un double, lectura de resultados, NULL, buffer insuficiente, commit, rollback por error, limpieza al terminar, formatos de fuente y fallos de compilación. Se ejecuta junto con `--clients --authorities --catalog` para conservar la regresión existente.

La elección de GnuCOBOL reutiliza su compilador y su interfaz de llamadas C documentada en el [manual oficial](https://gnucobol.sourceforge.io/doc/gnucobol.html). La integración de objetos, sesiones y autoridades corresponde a Linux/400.

[D07D](D07D-cataloged-compile-inputs.md) integra COPY de COBOL y headers C desde miembros SRC seleccionados, con fingerprints y límites explícitos. No resuelve módulos, dependencia incremental o ABI general.
