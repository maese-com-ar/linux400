# D07AM — DSPF aislado: formatos, entradas y subfiles

Parcial original F07/R10/A04. La tabla `SubfileTable` de `os400-tui` ya ofrece
paginación y opciones sobre columnas definidas desde Rust. No analiza fuentes
DSPF ni ofrece un modelo de entrada por campos declarado por el programa. Este
componente cubre esa brecha, sin sustituir ni modificar la tabla administrativa.

`dspf_compiler/l400-dspf` es una biblioteca pura. Reutiliza el parser de posiciones,
tipos y validación decimal de `l400-prtf` mediante dependencia local. No añade
dependencias externas ni acceso a terminal, catálogo, jobs, historial o spool.

## Subconjunto de fuente

Perfil declarativo Linux/400 de columnas fijas compartidas con
[D07AL](D07AL-prtf-layout.md): formatos `R`, campos `A` y `S`, constantes entre
apóstrofes, coordenadas explícitas, nombres y límites de fuente idénticos. Para
campos con nombre, la columna 38 exige explícitamente `I`, `O` o `B`; no se
infiere un default. Los campos sin nombre son constantes de salida con uso en
blanco. No se aceptan PAGNBR, indicadores, keywords de pantalla, continuaciones,
referencias, SFL/SFLCTL/SFLPAG/SFLSIZ, CF/CA ni EXFMT. Error con línea, columna y
causa para construcciones no soportadas.

No se dispone de evidencia suficiente para certificar la semántica IBM de esos
keywords, defaults, buffers o teclas; no se inventa ni se reintenta el acceso
HTTP403 anterior. Los usos y eventos siguientes son el contrato de esta API,
no compatibilidad DDS IBM completa. Tampoco se implementa CRTDSPF ni se crean
objetos `*FILE`.

## Modelo de pantalla y subfile

`DisplayPlan` elige un formato principal, tamaño 24×80 o 27×132 y, opcionalmente,
un `SubfilePlan`: otro formato, primera línea, registros por página y capacidad.
Son datos de la API Linux/400, no keywords DDS implícitos. Las coordenadas de un
registro de subfile son locales a su bloque. Se colocan bloques completos en
el área declarada, sin partirlos ni superponer campos del formato principal.

Se valida tamaño, formatos distintos, ancho/alto y solapamientos antes de abrir
la sesión. Capacidad 1–4096 registros; página 1–capacidad, que debe caber completa.
Cada registro tiene ID estable y único de 1–10 caracteres `A-Z/0-9/_`; el orden
es el recibido, sin ordenar ni filtrar. No se truncan filas, campos o datos.
El formato principal y todos los registros juntos admiten hasta 65536 valores
con nombre; este límite lógico se revisa antes de copiar datos a la sesión.

Los mapas iniciales deben contener exactamente los campos con nombre. `O` es
salida no editable; `B` contiene salida inicial válida y permite edición; `I`
admite un borrador ASCII que puede estar incompleto, también para decimales.
El valor lógico y la precisión/escala se validan al enviar. No hay redondeo,
coerción numérica, ABI binaria ni padding CL implícito; se comparten las reglas
decimales exactas de D07AL. Campos carácter conservan espacios de entrada.

## Entrada, navegación y salida

`Session` conserva datos iniciales y borradores en memoria. El programa puede
enfocar o reemplazar un campo editable por `Target`, incluida una fila por ID.
Un campo de salida o destino inexistente devuelve error sin cambiar datos.

- Tab/BackTab recorren campos editables en orden de declaración: principal y
  después la fila seleccionada. Saltan los de salida y vuelven al inicio/final.
- Arriba/abajo, PageUp/PageDown y Home/End mueven la selección de filas, sin wrap.
  PageUp/Down desplazan por el tamaño de página y saturan en los extremos.
  Conservan ediciones por ID y el campo enfocado de la fila al cambiar selección.
  En un subfile vacío no eligen una fila; sin subfile devuelven un error claro.
- Replace sustituye el campo enfocado; Character agrega un ASCII imprimible al
  final; Backspace retira el último. Rechazar exceso de ancho conserva el borrador.
  No se implementan cursor de edición interna, insert/delete ni máscaras DDS.
- Enter valida todos los campos editables, incluso en páginas no visibles. Un
  error devuelve destinos/causas, enfoca el primero y muestra su página. No
  devuelve datos parciales. Si pasa, entrega `Submission` con datos completos y
  selección; cierra la sesión. No ejecuta opciones, búsquedas ni efectos externos.
- F1 devuelve ayuda del campo o navegación general. F3 sale y F12 cancela,
  descartando borradores y cerrando la sesión. Son eventos explícitos de la API;
  no indicadores CF/CA. Las otras teclas de función fallan sin efecto.
- Una sesión cerrada permite inspeccionar su imagen; rechaza eventos/ediciones
  posteriores. La salida válida tampoco modifica datos del llamador.

[D11O](D11O-ordapp-memory-ui-report.md) añade `Session::submit_with`: validación
de aplicación después de los tipos y antes de cerrar. Rechazos por campo mantienen
borradores editables y enfocan la primera fila afectada. Errores del validador o
de preparación del informe no cierran la sesión. El validador es puro y recibe
un candidato completo; no debe ejecutar efectos externos.

`Frame` contiene líneas de ancho/alto exactos, regiones con uso, foco, selección y
error, posición de cursor y número/cantidad de páginas. No emite escapes ANSI ni
lee teclado. Un subfile vacío informa página 0 de 0; no inventa una fila vacía.
La presentación alinea caracteres a izquierda y decimales a derecha con el ancho
de texto explícito de D07AL. Los atributos son metadata, no estilos de terminal.

## Ejemplo y calificación

`examples/ordapp.dds` define SEARCH e ITEM. El ejemplo aporta siete artículos
sintéticos, avanza a la página 2 de 2, edita A6/OPT y devuelve los datos al
programa. No consulta ni altera el ORDAPP operativo.

```sh
cargo test --manifest-path dspf_compiler/Cargo.toml --offline
cargo test --manifest-path prtf_compiler/Cargo.toml --offline
cargo run --manifest-path dspf_compiler/Cargo.toml --offline --example ordapp_preview
```

El workspace propio y las pruebas aisladas sólo compilan estos dos componentes.
Los cinco archivos F09 pendientes quedan separados y sin ejecutar. Pendientes:
semántica DDS adicional verificada, creación/catalogación, productores C/CL/COBOL/RPG,
transporte de pantalla/terminal, flujo ORDAPP vivo y aceptación multiusuario A04.
No se declara F07/G07 completo ni recuperación, instalación o perfil full probados.
