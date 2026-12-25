# Adaptadores DSPF para la TUI

`l400-dspf-tui` convierte teclas Crossterm ya decodificadas a los eventos DSPF
existentes y pinta imágenes DSPF completas en un Buffer Ratatui real. Conserva
el modelo de edición/validación y la aplicación que recibe los eventos.

```sh
cargo test --manifest-path dspf_tui/Cargo.toml --offline
cargo clippy --manifest-path dspf_tui/Cargo.toml --offline --all-targets -- -D warnings
cargo run --manifest-path dspf_tui/Cargo.toml --offline --example buffer_preview
```

El modo offline requiere las dependencias del lock ya disponibles. El ejemplo usa
ORDAPP sintético, navega a la página 2/3 y pinta A4/A5/A6 con cursor absoluto en
un buffer. No inicializa una terminal ni un backend, no lee teclado y no conecta
un servicio. Las pruebas recorren búsqueda, edición, rechazo y corrección de QTY,
informe con total 15.55 y salida, usando teclas y buffers reales en proceso.

Se reutiliza por ruta el módulo puro `os400-tui/src/keyboard.rs` sin modificarlo;
compilar desde el checkout completo. No se enlaza el crate os400-tui/libl400.

[Contrato de teclas, viewport y límites](../docs/architecture/D07AQ-dspf-tui-adapters.md).

[D07BQ](../docs/architecture/D07BQ-dspf-declared-function-keys.md) amplía el
adaptador a F1..F24/Shift+F1..F12 para las teclas CF/CA declaradas en el modelo.
La sesión valida si están habilitadas; releases y repeticiones no despachan
acciones. CF devuelve datos validados, CA respuesta sin datos. No cambia el
flujo fijo ORDAPP ni conecta un servicio o una terminal instalada.
