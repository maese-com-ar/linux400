# D13F — revisión completa del contenido PTF de staging

R14/F09–F13, 26/10/2026. El contrato existente D13A/B define manifest, destinos,
headers, modos e inventario SHA256. D13E mostraba archives íntegros y cantidades,
pero descartaba la información individual que necesita quien revisa un paquete.
Este bloque conecta esa información con dos consumidores reales; no define un
envelope firmado, instala un PTF ni cambia la barrera D13C.

## Recorrido cerrado

`l400_ptf_create::verify::verify` devuelve `payloads`: nombre, destino absoluto
completo, modo octal **observado en el header**, tamaño y SHA256 calculado de cada
payload. Se conserva el orden canónico. El modo no se deduce del default0644 del
parser de opciones: un header0000 sigue siendo0000. Cantidad y bytes totales
mantienen su API anterior, y el formato del archive no cambia.

La lista sólo sale del verificador después de comprobar todos los miembros,
inventario, terminación tar, CRC/EOF gzip y estabilidad del archivo. Un fallo
final no publica un prefijo de archivos aparentemente revisados. Se conservan
los límites y rechazos D13B, incluidos128 archivos,512MiB de payload y límites
comprimidos, nombres/rutas/tipos/links/header canónicos. No se extraen bytes ni se
abren destinos; la memoria adicional queda acotada por la metadata ya validada.

`ptf::inventory::inspect` transporta esos registros junto con el digest del archive
al reporte existente. `l400-ptf-create --verify-staging ARCHIVE` conserva su resumen
y agrega una fila por archivo con strings escapados, modo, bytes y SHA256. Ante
error no imprime ni resumen PASS ni filas parciales. Sólo se ejecutó esa rama
readonly del binario; no el writer ni su publicación mediante /proc.

En la consola PTF, **F4=Payloads** abre la observación del archive seleccionado:
identidad/ruta/digest, versión origen/destino, archivos y sus metadatos completos.
Up/Down, PageUp/PageDown, Home/End recorren el texto sin truncar destinos largos;
el ancho respeta celdas Unicode. F3/F12/Esc regresan a la lista. F5 usa la recarga
existente y descarta la observación anterior, también si la recarga falla. Un
archive rechazado muestra su motivo, sin inventario verificado de payloads.

La pantalla muestra UNSIGNED, firma UNVERIFIED y aplicación NOT_AUTHORIZED.
F6/F7/Enter continúan devolviendo indisponibilidad, incluso desde el visor; no
crean confirmaciones, procesos o llamadas a mantenimiento. No se deduce estado
instalado, usuario o identidad histórica de hashes o texto de logs.

## Qué acredita y qué no

Son metadatos observados de un staging canónico **sin firma**, ligados a los bytes
identificados por el digest del archive. El checksum de payload no autentica su
modo/destino, y el digest del archive tampoco acredita procedencia o permiso.
Revisar el reporte no crea una Approval, clave, trust root, firma o autorización.
La pantalla representa una observación retenida, no una garantía sobre cambios
posteriores del cache; no es un plan de aplicación ni un inventario instalado.

No cambian `apply_ptf`, `rollback_ptf`, `check_ptf`, AUTL, JRN, autoridades del host,
credenciales ni configuración de servicios. Las llamadas de regresión a D13C sólo
comprueban sus errores puros antes de efectos; no ejecutan mantenimiento.
La auditoría de historial PTF legado tampoco se interpreta como prueba de estado.

## Fixtures y ejecución

La fixture canónica propia tiene tres payloads: binario con modo0755, vacío con
modo0000 y un basename128/destino Unicode largo con modo0640. Se construye en las
pruebas con tar/flate2 ya existentes, sin writer ni extracción. Su copia hexadecimal
pequeña en `os400-tui/tests/fixtures` alimenta el inspector real y la consola;
no se simula la respuesta del verificador. La fixture no contiene código ejecutado.

El generador reproducible está en `ptf/inventory/tests.rs::content_archive`;
`L400_NATIVE_EVIDENCE_DIR` permite conservar su hexadecimal como evidencia de esa
prueba, sin publicación. La prueba CLI compara valores y hashes contra payloads
literales independientes, observa preservación de bytes/modos/mtime/ctime e inputs
ambiguos, y verifica que una corrupción tardía no devuelve contenido parcial.
El render TestBackend se prueba en80×24 y132×24, con scroll, cambio de tamaño,
ventana insuficiente, retorno y descarte por recarga/error. No se abre terminal.

```sh
cargo test --offline --locked -p l400 --lib ptf:: -- --test-threads=1
cargo test --offline --locked -p l400-ptf-create --lib
cargo test --offline --locked -p os400-tui --lib screens::ptf_maintenance \
  -- --test-threads=1
cargo build --offline --locked -p l400-ptf-create --bin l400-ptf-create
python3 scripts/test/test_ptf_content_review.py --binary RUTA/l400-ptf-create \
  --evidence RUTA_NUEVA/inspection.json
```

La aceptación de mantenimiento firmado sigue pendiente de envelope y confianza,
inventario instalado, dependencias/destinos/autoridad y aplicación/reversión
recuperables. No se configura confianza ni se elige esa política por este bloque.
F09 detenido, Worker/CALL/runtime instalado, motor/SDK Db2, ISO/full/ARM64/musl,
Oracle y cambios de seguridad permanecen fuera. No se consultan fuentes IBM403.

## Calificación del bloque

32 pruebas Rust únicas PASS:22 core PTF,5 del verificador/opciones compartidos y
5 de consola, con cinco casos nuevos.12 comprobaciones del inspector CLI real
PASS. Clippy `-D warnings` core/TUI lib+tests e inspector all-targets, y formato
sólo de archivos tocados PASS. No se repiten suites SQL/DDS/lenguajes sin cambios
ni se ejecutan los tests del writer. Se preservan reserva256MiB,30 piezas previas,
base/F09/.a.gz y checkouts ajenos; sólo un delta fuente nuevo con reconstrucción
independiente. Sin limpieza de cachés, merge, tags, deploy o Actions.
