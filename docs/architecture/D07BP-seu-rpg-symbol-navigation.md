# D07BP — referencias simbólicas del buffer en SEU

## Requisito y decisión

R08/F07 del plan original pide PDM/SEU, referencias y diagnósticos navegables.
D07AC ofrece F7 para entradas capturadas de programas guardados; D07BO añadió
el índice léxico RPG puro y dejó su conexión a SEU pendiente. Este incremento
conecta esa capacidad existente, sin ampliar otro dialecto ni ejecutar fuente.
PDM ya abre SEU para editar/ver miembros; no se duplica esa navegación.

`source_tools` es un crate independiente: usa `Program::compile/compile_fixed`,
`cross_reference`, eventos Crossterm y `Widget`/`Buffer` Ratatui reales. No depende
de `l400`, no abre archivos/terminal, no ejecuta programas ni consulta un servicio.
SEU almacena el navegador modal, delega help/render/teclas y aplica sólo la
coordenada validada a su cursor. No modifica buffer, undo, indicador de cambios,
revisión guardada, compilación ni sesión. F7 conserva íntegro su circuito.

El workspace principal excluye explícitamente los seis crates independientes
alcanzados por la nueva dependencia de TUI para conservar sus raíces propias.
Cargo.lock incorpora sólo esos paquetes path y la dependencia de os400-tui;
ningún paquete de registro cambia de versión, checksum o dependencias. El lock
del componente resuelve las versiones Crossterm0.29/Ratatui-core0.1.2 ya
utilizadas y disponibles en la caché Cloud. No actualización de host o librerías.

## Uso y contrato

Desde un miembro RPGLE abierto en SEU por PDM2/5:

| Acción | Resultado |
| --- | --- |
| F21 / Shift+F9 | Abre una instantánea del buffer actual, incluidos cambios sin guardar; funciona en lectura. |
| 1 / 2 | Elige explícitamente RPG-FREE1 / RPG-COLUMN1. No formato por defecto ni inferencia por extensión. |
| Flechas, Home/End, PgUp/PgDn | Selecciona declaraciones y ocurrencias directas en orden de posición física. El tamaño de página sigue al viewport real. |
| Tab | Filtra por identidad léxica exacta del símbolo seleccionado o vuelve a todos, conservando la ocurrencia. No combina globales/locales homónimos. |
| Enter | Devuelve fila/columna cero-basadas a SEU después de comprobar buffer y frontera UTF-8. El listado muestra línea/columna uno-basadas. |
| F4 | Vuelve a la elección de formato, vaciando el listado anterior. |
| F3/F12/Esc | Cierra sólo el navegador; no guarda ni sale del editor. |

Las filas muestran definición/clase o Read/Write/ReadWrite/Call/argumento, símbolo
calificado por ámbito y coordenada. El detalle seleccionado muestra tipo/modo o
llamador/parámetro directo. Se incluyen ramas inalcanzables: no son trazas de
ejecución ni efectos transitivos. El informe no muestra valores de runtime.
La pantalla se recorta al viewport; requiere al menos40×10 para mostrar listado,
informa tamaños menores y conserva salida con F12. Las filas largas se recortan.

Se comprueba un total máximo de65536bytes incluyendo saltos antes de copiar el
buffer. Sólo tipo RPGLE; RPG histórico, SQLRPGLE, COBOL, CL u otros se rechazan.
SQL e I/O dentro del RPG puro también fallan con diagnóstico y sin filas
parciales, según el índice D07BO. No se intenta analizar sólo la parte aceptada.
Enter compara el contenido completo del buffer con la instantánea; si difiere,
vacía filas, explica el error y requiere cerrar/reabrir. No navega a posiciones
obsoletas aunque todavía quepan en la línea.

## Pruebas reproducibles y límites

```sh
cargo test --manifest-path source_tools/Cargo.toml --locked --offline
cargo clippy --manifest-path source_tools/Cargo.toml --locked --offline --all-targets -- -D warnings
cargo fmt --manifest-path source_tools/Cargo.toml --check
```

PASS20Rust:18tests nuevos y2del teclado real compartido. Se usan fuentes RPG
existentes, AST e índice reales, Widget y Frame/TestBackend sin dispositivo de
terminal. El ejemplo debug_values filtra N, selecciona ReferenceArgument5:15,
muestra COMPUTE/ARG y devuelve fila4/columna14. Se prueban todas sus posiciones,
shadowing, orden/páginas/clamps, formato equivocado y cambio explícito, columnas
físicas14/36, selección vacía, errores sin filas, snapshot cambiado/filas ausentes,
UTF-8/límite exacto/saltos, lectura sin mutación, cancelación, teclas release y
Shift+F9, recorte/tamaño/estilo y diagnóstico imprimible. Clippy -D warnings y
formato PASS. No cambios en frontend, sesión o backend: sus suites anteriores
no se repiten ni se suman al resultado de esta tanda.

Se revisaron hook SEU, compatibilidad Widget/Frame y manifiestos/locks; rustfmt
del archivo SEU PASS. **No se compiló ni ejecutó el binario TUI completo**, porque
su grafo incluye el servicio F09 excluido. La prueba de Frame es en proceso y
no acredita el recorrido PDM autenticado/SEU/terminal instalada. El hook se entrega
implementado con ese límite de calificación, sin simular un runtime.

Pendientes: esa integración instalada, debugger en SEU, referencias SQL/I/O,
multilenguaje/externas y programas/servicios instalados. No califica R08/F07
general, motor SQL, Db2, ARM64, ISO/full, permisos o SLS/TIMI. Db2 sigue objetivo
pendiente hasta cotejo de la cita posterior; PostgreSQL es soporte actual.
F09 y sus cinco archivos quedan intactos: no se ejecuta ni reproduce la operación
denegada, persistencia o recuperación equivalente. Todo en el mismo Cloud,
sin Andrex, backups nuevos, cambios al PR, merge, tags, Actions o despliegue.
