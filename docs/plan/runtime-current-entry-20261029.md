# Entrypoints actuales del runtime: enlace privado acotado — 29/10/2026

Continuación de `04416da`: tres entradas reales actuales (`l400-runtime`,
`l400-bootstrap`, `l400cmd`) enlazadas en este Cloud contra la biblioteca Rust
ya calificada y su grafo exacto. [Recibo](runtime-current-entry-20261029.json).
No parche de producto, rebuild global, instalación/admisión o aceptación PG/PF.

El primer intento Cargo no fue un build aprobado: seleccionó un grafo local de
build distinto y pidió reconstruir una variante RPG sin su rlib. El guard lo
detuvo, conservando el log; no se amplió la allowlist para hacer esa reconstrucción.
Coincidir en features de paquete no demuestra identidad de todo el grafo de
proc macros/build. La compilación Cargo normal quedó sin calificarse en este corte. La continuación
[del30/10](runtime-cargo-selection-20261030.md) califica el build real CL/dev.

La alternativa compiló únicamente cada archivo de entrada real con rustc1.99.1
y --extern explícitos hacia l400-e2f638ce076c8381, clap/libc y serde_json ya
calificados. Las identidades de fingerprint coinciden con los deps de esa
biblioteca; sus hashes y562 fuentes se comprobaron antes/después. rustc no
resuelve o reconstruye dependencias automáticamente: una ausencia/ABI
incompatible habría fallado esa acción. No se sustituyó la biblioteca por otra,
inventó código de entrada, cambió el perfil/deps/SDK o compiló una biblioteca.
Es un set privado contra ese grafo, no un resultado del build Cargo normal.

Los tres ELF son únicos; juntos64.398.680B lógicos. Runtime --help y bootstrap
--help exit0; l400cmd sin comando muestra uso y exit2 antes de la ruta de sesión.
El primer harness suponía --help exit0 para los tres y falló con el cliente de
despacho manual. Se conservaron binarios/logs; una continuación rechazó crear
un output que ya existía, sin recompilarlo. El smoke correcto reutilizó sus
bytes existentes, sin alterar el programa para que la prueba pasara.

El runtime recién generado se normalizó a su nombre estable por rename,
preservando inodo/hash/enlace único; el recibo conserva el mapeo desde el nombre
de trabajo. No otra copia de ELF, hardlink o sustitución de los binarios basales.

Bootstrap --plan-preliminary también exit0:10 definiciones, cuatro bibliotecas,
inspection_only true y authorizes_execution/runtime_activated false. Se ejecutó
esa función de plan **sin** bootstrap/inspect sobre un root, activación o
aprobación derivada de metadata. No servicio, socket, base de datos o credencial
nueva. Los checks de CLI no se suman a las47 ejecuciones de paridad LLVM.

Presupuesto propio256MiB, mínimo inicial5,25GiB y final≥5GiB; guard original4,5,
reserva2/stop3 intactos. Crecimiento neto63.795.200B, libre final5.775.511.552B
(~5,38GiB). No se presenta ese neto como pico. El sampler inicial del runtime
omitía el instante final; la reconciliación conserva el recibo raw y toma también
el df final (~42,6MB), evitando atribuir un pico de270KB a un ELF de43MB.

Quedan pendientes los circuitos de servicio/PG/PF/SQL/CALL actuales. El runner
integral exige SCRAM y crea una contraseña sintética; esa acción no se inició
bajo la restricción vigente de no crear credenciales, ni se reemplazó SCRAM por
trust. Su imagen canónica está ausente y una nueva adquisición requiere otro
presupuesto; no se volvió a descargar por inercia después de la limpieza
aprobada. No F09/equivalente, host Oracle/Andrex, cambios de seguridad o permisos.

Las fuentes ya están en la rama existente y la evidencia/receta privada queda
persistida en runtime-current-qualification-20261029. Los hashes permiten revisar
qué se enlazó; no se empaquetan los ELF o SDK en otro bundle. Recuperación del
código/plan mediante snapshot Git incremental, con los22 bundles anteriores
conservados. No nuevos resultados de CI, merge o deploy. Preliminar aún parcial.
