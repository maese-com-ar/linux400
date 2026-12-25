# D07AN — Registros de programas DSPF/PRTF y binding C aislado

Parcial F07/R09/R10: adaptadores de registros y enlace de lenguajes. Usa los
formatos compilados reales de D07AL/D07AM; no añade un parser DDS ni llama al
runtime. La biblioteca `format_bindings/l400-format-bindings` ofrece codec Rust,
descriptores y tres funciones C con header versionado. No implementa CRTDSPF,
CRTPRTF, catalogación, CALL, EXFMT, spool, autoridad, persistencia o historial.

## Contrato de registro L400TXT1

Se compila un binding para tipo DSPF/PRTF y nombre de formato exacto. Sólo los
campos con nombre ocupan slots, en orden de declaración; constantes y PAGNBR se
generan en los renderizadores y no son datos de programa. Se comparte la
validación de tipos existente, sin float ni una segunda gramática decimal.

| Parte | Bytes |
| --- | --- |
| Versión | ASCII `L4T1`, cuatro bytes |
| Longitud del esquema | u16 little-endian |
| Esquema | ASCII canónico `L400TXT1\|tipo\|formato\|...`, sin terminador |
| Cada campo | u16 little-endian de longitud usada, luego `width` bytes de slot |

El esquema describe nombres, orden, tipos, precisión/escala, uso y offsets
relativos. Sus bytes completos deben coincidir; no se confía sólo en un hash.
Cambiar coordenadas de pantalla no cambia el registro; cambiar tipos, orden,
nombres, uso, formato o DSPF/PRTF sí. Esto es compatibilidad estructural de datos,
no identidad/autoridad de un objeto catalogado ni firma de confianza.

El tamaño del registro debe ser exactamente el compilado, máximo 65535 bytes.
Cada longitud usada debe caber; los bytes restantes del slot deben ser cero.
Los espacios finales contenidos en la longitud usada se conservan. Los caracteres
son ASCII imprimible; decimales son strings canónicos completos con escala exacta.
No es representación packed/zoned, buffer DDS IBM ni ABI ILE general.

`RecordBinding::encode/decode` convierte mapas completos y exactos. `encode_into`
comprueba capacidad y todos los datos antes de tocar el destino; no trunca ni
devuelve campos parciales. `initialize` prepara header/slots vacíos, no un
registro decimal válido: el programa debe completar sus campos antes de validar.

Uso O/I/B es metadata del formato; el programa puede producir valores de salida.
El codec no sustituye el control de edición de Session ni las reglas de negocio
de ORDAPP, como precios no negativos o QTY máximo INT. Valida tipos completos,
no borradores de edición. Por ejemplo, un entero negativo puede ser válido para
un campo S y ser rechazado después por la aplicación.

## Interfaz C

Header `format_bindings/include/l400_format_v1.h`; estática
`libl400_format_bindings.a`. Enteros de metadata u32 nativos; slots del registro
u16 little-endian. Descriptores C conservan nombre terminado en NUL, tipo, offset
del prefijo de longitud, ancho, precisión, escala y uso. Los buffers no son
propiedad de la biblioteca; todos los spans deben estar vivos, alineados según
su tipo y no superpuestos durante la llamada. Sólo se leen los spans entregados
por el llamador.

- `l400_format_v1_describe`: compila/describe; capacidad insuficiente actualiza
  conteo/tamaño requeridos sin modificar el array de descriptores.
- `l400_format_v1_init`: prepara un buffer. Capacidad insuficiente actualiza
  tamaño requerido sin modificar sus bytes.
- `l400_format_v1_validate`: verifica registro completo sin modificarlo;
  informa índice de campo inválido, o UINT32_MAX para header/esquema.

Códigos: 0 éxito, 1 argumento, 2 fuente, 3 formato inexistente, 4 capacidad,
5 registro inválido, 6 error interno. Los mensajes detallados están disponibles
en la API Rust. No hay handles persistentes, resultado global o reenvío de órdenes.
Cada llamada C compila los argumentos de fuente recibidos y permanece en memoria.

## Verificación y reproducción

```sh
cargo test --manifest-path format_bindings/Cargo.toml --offline
cargo rustc --manifest-path format_bindings/Cargo.toml --offline --lib -- --print=native-static-libs
```

`tests/native.c` es un consumidor C real, enlazado con la biblioteca anterior,
que lee las dos fuentes DDS sintéticas de `examples/order_entry_memory`. Compilar
con `cc -std=c11 -Wall -Wextra -Werror`, `-I format_bindings/include`, la biblioteca
estática y las bibliotecas nativas que informa rustc. Ejecutar con los argumentos
`examples/order_entry_memory/display.dds examples/order_entry_memory/report.dds`.
No se enlaza libl400 ni se inicia un servicio Linux/400. La calificación nativa
actual es Linux x86_64; ARM64/COBOL/CALL instalados no están calificados aquí.

Los tests Rust comprueban ida/vuelta exacta, espacios finales, orden/esquema,
decimales fuera de binary64, rechazo sin modificación del destino y uso de datos
decodificados por los renderizadores DSPF/PRTF reales. La prueba C comprueba ABI,
metadata, buffers, valores y rechazos. No hay señales, cortes de procesos,
ensayos de recuperación ni ejecución del F09 detenido.

## Continuidad del backlog

Independientes todavía: diseño/modelos de archivos compilados y catalogación,
adaptadores de transporte de pantalla y generación de declaraciones de lenguajes.
Requieren contratos explícitos y pruebas separables; no autorizan registrar
comandos en el servicio ni afirmar que un PGM catalogado ya los usa.

Dependientes del circuito detenido o de componentes faltantes: registro real de
CRTDSPF/CRTPRTF, CALL nativo con contexto de job/historial, ejecución integrada
de la aplicación, spool instalado, persistencia y aceptación G07/G11. Ninguno
se prueba ni se reformula como ensayo alternativo de F09 en este bloque.
