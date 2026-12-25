# Aya/loader y compilación BPF aislada — 29/10/2026

Checkpoint histórico. La [calificación acotada posterior LLVM22](llvm22-bounded-qualification-20261029.md)
prueba su SDK/enlace/programa vacío y rechaza operaciones no implementadas.
LLVM23, lowering funcional y calificación kernel siguen abiertos.

Sobre `cfda8496daca90745c8e57d1f5e82e81560c3a4c`, se actualiza Aya y se
corrige un reporte del loader. **757 pruebas Rust distintas +4 Python PASS**,
Clippy estricto de siete consumidores y compilación BPF/offline consumers PASS.
La calificación kernel y el backend CL LLVM opcional siguen pendientes.

## Compatibilidad antes de cambiar

Se revisaron la [release Aya0.16](https://github.com/aya-rs/aya/releases/tag/aya-v0.16.0),
el [historial0.14→0.16](https://github.com/aya-rs/aya/compare/aya-v0.14.0...aya-v0.16.0)
y las fuentes exactas distribuidas por crates.io. El CHANGELOG incluido aún
encabeza sus entradas con0.14; no se usó esa ausencia como prueba de compatibilidad.

| Paquete | Cambio | Compatibilidad verificada |
| --- | --- | --- |
| aya | 0.14.0→0.16.0 | MSRV1.98, compatible con Rust1.99.1. `Array::set` recibe `&V`; `HashMap::insert`, `&K`/`&V`, en lugar de `Borrow`. Se adaptan dos llamadas del loader. |
| aya-obj | 0.3.0→0.6.0 | Cierre exigido por Aya0.16; nuevos límites de parseo BTF y validación de mapas. Se comprueba el objeto real generado, sin crear mapas kernel. |
| object | 0.39.1→0.40.0 | Cierre exigido por Aya; MSRV1.85. Parsing ELF real y checks de loader/consumidores aprobados. |
| aya-ebpf | 0.2.1 vigente, sin bump | Última estable directa según crates.io. Conserva sus rangos transitivos publicados; no se fuerzan aya-ebpf-macros/cty a series incompatibles. |

El lock raíz sólo cambia esas tres versiones/checksums. No cambia la selección
de LLVM ni los otros locks. Se verifican SHA256 oficiales, revisión VCS, MSRV,
licencias y estado no yanked de los tres archivos `.crate` del cierre actualizado.
[Recibo de paquetes y resultados](aya-loader-bpf-validation-20261029.json).

La fase roja de compilación reprodujo exactamente los dos errores de tipos de
mapas; las referencias explícitas los resuelven. Las firmas LSM usadas y el
contrato compartido de13 hooks/cuatro mapas se conservan. No se usan nuevos
modos de attachment, mapas persistidos o excepciones de política.

## TDD userspace: catálogo seleccionado

`--catalog-root` se respetaba para attachment y consultas, pero `persist_status`
probaba xattrs en `/l400`. Una regresión nueva ejecuta el loader con BPF explícito
ausente y catálogo privado: el reporte decía `xattrs_supported=0` aunque el
fixture ya había escrito/leído un atributo allí. La fase roja conserva el fallo.

Se pasa la raíz elegida a cada persistencia de estado. El test comprueba un
catálogo válido y otro inexistente, la protección inactiva, la preservación del
archivo/atributo previo y la ausencia de residuos o creación del catálogo faltante.
La pareja válido/inexistente evita depender de que `/l400` exista en la máquina.
No se modifica el formato del reporte ni se atribuye protección activa al fallback.

## Regresión agregada del mismo código

El checkout `c3e71907bbb9979ab687c4badd288eea43ba0478` pasó las752 pruebas
anteriores, la regresión nueva del loader y cuatro del contrato compartido BPF:
**757 Rust distintas**, sin fallos ni ignorados. Incluye354 TUI,29 RPG con informe
nativo,14 caller COBOL,21 SQL,48 frontend,8 jobs,94 CL,15 loader,10 catálogo,
7 autoridad,3 entradas privadas de backup,6 captura por descriptor,18 DSPF,
126 source_tools y4 contrato compartido. Los94 CL pasan además desde el workspace
independiente; esa repetición y el focal RPG no se suman de nuevo.

También PASS: cuatro tests Python del auditor, formato focalizado, auditor estático
COBOL con cuatro comprobaciones C syntax-only, Clippy estricto de frontend/core/
TUI/CL/loader/DSPF/source_tools y hashes de cinco locks intactos durante las corridas.
TUI usa la escalación temporal de sockets ya autorizada. Los fixtures lifecycle
siempre indican un BPF inexistente; no invocan carga del objeto recién compilado.

## Toolchain opcional privada y objeto real

Se comprobó la instalación real: sólo Rust estable y sin Clang/BPF linker/nightly
utilizables. Se prepararon herramientas en un directorio privado fuera del repo,
con rutas/variables por comando y fuentes oficiales; no hubo instalación de sistema
ni cambios de shell, capabilities, seguridad o kernel. La toolchain habitual sigue
Rust1.99.1. Se retiraron únicamente cachés de compilación regenerables para liberar
espacio; código, refs, bundles y evidencia se conservaron.

- `nightly-2026-10-28`, rustc1.101.0-nightly, con rust-src: fecha del
  [build upstream de Aya0.16](https://github.com/aya-rs/aya/commit/e0bc6916f893bbb14e7fab2431d58bc685600bed), descargada/verificada por rustup desde static.rust-lang.org.
- [bpf-linker0.12.0](https://github.com/aya-rs/bpf-linker/releases/tag/v0.12.0),
  tarball Linux x86_64 oficial con SHA256 publicado verificado. La
  [guía oficial](https://github.com/aya-rs/bpf-linker#usage) documenta build-std y BTF.
- [Clang23.1.4](https://github.com/llvm/llvm-project/releases/tag/llvmorg-23.1.4),
  estable oficial actual: archive SHA256 verificado, extracción privada de Clang,
  runtime y recursos. Se necesita `zstd --long=30` para el tarball publicado.
  Se selecciona mediante `L400_BPF_CLANG`; el default histórico del proyecto no cambia.

El primer build identificó que faltaba `clang-21` para `src/access.c`; se conserva
ese fallo de preparación. Después, con Clang privado explícito, el build
`--locked --offline -Z build-std=core --target bpfel-unknown-none --release` terminó
PASS, incluidos el accesor C CO-RE y el código Rust. El lock permanece intacto.

Objeto resultante: ELF64 little-endian relocatable EM_BPF, con `.BTF`/`.BTF.ext`.
SHA256 `61f37509458995876d091459476178d4ae132556aabf74e486e27777eca7024c`.
Un consumidor userspace compilado contra el grafo real de Aya0.16/aya-obj0.6
analiza el ELF y BTF, comprueba13 programas y metadatos de los cuatro mapas,
y aplica el resolvedor real `kfunc::resolve` a una copia privada con IDs sintéticos.
Resuelve17 llamadas, rechaza repetir la resolución y preserva el objeto original.
Los únicos símbolos externos pendientes antes del parche son las dos kfuncs
permitidas. El parser no ejecuta `Ebpf::load` ni crea mapas o links kernel.

Con `BPF_TOOLS` apuntando a esa preparación y su caché ya materializada:

```sh
env RUSTUP_HOME="$BPF_TOOLS/rustup" RUSTUP_TOOLCHAIN=nightly-2026-10-28 \
    PATH="$BPF_TOOLS/bin:$PATH" L400_BPF_CLANG="$BPF_TOOLS/clang/bin/clang" \
    CARGO_TARGET_DIR="$BPF_TOOLS/bpf-target" CARGO_BUILD_JOBS=1 CARGO_INCREMENTAL=0 \
    cargo build -Z build-std=core -p l400-ebpf --target bpfel-unknown-none \
        --release --locked --offline
```

## Límites, auditoría y rollback

La [auditoría oficial posterior](dependency-audit-aya-20261029.json) consulta29
crates y Rust: `unresolved=[]`, exit0. Conserva la excepción explícita LLVM22/
llvm-sys221.1.1 frente a231.0.1. El Clang privado usado por BPF no califica el
backend CL: siguen pendientes selección ABI23, adaptación y pruebas de lowering/
CALL. No se declara PASS de ese perfil ni del gate global del sistema.

**No se ejecutaron el verificador kernel, carga/attachment BPF ni la VM privilegiada.**
Ese subpaso sigue pendiente por el alcance explícito de esta tarea; no fue un
intento denegado ni una operación de resultado incierto. Para calificarlo se requiere
laboratorio descartable ya autorizado/preparado con BTF, BPF LSM y la matriz del
[contrato kernel](../architecture/kernel-policy.md), ejecutando su suite VM contra
el mismo artefacto identificado. No ampliar permisos del host Cloud para suplirlo.
Tampoco se aceptan instalación/ZFS/recuperación global ni el plan completo.

Rollback de esta serie: revertir primero el commit del recibo/documentación,
luego `c3e71907bbb9979ab687c4badd288eea43ba0478` (reporte de catálogo) y por último
`213c41671eea4646237cc36b542973a2dbb9763e` (Aya/lock y referencias).
Ejecutar de nuevo las regresiones antes de
publicar fast-forward en la WIP. No reset/force push o cambios de ramas permanentes.
PR17 sigue draft hacia develop; la descripción denegada no se reintentó.
Sin aprobación/merge/deploy, credenciales nuevas ni cambios de términos Db2.
