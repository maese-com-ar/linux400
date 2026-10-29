# Informe RPG nativo: perfil Cloud explícito — 29/10/2026

## Bloqueo resuelto sin cambiar el test

La selección `rpg_` había pasado28 y fallado1 al desenvolver
L400_NATIVE_BUILD_DIR ausente. Se revisó el test completo antes de preparar su
perfil: requiere un directorio privado, el productor real rpg400c, rlibs concretas
de frontend/runtime y Rustc explícito. El productor verifica SHA256 de las rlibs,
metadata del compilador, bindings ligados al SHA de fuente y forma/tamaño ELF;
rechaza sobrescribir outputs. No se sustituyeron esos controles.

Se prepararon los artefactos con Cargo offline/locked sobre el mismo checkout,
sin features nativas opcionales. La rlib frontend se obtiene del mismo grafo de
Cargo que el runtime, escogiendo su perfil normal, separado del build-dependency
del build script. El ejecutable rpg400c procede del mensaje compiler-artifact de
su build actual. No se usa un glob sobre artefactos antiguos ni se inventan hashes.

El runner reproducible [validate_rpg_report_candidate.py](../../scripts/dev/validate_rpg_report_candidate.py)
prepara esas rutas, registra sus hashes/versiones/argv/resultados y rechaza un
checkout sucio, evidencia existente, perfiles ambiguos, cambio de fuente/artefactos
o lockfiles durante la corrida. Requiere herramientas/cachés existentes; no descarga
ni instala. Los subprocess tienen límites de tiempo y el directorio de evidencia
queda fuera del checkout, con modo privado.

```sh
source /workspace/.linux400-env/env.sh
CARGO_TARGET_DIR=/workspace/linux400-recovery/focused-prepared/target \
  python3 scripts/dev/validate_rpg_report_candidate.py /workspace/evidencia-rpg-nueva
```

Las rutas del ejemplo describen este entorno; otro consumidor debe proporcionar
sus propias herramientas, cachés y destino. No configuran un host o tarea nueva.

## Resultado observado

El runner completo pasó sobre570bee1:29 tests de toda la selección RPG,14 de
COBOL records y21 de SQL embebido: **64 tests distintos PASS**. El test RPG nativo
también pasó por separado; está incluido en los29, no se suma otra vez.
Los tres lockfiles —workspace, frontend y source_tools— permanecen intactos.
Los archivos de registry del lockfile source_tools también coinciden con sus
checksums publicados. [Recibo verificable](native-rpg-report-evidence-20261029.json).

El productor real compila e inspecciona el main ELF sin ejecutarlo. El mismo
cuerpo nativo se compila como módulo y se llama en proceso, con handles reales de
catálogo/spool sobre raíces privadas del fixture. Se comprobaron dos páginas,
totales decimales exactos, argumentos tipados y rechazo de argumento inválido o
desborde sin envío parcial. No se ejecutó main, Worker/CALL instalado, writer,
recuperación/F09, Oracle o motor externo. Esto califica el corte GNU del fixture,
no una ISO instalada, musl/full/ARM64 ni todo F05–F13.

## Investigación IBM separada

Se encontró una referencia primaria alternativa oficial:
[ILE COBOL Language Reference, V6R1, SC09-2539-06](https://public.dhe.ibm.com/systems/power/docs/systemi/v6r1/en_US/sc092539.pdf).
La lectura inicial devolvió portada, edición e índice; los intentos de localizar
y leer las secciones de DELETE/FILE STATUS devolvieron502. El índice de ese
archivo también había respondido502. No se obtuvo el contrato completo.

El PDF7.5 identificado por búsqueda oficial
[SC09-2539](https://www.ibm.com/docs/it/ssw_ibm_i_75/pdf/sc092539.pdf) devolvió403
en su primera lectura y no se reintentó. No se volvió a los endpoints ya denegados.
Una portada V6R1 no demuestra semántica vigente7.6. DELETE COBOL sigue rechazado;
el [inventario de bloques reales](cloud-next-blocks-20261029.md) mantiene las
dependencias de contrato, motores y aceptación.
