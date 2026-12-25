# ORDAPP: búsqueda, edición e informe en memoria

Recorrido funcional aislado que compone `l400-dspf` y `l400-prtf`. Las fuentes
`display.dds` y `report.dds` se analizan con los parsers reales; la aplicación
controla sesiones de formulario, valida sus datos y entrega el informe generado
por PRTF. Datos sintéticos, sin conexión al ORDAPP operativo.

```sh
cargo test --manifest-path examples/order_entry_memory/Cargo.toml --offline
cargo run --manifest-path examples/order_entry_memory/Cargo.toml --offline
```

Requiere el Rust fijado por el repositorio. El workspace es independiente y usa
sólo dos dependencias de rutas locales; no compila el runtime. La salida es un
volcado de texto reproducible, sin leer teclado ni controlar un terminal real.

## Qué hace el recorrido

1. Escribe `Same` en el formulario QUERY y envía sus datos validados.
2. Busca por nombre exacto en el catálogo sintético: siete artículos, con nombres
   duplicados e IDs distintos, en tres páginas de subfile. Otro artículo `Other`
   queda fuera del grupo. Los IDs se ordenan por ASCII sólo en esta fixture; no
   es una prueba de equivalencia con la colación de una LF PostgreSQL/IBM.
3. Selecciona filas por navegación y edita QTY. Rechaza `-1` en A4 antes de cerrar
   el formulario, conserva los otros borradores y permite corregirlo a `4`.
4. Continúa hasta A7 y genera un informe desde los cinco artículos con QTY positiva.
   QTY cero excluye una fila. No se ejecutan opciones sobre artículos o pedidos.
5. PRTF calcula los totales y entrega dos páginas. La aplicación comprueba que
   coincidan con los coeficientes exactos de la selección aceptada.

| ID | Precio | Cantidad | Importe |
| --- | ---: | ---: | ---: |
| A1 | 0.10 | 2 | 0.20 |
| A2 | 0.20 | 1 | 0.20 |
| A3 | 1.25 | 3 | 3.75 |
| A4 | 2.35 | 4 | 9.40 |
| A7 | 0.40 | 5 | 2.00 |
| Total | | 15 | 15.55 |

La pantalla es 27×132 para mostrar nombres completos de hasta 64 caracteres;
no se recortan nombres para forzarlos a 80 columnas. El subfile muestra tres
filas por página. El informe usa páginas de 6×132, cabecera repetida y bloques
completos, con totales una sola vez al final.

## Entradas y reglas acotadas

Hasta 4096 artículos sintéticos con IDs únicos `A-Z/0-9/_` de 1–10 caracteres,
nombre ASCII imprimible de 1–64 caracteres sin espacio final, precio canónico
no negativo DEC8:2 y estado activo. La búsqueda es exacta: no recorta espacios,
no ignora mayúsculas ni admite prefijos. Un grupo vacío se muestra como 0/0 y
puede producir un informe vacío con total 0.00; eso no constituye un pedido.

Se muestran también inactivos; sólo pueden quedar con QTY cero. Las cantidades
son enteros canónicos 0–2147483647. Se admiten hasta ocho filas positivas. Línea
y total NET respetan DEC18:2; un exceso se rechaza antes de aceptar el formulario.
No se redondea ni se usa coma flotante. El informe conserva el precio original
de cada artículo y las cantidades efectivamente aceptadas, incluidas otras páginas.

F12 desde la lista descarta cantidades y vuelve a QUERY con el nombre anterior.
Desde el informe inicia otra búsqueda; F3 sale del ejemplo. Son eventos del
modelo, sin señales ni operaciones sobre procesos. La API `App` también permite
dirigir el mismo flujo desde pruebas en proceso mediante `Event` y `Target`.

## Límites y siguiente componente

No hay clientes, reserva de existencias, creación/modificación persistente de
pedidos, revisión, transacciones, SQL/LF nativo, llamadas C/CL/COBOL/RPG, catálogo,
jobs, historial, spool, impresión física ni terminal vivo. No es un backend de
reemplazo ni migración de datos operativos. Es un parcial F07/F11/A04/A07.

Faltan CRTDSPF/CRTPRTF y catalogación, transporte de pantalla y enlaces de los
lenguajes con estos modelos. No están implementados por este ejemplo. Su futura
integración y calificación mediante el runtime alcanzaría el circuito de historial
F09 detenido; no se inicia ni se ensaya aquí. Ver [D11O](../../docs/architecture/D11O-ordapp-memory-ui-report.md).
