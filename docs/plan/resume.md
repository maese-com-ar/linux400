# Punto de reanudación

Revisión: 2026-10-03. Objetivo vigente: completar todo el plan, agrupar la implementación para reducir construcciones, ejecutar formato, Clippy y pruebas con cobertura, producir la ISO final y entregar documentación concisa.

## Estado conservado

El trabajo anterior permanece en el árbol local. Al retomar no había procesos de construcción ni pruebas de Linux/400 activos. No se descartaron modificaciones anteriores.

Último bloque: continuación de PDM/SEU y spool local. PDM permite elegir cada archivo SRC accesible; conserva la selección al actualizar y detiene opciones pendientes si desaparece un miembro. SEU confirma el descarte al recargar o regresar, conserva el salto de línea final y reinicia Undo tras guardar/recargar. Spool consulta primero los atributos persistidos, respeta el directorio prioritario de WRKSPLF y conserva selección por ruta. El visor recarga con F5 y pagina según la altura disponible. La ayuda describe la operación activa; las listas sin Opt muestran selección y cursor.

Por instrucción del usuario, se agruparon cambios y se recompilaron únicamente TUI y sus ejemplos en el target nativo. Runtime, biblioteca, compiladores y eBPF se reutilizaron. Las correcciones detectadas por pruebas, Clippy y revisión visual se validaron incrementalmente. No se generaron nuevos artefactos de cobertura instrumentada.

| Control actual | Resultado |
| --- | --- |
| Formato del workspace y Clippy de TUI | Aprobados. |
| Pruebas de TUI, en serie por uso de entorno compartido | 142 aprobadas: 133 unitarias y nueve de integración/captura. |
| Integración real | 155 verificaciones con runtime nativo preconstruido. |
| Capturas | PDM, SEU, confirmación y spool en 80×24/132×27. |

Evidencia actual: `output/validation/pdm-resume-summary.json`, logs `pdm-resume-*.log` y `pdm-resume-display/`. Las pruebas de spool de este bloque acreditan el backend local y la presentación; no acreditan spool autenticado, writers ni retención operacional. La cobertura histórica siguiente corresponde a la revisión anterior.

El bloque previo validó presentación clásica y teclado de consola: acceso sin credenciales precargadas, F4/F9, banco F13–F24 y navegación con estado. Se eliminaron parámetros de prompting inventados y comandos de historial de demostración.

| Control | Resultado |
| --- | --- |
| Formato y Clippy de TUI | Aprobados. |
| Pruebas de TUI | 126 aprobadas, incluidas capturas completas, campos y navegación. |
| Integración real | 155 verificaciones de clientes, catálogo y autoridades aprobadas. |
| Capturas | Acceso, MAIN 80/132 y prompting renderizados y revisados. |
| Cobertura de líneas de TUI | 57,9%; teclado 100%; acceso 83,8%; subfile 92,7%. |

Evidencia: `output/validation/classic-summary.json`, logs `classic-*.log`, capturas en `classic-display/`. La cobertura selecciona ejecutables actuales y perfiles nuevos; excluye fuentes de ejemplos y pruebas de integración. La creación de recursos para la prueba de apagado fue adelantada para eliminar una carrera con las consultas de cancelación.

El bloque previo conserva su evidencia en `program-calls-summary.json`: CALL CL/C/COBOL en un mismo job y overrides por job/nivel, incluidos retorno con error, QTEMP y transacciones. Registró 310 pruebas Rust, 445 verificaciones de integración y nueve scripts funcionales. La cobertura global histórica de 51,2% requiere recalificación con ejecutables de una misma revisión; no se utiliza para cerrar gates.

## Continuación

El plan completo permanece abierto. Continuar la generalización de opciones múltiples y ayuda específica en las otras listas; PDM/SEU y spool ya tienen los comportamientos parciales documentados en CONSOLE.md. Priorizar después el scheduler persistente y los servicios F05: colas/subsistemas efectivos, recuperación de jobs, mensajes con respuesta, data areas, spool autenticado y writers. Completar las brechas F06/F07: journal operacional, DDS, RPG, archivos COBOL, SQL embebido, módulos, pantallas/reportes y aplicación de aceptación. F08–F13 requieren operación integrada, respaldo, mantenimiento, instalación y calificación. Mantener el alcance funcional completo.

No se generó la ISO final. Su construcción corresponde después de completar y corregir las capacidades requeridas. El smoke de copia de archivos no acredita respaldo consistente del servicio PostgreSQL.

## Artefactos y reproducción

Los binarios nativos están en `target/debug`; los instrumentados históricos, en `target/llvm-cov-target/debug`. Este bloque validó los nativos; los instrumentados necesitan reconstrucción antes de medir fuentes modificadas.

Validación actual sin cobertura adicional:

```sh
cargo test -p os400-tui --no-fail-fast -- --test-threads=1
cargo clippy -p os400-tui --all-targets -- -D warnings
python3 scripts/test/test_runtime_database.py --bin-dir target/debug \
  --clients --authorities --catalog \
  --evidence output/validation/pdm-resume-runtime.json
target/debug/examples/classic_capture output/validation/pdm-resume-display
python3 scripts/test/render_tui_capture.py output/validation/pdm-resume-display
```

Reproducción de la cobertura histórica, sólo cuando corresponda recalificarla:

```sh
python3 scripts/test/test_runtime_toolchain.py \
  --bin-dir target/llvm-cov-target/debug \
  --toolchain-bin-dir target/debug \
  --profile-dir target/llvm-cov-target \
  --cobol-toolchain-root /tmp/linux400-cobol-toolchain/root
python3 scripts/test/report_tui_coverage.py \
  --test-log output/validation/classic-coverage-tests.log \
  --bin-dir target/llvm-cov-target/debug \
  --profile-dir output/validation/classic-profile-raw \
  --output output/validation/classic-coverage.json
```

La instalación GnuCOBOL indicada es temporal; si desaparece, utilizar una instalación equivalente o el compilador del host. PostgreSQL y las pruebas de identidad requieren Docker. No reconstruir artefactos sin cambios de fuente o una necesidad de validación identificada.
