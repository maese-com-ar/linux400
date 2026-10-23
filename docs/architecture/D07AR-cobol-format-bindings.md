# D07AR — Binding COBOL de registros DSPF/PRTF

Parcial original F07/R09/R10: los registros L400TXT1 y headers C ya existían, pero
faltaba consumir/producir esos registros desde COBOL. El generador ahora entrega
copybooks free-format de layout, working-storage y procedimientos. Un caso
GnuCOBOL nativo transforma buffers reales y conduce los modelos DSPF/PRTF existentes.
No registra ni ejecuta programas en el servicio Linux/400.

## API y generación

`RecordBinding::cobol_bindings(prefix)` devuelve CobolSources:

- `record`: grupo 01 con esquema, longitud de cada slot en dos bytes PIC X y texto
  PIC X(width), sin padding o números nativos en la representación del registro.
  Puede incluirse en LINKAGE o WORKING-STORAGE.
- `storage`: constantes de tamaño/campos/offsets/tipo/precisión/escala/uso, esquema
  esperado exacto y scratch STATUS/LENGTH/VALUE, índice y octeto. Se incluye en
  WORKING-STORAGE; VALUE tiene al menos dos bytes para evitar refmods degenerados.
- `procedures`: párrafos INIT, CHECK y GET/SET por campo. El flujo principal debe
  retornar antes de este COPY, como muestra el ejemplo.

Prefix admite 1–20 caracteres A-Z/0-9/-, empieza por letra y rechaza guion final o
doble; usar un prefijo diferente por formato. En nombres DDS, `_` se codifica como
`-U`: LINE_ID produce LINE-UID; A_ produce A-U. Es inyectivo porque DDS excluye
guiones, y evita terminar párrafos con guion. La firma del registro conserva el
nombre DDS original. Se probó nativamente el prefijo máximo y nombres con guiones
bajos repetidos/finales; no se inventan identificadores reservados sin namespace.

El CLI conserva C11 por defecto y añade:

```sh
cargo run --manifest-path format_bindings/Cargo.toml --offline --bin l400-format-bindgen -- \
  --kind dspf --format ITEM --prefix ORD-ITEM --language cobol --part record \
  < examples/order_entry_memory/display.dds > /tmp/item_record.cpy
```

Repetir con `--part storage` y `--part procedures`. Se comprueban opciones/prefijo
antes de leer stdin; nombres y fuente siguen los límites anteriores. No cambia la
ABI C, el formato L400TXT1 ni los validadores lógicos existentes.

## Semántica de los helpers

INIT pone el registro a LOW-VALUES y copia el esquema esperado. Prepara slots,
no un decimal completo. CHECK comprueba el esquema completo; no es validación
lógica de todos los campos.

GET valida longitud, ASCII imprimible y relleno cero del slot antes de copiar a
VALUE. Devuelve LENGTH, conservando los espacios finales. SET toma LENGTH/VALUE,
comprueba esquema/capacidad/ASCII y sólo entonces cambia el slot, limpia su relleno
y escribe longitud u16 LE. Los bytes bajo/alto se representan explícitamente como
LEN-LO/LEN-HI, sin depender del endian de BINARY-LONG. Los helpers usan ORD/CHAR
con la colación ASCII nativa calificada.

STATUS 0 es éxito, 4 capacidad y 5 esquema/slot/texto inválido. Siempre comprobar
STATUS antes de usar LENGTH/VALUE. El scratch pertenece al prefijo y la siguiente
operación puede reemplazarlo. Los setters admiten borradores; la validación de
tipo/decimal completa sigue siendo la del SDK Rust/C. No hay una segunda gramática
NUMVAL dentro del binding ni inferencia de autoridad desde metadata Usage.

Los registros son texto versionado, no PIC numéricos packed/zoned ni ABI ILE
general. El programa de ejemplo usa COMP-3 exclusivamente para su cálculo local,
después de que el consumidor haya validado los registros completos mediante SDK.
Su interfaz nativa exige almacenamiento válido y del tamaño generado; no valida
punteros arbitrarios ni compatibilidad entre compiladores/plataformas.

