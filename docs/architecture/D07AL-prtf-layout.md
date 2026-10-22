# D07AL — DDS/PRTF: formatos e informe de texto aislado

Parcial de F07/R10/A07 del [plan original](../plan/implementation_plan.md).
`prtf_compiler` contiene la biblioteca Rust `l400-prtf`, sin dependencias externas.
Analiza una definición declarativa y genera páginas y totales en memoria. No
crea objetos, comandos CRTPRTF, procesos, jobs, historial ni spool; no integra
todavía C/CL/COBOL/RPG, el catálogo o el instalador. No acepta A07/G07 completos.

## Fuente DDS admitida

Referencias de IBM: [entradas posicionales](https://www.ibm.com/docs/en/i/7.5.0?topic=dpf-positional-entries-printer-files-positions-1-through-44),
[ubicación de campos](https://www.ibm.com/docs/en/i/7.4.0?topic=44-location-printer-files-positions-39-through)
y [PAGNBR](https://www.ibm.com/docs/en/i/7.4.0?topic=80-pagnbr-page-number-keyword-in-printer-files).
Son referencias de sintaxis; no se promete compatibilidad general de fuentes,
buffers binarios, ejecución WRITE ni dispositivos IBM. Las páginas 7.6 consultadas
devolvieron HTTP 403; no se reintentaron por otra vía. El alcance contractual es
la siguiente lista explícita, no toda la referencia.

Fuente ASCII de hasta 65536 bytes, líneas de hasta 132 columnas, LF o CRLF.
Las columnas 81–132 son una extensión de entrada Linux/400. Se admite numeración
decimal/espacios en 1–5; `A` en 6 y comentarios con `*` en 7. Se rechazan tabs,
controles y Unicode, también en comentarios. Nombres de 1–10 caracteres `A-Z`,
`0-9`, `_`, comenzando por letra; no hay conversión implícita de nombres.

| Entrada | Columnas / contrato |
| --- | --- |
| Formato | `R` en 17, nombre en 19–28; resto en blanco. Hasta 32 formatos distintos y no vacíos. |
| Campo | 17 en blanco, nombre en 19–28, longitud/precisión en 30–34, tipo en 35, decimales en 36–37, uso `O` o blanco en 38. Hasta 128 campos por formato. |
| Posición | Línea explícita en 39–41 y columna explícita en 42–44, ambas 1–255. Sin posición relativa ni implícita. |
| Carácter | Tipo `A`, longitud 1–255 y decimales en blanco. |
| Decimal | Tipo `S`, precisión 1–31 y escala explícita 0–precisión. Es un tipo lógico decimal, no una ABI zoned. |
| Constante | Sin nombre, longitud, tipo, decimales ni uso; literal entre apóstrofes desde 45. Un apóstrofe se duplica. No puede estar vacía. |
| Número de página | Campo sin nombre/tipo/longitud/decimales/uso con `PAGNBR` desde 45. Reserva cuatro columnas. |

Cada construcción ajena al subconjunto falla con línea, columna y causa. Se
rechazan indicadores/condicionamiento, referencias, continuaciones, keywords de
archivo/registro, SPACE/SKIP, edición EDTCDE/EDTWRD, tipos adicionales, AFP,
gráficos y atributos de impresora. No se ignoran sufijos desconocidos. Los campos
no pueden superponerse ni salir de la columna 255, considerando su ancho de texto.
El parser PF/LF existente no cambia.

## Modelo y plan de informe Linux/400

`parse(&str)` devuelve un `PrinterFile` validado e inspeccionable. El `ReportPlan`
selecciona formatos distintos de cabecera opcional, detalle obligatorio y total
opcional, tamaño de página y vínculos `SumBinding { source, target }`. Es una API
propia: los roles, las sumas y el apilado de bloques **no son keywords DDS IBM**.

`render(definition, plan, header_values, rows)` recibe mapas de strings. Los
campos deben coincidir exactamente: faltantes o extras fallan. Las coordenadas
de cada formato definen un bloque independiente; el plan coloca su origen en la
página. Repite la cabecera y apila bloques de detalle en orden de entrada, sin
partirlos. El bloque de total aparece una sola vez al final y puede ocupar una
página nueva, con cabecera repetida. No implementa el cursor de impresión,
overflow/indicadores ni posicionamiento de WRITE de IBM i.

Se validan todas las filas y sumas antes de producir el resultado. No se devuelve
una página parcial ante un error. Límites: 10000 filas, 256 páginas y 1048576
celdas de texto; páginas de 1–255 líneas/columnas. Un bloque que no cabe bajo la
cabecera se rechaza. El informe vacío produce una página y, si se declara, total
cero. No añade una página vacía al terminar justo en el límite.

Carácter: ASCII imprimible, alineado a izquierda, sin truncamiento. Decimal:
string canónico, punto fijo y escala exacta; sin `+`, exponentes, espacios,
ceros iniciales, redondeo ni cero negativo. Se admiten negativos. Se suman
coeficientes `i128` con control de overflow; fuente y destino deben ser decimales
de igual escala. El destino puede tener mayor precisión. El total final que no
cabe se rechaza; no se limita cada subtotal intermedio a la precisión del destino.

El renderizador de texto reserva signo y punto: `max(1, precisión-escala) + escala
+ (escala>0) + 1` columnas. Imprime punto decimal y signo sólo si es negativo,
alineado a derecha. Es una presentación Linux/400; no edición DDS implícita ni
representación packed/zoned. PAGNBR se muestra a derecha en cuatro columnas.

`Report` conserva páginas numeradas, filas y totales exactos. Cada página tiene
la altura declarada; sus líneas no conservan espacios finales. `Report::text()`
termina cada página con LF y separa páginas con FF seguido de LF. No entrega esos
bytes a ningún destino externo.

La integración [D11O](D11O-ordapp-memory-ui-report.md) comparte coeficientes
tipados mediante `Field::decimal_value` y `decimal_text`. Ambos usan la precisión
y escala del campo compilado; rechazan tipos no decimales y overflow. No añaden
un parser monetario ni redondeo en la aplicación.

## Ejemplo y verificación aislada

`prtf_compiler/examples/ordapp.dds` define HEADER, DETAIL y TOTAL. El ejemplo
`ordapp_preview` aporta diez filas sintéticas de 0.10, dos páginas y total 1.00.
No lee datos operativos de ORDAPP ni reutiliza stock/estado de ORDDEMO.

```sh
cargo test --manifest-path prtf_compiler/Cargo.toml --offline
cargo run --manifest-path prtf_compiler/Cargo.toml --offline --example ordapp_preview
```

La biblioteca tiene workspace propio para verificar únicamente este componente,
sin compilar o ejecutar el servicio ni los cinco archivos F09 pendientes. No se
altera el workspace/toolchain/dependencias del runtime. Falta integración futura
de fuentes catalogadas/CRTPRTF, productores multilenguaje y spool/retención/destino
real, así como aceptación instalada A07. Esta separación no resuelve ni reintenta
el ensayo de recuperación del historial detenido por el servicio.
