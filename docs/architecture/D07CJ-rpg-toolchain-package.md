# D07CJ: paquete y provisión RPG reproducibles

Base D07CI: `f0384c0331a66f54f8cf08d8cf26b0bacc170161`, 23/10/2026.
R08/R09/F07 y distribución R15: el productor ya podía ligarse y despacharse,
pero no tenía un paquete autocontenido de sus artefactos Rust, inventario o
provisión revisable. Se agrega [package_rpg_toolchain.py](../../scripts/build/package_rpg_toolchain.py)
sin descargas, dependencias Python externas ni activación de servicios.

## Construcción y verificación

`build` recibe paths explícitos de rpg400c, frontend/runtime rlibs y sus dos
directorios de dependencias, Rustc, SHA256 esperados para los cuatro artefactos,
commit de los fuentes y dos fixtures free/column. La salida debe ser nueva.
Comprueba los pins antes de crear la salida o ejecutar el compilador. Los
archivos se leen como regulares, acotados, no-setid, sin seguir symlink final y
comprobando estabilidad. Los nombres relativos no admiten traversal.

Layout L400_RPG_PACKAGE_V1:

```text
bin/rpg400c
lib/libl400_rpg_frontend.rlib
lib/libl400.rlib
deps/*.rlib, *.so
probes/free.rpgle, free.bindings, column.rpgle, column.bindings
manifest.json
```

Se conserva `lib*.rlib`, requisito real de Rustc: el primer enlace detectó el
error de renombrarlas frontend.rlib/runtime.rlib y se corrigió. No se adaptó el
runtime ni se agregaron shims. Una colisión de basename con bytes distintos es
error. Un mismo artefacto primario no se copia otra vez como dependencia; los
directorios son snapshots acotados de artefactos, no se promete un cierre mínimo.

Antes del manifest válido se ejecuta el productor real para capturar bindings y
ligar ambos perfiles contra las bibliotecas del propio paquete. Se comprueba el
header ELF final y arquitectura. **No se ejecuta ninguno de esos programas.**
Si falla Rustc no queda un manifest de éxito; se conservan sus diagnósticos en
el reporte aunque se retire el workspace descartable del ensayo de enlace.

El manifest canónico registra SHA256/tamaño/mode de cada payload, commit declarado
de fuentes, identidad Rustc y calificación de enlace. `verify` comprueba el set
exacto, sin archivos extra, symlinks ni cambios de hash/tamaño/mode. Por defecto
es sólo lectura y no ejecuta herramientas. `verify --check-link --rustc ABS_PATH`
revalida identidad y enlaces reales; sigue sin invocar los ELF resultantes.

Los hashes identifican bytes; **no son firma, autoridad ni attestation de build**.
El commit es declaración del constructor que debe cotejarse con sus recibos.
Aquí los artefactos Rust corresponden a D07CI y se verificó la caché conservada.
La identidad externa incluye SHA256 del ejecutable Rustc y su verbose/host; no
se empaquetan ni certifican todo su sysroot, linker, libc o SO. Esos prerrequisitos
deben estar disponibles y compatibles; las sondas sólo acreditan el host probado.

## Reproducibilidad y provisión

`archive` emite tar ordenado, archivos regulares, UID/GID0 y mtime0, sin paths
absolutos. Mismos artefactos/manifest producen mismos bytes pese a los mtimes.
No se promete que dos rebuilds completos de Cargo en otros paths produzcan
binarios idénticos. Las pruebas reales comparan dos streams hash sin guardar
dos archivos tar: se evita duplicar cientos de MiB.

`stage --package DIR --destination NEW_DIR --target TRIPLE` verifica destino
nativo exacto, copia a un árbol nuevo y vuelve a verificar. No fusiona o reemplaza
instalaciones. La prueba modifica una dependencia de la copia y comprueba que el
original sigue íntegro: no hay hardlinks mutables compartidos con la caché.