## Caso completo y reproducible dentro de este subconjunto

[Runner y entorno](../../format_file/tests/cobol/README.md). `cobol_bridge prepare`
genera tres conjuntos de bindings (ITEM, DETAIL, EMPTY), sus manifiestos y dos
registros tipados. El consumidor C enlaza el SDK y libcob, inicializa la biblioteca
COBOL y llama a una función nativa de datos compilada desde transform.cob. El
COBOL usa PERFORM/GOBACK en memoria, sin sentencias CALL.

El programa incrementa QTY, calcula precio×cantidad mediante COMP-3, actualiza el
registro DSPF y produce DETAIL PRTF usando los helpers generados. Conserva NAME
con dos espacios finales. La segunda cantidad lleva el importe por encima de
2^53; el resultado se verifica como texto decimal exacto:

| Precio | QTY inicial/final | Importe |
| --- | --- | --- |
| 0.10 | 1 / 2 | 0.20 |
| 999999.99 | 9999999998 / 9999999999 | 9999999899000000.01 |

Los buffers vuelven al SDK, se decodifican y se comprueban contra los manifiestos
cargados. DSPF muestra dos páginas; PRTF genera dos páginas con QTYSUM=10000000001
y NETSUM=9999999899000000.21. Estos son casos del tipo DDS QTY(10,0), no aceptación
de la regla de negocio INT_MAX de ORDAPP ni aplicación persistente multiusuario.
La metadata persistible de referencias de *PGM no es prerequisito de este binding;
esa integración sigue pendiente y no se añade un registro artificial al servicio.

El driver C valida en el mismo proceso que COBOL y guarda los buffers del fixture
en el target privado. `cobol_bridge check` los lee para conducir los renderizadores;
este intercambio de prueba no implementa transporte o persistencia del producto.

## Evidencia Cloud, 23/10/2026

PASS: 11 pruebas Rust (7 nuevas y 4 regresiones CLI afectadas), Clippy all-targets
de bindings/file con -D warnings, formato, CLI/API idénticos y runner nativo.
GnuCOBOL 3.2 y C11 compilan con -Wall/-Wextra/-Werror; 46 controles C más controles
COBOL de tamaño/tipo/no modificación ante setter inválido y nombres límite.
Se verifican campo vacío, longitud alta u16, relleno/esquema inválido, sentinelas,
formato sin campos y espacios finales. Los modelos reciben los resultados reales.

La revisión corrigió la codificación de `_` final, terminadores COMPUTE explícitos
y referencias de un solo carácter que fallaban el gate -Werror. Se conserva el
primer fallo estricto y el cierre corregido. No se suprimieron esos avisos.

El toolchain privado preexistente se verificó por hash y versión; no se instaló
nada ni se ejecutaron binarios del runtime anterior. libcob emite un aviso libxml
2.12/2.9, conservado en el log; el caso numérico/de memoria pasó, XML no se califica.
Sin cambios en bibliotecas/configuración del host. GnuCOBOL3.2/glibc/x86_64 es el
único perfil nativo calificado aquí, no rootfs, ISO, ARM64 o ABI COBOL universal.

Fuentes primarias: [GnuCOBOL y versión estable](https://gnucobol.sourceforge.io/),
[guía del lenguaje](https://gnucobol.sourceforge.io/HTML/gnucobpg.html) y
[manual de compilación](https://gnucobol.sourceforge.io/doc/gnucobol.html).

## Continuidad

Restan los bindings/frontend RPG y SQL embebido según los requisitos originales,
metadata persistible de referencias de programa y las integraciones catalogadas.
Hay que revisar sus implementaciones existentes antes de escoger el siguiente caso.
No se ejecutaron terminal instalada, Linux/400 CALL, jobs, historial o spool.
El ensayo F09 detenido y sus cinco archivos permanecen intactos; no se reintenta
ni se reformula. Los faltantes de lenguajes y aceptación no se atribuyen todos a él.
