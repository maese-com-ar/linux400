# D07CK: receta native-musl/release y gate RC

Base D07CJ: `a52ad90d146635a219b7d0074b5b837c94a0e8c6`, 23/10/2026.
R08/R09/F07/R15: completar provisión verificable y calificación del componente,
sin activar configuración, catálogo o ejecución instalada.

## Bloqueo observado, independiente de F09

Este Cloud tiene Rust1.99.1 con host `x86_64-unknown-linux-gnu`. Su sysroot sólo
contiene el target GNU. La ruta que Rustc informa para stdlib musl no existe;
no se encontraron musl-gcc/zig o loaders musl en las rutas acotadas consultadas.
El compilador real, sobre un fuente vacío y **sólo metadata**, devolvió E0463:
`can't find crate for std` para x86_64-unknown-linux-musl. No produjo un artefacto.

La receta conserva el contrato nativo de rpg400c: no admite un host GNU como
native-musl ni inventa un cross-target en el productor. Faltan Rustc native-musl,
su stdlib/sysroot y un enlace CRT/linker funcional, comprobado por sonda real.
No se afirma que musl-gcc sea la única solución ni que instalar sólo un target
GNU bastaría. No se descargó/instaló toolchain, modificó el host o usó Andrex.

## Receta y recibo de release

[rpg_release.py](../../scripts/build/rpg_release.py) tiene preflight/build/gate.
Las tres acciones requieren target musl x86_64 o aarch64 y herramientas explícitas.
Preflight lee identidad/hash Rustc, target-libdir y stdlib; exige host nativo
exacto. Cuando hay insumos compatibles, liga una sonda y examina su ELF sin
ejecutarlo. Un fallo evita Cargo y la creación del destino de build.

Ejemplo para un entorno Cloud que **ya tenga** esos insumos:

```sh
python3 -B scripts/build/rpg_release.py --report /tmp/rpg-build-report.json build \
  --source "$PWD" --destination /tmp/rpg-native-release \
  --rustc /absolute/native-musl/bin/rustc --cargo /absolute/native-musl/bin/cargo \
  --readelf /usr/bin/readelf --target x86_64-unknown-linux-musl
```

Build usa Cargo --release --locked --offline, panic=abort, incremental0,
debug-info0 y un target-dir nuevo. Compila sólo libl400 biblioteca, frontend y
rpg400c; no tests, servicio, instalación o runtime. Verifica los bytes Git de
los inputs de producción/manifests antes y después. No usa una declaración
PROFILE del entorno como evidencia: procesa eventos Cargo compiler-artifact y
build-finished, opt_level3, debug_assertions false, test false y paths release.

Construye el paquete D07CJ con los cuatro pins calculados, usando bibliotecas
reales. El recibo L400_RPG_RELEASE_V1 queda fuera del paquete y vincula:

- commit e inputs seleccionados de producción;
- identidad Rustc y hash/versión Cargo;
- logs Cargo JSONL íntegros con hash/tamaño y perfiles;
- hashes/tamaños de productor/frontend/runtime y manifest del paquete;
- inspección ABI del productor y de ambos ELF free/column ligados.

Las entradas producidas por rpg400c conservan su optimización2 existente; el
perfil release3 se refiere a los componentes Cargo. No se cambia el ABI o el
lenguaje para conseguir un enlace. Un error no genera recibo de éxito; el build
nuevo conserva sus logs. La receta positiva native-musl aún **no se ejecutó**.

## Gate del componente y ABI

Gate vuelve a comprobar preflight, inventario exacto, recibo/perfiles, logs y
correspondencia de inputs con el checkout actual. Permite commits de sólo
documentación con iguales inputs de producción; rechaza fuentes incompatibles.
Luego inspecciona productor y liga ambos perfiles otra vez, sin ejecutar ELF.

readelf examina program-headers/dynamic/version-info. Rechaza GLIBC, ld-linux,
intérprete inesperado, combinación dinámica desconocida y entrypoint cero.
Admite forma estática o intérprete musl exacto de la arquitectura. **La ausencia
de intérprete/GLIBC no prueba musl por sí sola**: también exige identidad nativa
y procedencia Cargo del recibo. Los recibos son evidencia de build confiable,
no firmas/attestation ni una autorización de objeto. Sysroot/SO completo y
comportamiento del programa no quedan certificados por este chequeo.

```sh
RPG_TOOLCHAIN_PACKAGE=/tmp/rpg-native-release/package \
RPG_RUSTC_PATH=/absolute/native-musl/bin/rustc \
L400_RPG_BUILD_RECEIPT=/tmp/rpg-native-release/release-receipt.json \
L400_RELEASE_GATE=rpg-package TARGET_TRIPLE=x86_64-unknown-linux-musl \
L400_RC_EVIDENCE_DIR=/tmp/new-rpg-gate-evidence \
  bash scripts/test/test_release_rc.sh
```

Ese modo sale antes de common.sh, preparación de runtime, support-report y
gates ajenos. El reporte declara `RPG_ARTIFACT_COMPONENT_ONLY_NOT_FULL_RC` y
full_RC_acceptance false. No es una ruta alternativa a historial, permisos o
publicación: sólo examina y construye artefactos independientes.

## Otra brecha original cerrada: anuncio incorrecto de RC

La revisión encontró que build_release_rc.sh imprimía «RC lista» incluso con
RUN_RC_GATE=0; además, una elección parcial de L400_RELEASE_GATE podía usarse
en el wrapper completo. Se corrigió sin ejecutar la distribución:

- RUN_RC_GATE=0 produce build interno y `qualification=internal-not-qualified`.
- Una RC exige RUN_E2E_INSTALL=1 y L400_RELEASE_GATE=all, con insumos RPG explícitos.
- El componente RPG se verifica antes del build costoso y otra vez en el gate
  completo; `rpg-package` solo no puede calificar una release.
- Evidencia anterior no se sobrescribe: se exige un directorio nuevo.

Los tests de orquestación usan scripts descartables sintéticos y no acreditan
QEMU, ISO o full. El resto de gates completos sigue presente; no se eliminan
tests F09 ni se altera su código para fabricar una RC exitosa.

## Evidencia y pendientes

PASS: **24 tests Python** (12 release/RC,12 regresión paquete), sintaxis shell,
parse Python y verificación de281 inputs reales de producción. Un Cargo release
real de fixture GNU probó la lectura de perfil; readelf rechazó su ABI GNU.
El ejecutable de esa fixture tampoco se ejecutó. Las sondas sintéticas sólo
prueban contratos/errores, sin simular aceptación musl.

BLOCKED por insumos: preflight/build y entrada real `rpg-package` rechazaron el
host GNU; la stdlib musl falta de forma comprobada. No se creó destino de build
ni package/receipt musl. No hubo una nueva denegación de permisos o cuota.

Pendiente independiente: proporcionar/calificar el conjunto native-musl y correr
la receta/gate reales, incluyendo release del productor/frontend/runtime y sus
enlaces. Falta calificar ARM64 por separado. El gate RC independiente ya quedó
implementado; no queda pendiente como desarrollo sólo por faltar esos insumos.

Fuera de esta tanda: activar config/catálogo88, worker instalado, publicación,
PDM/SEU/CALL, ISO/full/instalación y ejecución de ELF. La aceptación interactiva
atraviesa interactive_log; el ensayo F09 previamente denegado y sus cinco archivos
siguen intactos, sin reintentos ni equivalentes. No todo R15/R09 se atribuye a ese
bloqueo. Db2 continúa pendiente; SLS/TIMI excluidos, Code for IBM i/TN5250 futuros.