`candidate --package DIR --prefix /opt/l400/rpg --rustc-path /usr/bin/rustc
--output NEW_JSON` produce **sólo** el fragmento `rpg` del esquema D07CI. No lo
fusiona con live-demo-toolchain.json ni arranca daemon, bootstrap o QSYS. Reportes,
archivos tar y fragmentos deben quedar fuera del paquete; no se pisan reportes
anteriores. La política `trusted` y autoridades del servicio siguen vigentes al
activar; un paquete válido en /tmp no certifica una ruta administrativa válida.

[build_userspace.sh](../../scripts/build/build_userspace.sh) acepta opcionalmente
RPG_TOOLCHAIN_PACKAGE y RPG_RUSTC_PATH explícito, para preparar userspace/rpg y
un candidato. Sin esas variables no cambia la provisión existente. Los aliases
de comando incluyen CRTRPGPGM usando el mismo l400cmd autenticado.
[build_alpine_base.sh](../../scripts/build/build_alpine_base.sh) sólo admite
paquetes nativos musl del ARCH de imagen antes de copiarlos al rootfs de staging;
no activa su candidato. No se añaden descargas o instalación de Rustc/sysroot.

## Evidencia local y límites

PASS: **28 pruebas Python** (11 paquete,10 inputs Alpine,7 contrato toolchain),
sintaxis shell/Python y **11 comprobaciones reales** del harness nativo.
Paquete x86_64-unknown-linux-gnu,163 payloads. Dos streams tar de327014400 bytes:
SHA256 `cdb73ae5469f5b83443f5513fd94437363c7e79a9f21540f110360636bc60f4c`.
Cinco programas ligados e inspeccionados, ninguno ejecutado. El candidato pasó
por serde/descriptor/argv reales de Root y el productor del árbol provisionado.
Los tests unitarios con bytes sintéticos prueban barreras, no enlaces nativos.

La verificación real **rechazó** usar este paquete GNU en Alpine musl. Es un
rechazo esperado, no una ISO calificada. Falta un conjunto native-musl/release
compatible (productor/frontend/runtime/Rustc/sysroot/linker) para ensayar esa
provisión. No se instaló una toolchain del host ni se cambió identidad/seguridad.

## Frontera de aceptación y F09

| Circuito | Estado / dependencia exacta |
| --- | --- |
| Paquete, inventario, tar, staging, candidato y enlace directo del productor | Independientes de F09; completados localmente sin servicio, instalación activa o ELF final ejecutado. |
| Provisión/compilación musl/release y validación como gate RC | Independientes del historial. Exigen artefactos compatibles y luego completar/verificar la integración de chequeo RC; no se confunden con un permiso F09. |
| Activar config y catálogo88 | No ejecutado por alcance explícito. Requiere revisión administrativa existente; no se atribuye automáticamente a F09. |
| PDM/SEU→compilación autenticada→publicación/CALL instalados | No ejecutado. execute_request registra intent/resultado en interactive_log; el servidor abre ese manager. El recorrido normal no se puede certificar como independiente del circuito de historial excluido en este encargo. No se quita el log ni se llama a una ruta interna para rodearlo. |
| Crash durante escritura, reapertura/recuperación y durabilidad F09 | Operación previamente denegada, no reintentada ni reformulada. Requiere resolver esa denegación antes de cualquier ensayo equivalente; cinco archivos pendientes intactos. |

La inspección anterior es de código publicado, no prueba de fallo del historial
ni afirmación de que todo el producto dependa de F09. Véanse
[execute_request](../../libl400/src/service/mod.rs) y el
[despacho](../../os400-tui/src/screens/source_compile.rs). No se ejecutó worker
instalado, publicación, CALL, terminal real, reinicio, ISO/full/ARM64 o Db2.

Después de este componente siguen pendientes originales: la integración de
chequeos del paquete en RC, la provisión native-musl/release y el hito instalado.
RPG con SQL/I/O nativos conserva sus contextos explícitos, pero el productor
argv actual los rechaza: su enlace instalado necesita contratos y no se inventa
un contexto alternativo. PF/LF tipados necesitan escala/codificación/atomicidad
definidas, no otro store; RPG fijo tradicional sigue con fuentes bloqueadas.
No se presentan esas decisiones como implementación autónoma ya habilitada.
SLS/TIMI excluidos; Code for IBM i/TN5250 futuros, fuera del cierre actual.
