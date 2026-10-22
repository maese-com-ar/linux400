# D07AQ — Adaptación de teclas e imágenes DSPF a la TUI

Parcial F07/R01/R10 y D08 del plan original. Session ya tenía edición, foco,
paginación y validación; InputField de la TUI sirve para campos administrativos
fijos. Faltaba conducir los modelos DSPF por las teclas reales de la TUI y dibujar
sus imágenes en su buffer, sin crear una pantalla Rust distinta para cada DDS.
El nuevo crate aislado `dspf_tui/l400-dspf-tui` implementa ese límite de presentación.

## Entrada

`translate_key(KeyEvent)` devuelve `Result<Option<l400_dspf::Event>, AdapterError>`.
Reutiliza el módulo puro existente `os400-tui/src/keyboard.rs`, incluido por ruta
sin modificarlo. El crate de la TUI, su runtime y libl400 no se enlazan.

- ASCII imprimible y Shift+carácter conservan el carácter entregado por Crossterm.
- Backspace, Tab/Shift+Tab, Up/Down, PageUp/PageDown, Home/End, Enter y F1/F3/F12
  conducen los eventos existentes. Home/End son navegación de filas, conforme al
  modelo; edición sigue siendo append/backspace, sin inventar un cursor de texto.
- Los dos reportes de Shift+Tab (Tab+SHIFT y BackTab+SHIFT) son equivalentes.
- Release se ignora. Repeat permite texto/edición/navegación, pero no Enter ni
  acciones de función, evitando que una repetición involuntaria actúe sobre el
  siguiente formulario. Esto es tratamiento de entrada, no un contrato de jobs.
  Se aplica a KeyEventKind explícito; no infiere repeticiones que un backend
  entregue como Press.
- Modificadores no soportados y funciones fuera de F1/F3/F12 se rechazan. La
  normalización compartida convierte Shift+F1–F12 a F13–F24: no se reinterpretan
  como una acción de salida. Esc, Delete, Left/Right y Unicode/control no están
  soportados; no se convierten silenciosamente a otra orden.

El consumidor sigue enviando el evento a Session o al controlador de aplicación,
que mantiene `submit_with` y sus reglas de negocio. No hay un segundo editor,
validador numérico o dispatcher de comandos en el adaptador. Help, errores de
campo y resultados de aplicación siguen disponibles en sus APIs existentes.

## Presentación

`paint(&Frame, Rect, &mut Buffer, Palette)` usa los tipos reales ratatui-core que
reexporta Ratatui. Conserva las 24×80 o 27×132 celdas, espacios finales y límites
de campos; devuelve el cursor absoluto cero-based del buffer, o None al cerrar.
Las coordenadas DSPF son uno-based y se desplazan al origen del viewport.

Valida imagen ASCII completa, regiones/cursor, tamaño del viewport y su pertenencia
al buffer antes de modificarlo. Si no cabe el formulario entero, devuelve un error
con las dimensiones requeridas; no recorta contenido ni cambia parte del buffer.
Cada dibujo limpia el viewport completo, incluidos márgenes y estilos anteriores,
y conserva las celdas externas. Funciona también con origen de buffer no nulo.

Palette configura base, salida, entrada, fila seleccionada, foco y error. Se
aplican en ese orden; error tiene prioridad visual sobre foco/selección. La sesión
cerrada no solicita cursor ni muestra foco activo. Estos estilos no sustituyen la
editabilidad del modelo. El consumidor puede usar los estilos de su aplicación.

Uso dentro de un frontend Ratatui, una vez disponible su event loop:

```text
KeyEvent -> translate_key -> Session.event / App.event
App.frame / Session.render -> paint(viewport, frame.buffer_mut())
cursor devuelto -> Frame.set_cursor_position
```

El adaptador no llama a read/poll, no activa raw mode, no inicializa una terminal
o backend y no produce secuencias de control. No se registró un menú o PGM en el
servicio; la integración instalada del event loop es trabajo posterior.

## Verificación y reproducción

```sh
cargo test --manifest-path dspf_tui/Cargo.toml --offline
cargo clippy --manifest-path dspf_tui/Cargo.toml --offline --all-targets -- -D warnings
cargo fmt --manifest-path dspf_tui/Cargo.toml --check
cargo run --manifest-path dspf_tui/Cargo.toml --offline --example buffer_preview
```

Cloud, Rust 1.99.1: 14 pruebas nuevas y 2 del normalizador compartido PASS,
Clippy all-targets -D warnings, formato y ejemplo PASS. Prueban release/repeat,
modificadores, teclas no soportadas, viewport/cursor/estilos, repaint sin residuos
y rechazos sin dibujo parcial. La integración carga un manifiesto D07AP y conduce
su DSPF; otro recorrido usa ORDAPP real en memoria mediante KeyEvent y Buffer:
búsqueda de siete artículos, cambio de página, QTY=-1 rechazado, corrección,
cinco líneas con QTY=15/NET=15.55 y dos páginas PRTF, nueva búsqueda y salida.

El ejemplo muestra página 2/3, A4/A5/A6 y cursor absoluto (104,6) en viewport
desplazado. Los tres registros son los de los modelos, no resultados mockeados.
No se repitieron suites DSPF/PRTF/ORDAPP/bindings/manifiestos sin cambios; la
regresión relevante es el nuevo recorrido a través del adaptador. No se ejecutó
TTY real, TUI instalada, servicio, F09, CALL/c400c, spool, ARM64 o ISO/full.

## Dependencias y límites

Crossterm 0.29.0 y ratatui-core 0.1.2 coinciden con el lock raíz existente y se
verificaron como estables actuales mediante sus metadatos oficiales. Sólo se
seleccionan eventos y std; no un backend Ratatui. Las dependencias públicas se
obtuvieron mediante Cargo normal, sin reintentos, y las pruebas fueron offline.
No cambian herramientas/configuración del host ni el lock de otros componentes.

Fuentes primarias: [KeyEvent Crossterm](https://docs.rs/crossterm/0.29.0/crossterm/event/struct.KeyEvent.html),
[Buffer ratatui-core](https://docs.rs/ratatui-core/0.1.2/ratatui_core/buffer/struct.Buffer.html),
[arquitectura modular Ratatui](https://docs.rs/ratatui/0.30.2/ratatui/) y
[política de acceso de crates.io](https://crates.io/data-access).

## Pendientes

Independientes restantes: metadata persistible de referencias de formatos en
programas, y bindings de otros lenguajes según su subconjunto. Hay que contrastar
cada integración con sus componentes existentes antes de implementarla.

Faltan catalogación instalada/CRTDSPF/CRTPRTF, conexión del frontend a aplicaciones
catalogadas, CALL con job/historial, aplicación persistente y spool. El ensayo F09
de interrupción/recuperación del historial permanece detenido con sus cinco
archivos intactos; no se reintentó ni se reformuló. Ese bloqueo no explica por sí
solo los lenguajes pendientes, el event loop instalado o toda la aceptación ISO.
