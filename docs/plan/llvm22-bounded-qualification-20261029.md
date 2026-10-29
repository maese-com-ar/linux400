# Calificación acotada de LLVM22 — 29/10/2026

El ABI22 seleccionado compila/enlaza en una toolchain oficial privada de Cloud.
**El lowering LLVM sigue limitado al programa sin operaciones: un `main` que
retorna0.** Se corrige la aceptación silenciosa de comandos no implementados:
ahora producen error antes de crear IR u objetos. No se acredita CL funcional,
módulos ni CALL por LLVM. El backend C sigue siendo el predeterminado.

Sobre `e1220e058bad015d008a5b3f967c2099e5f8f013`, dos commits implementan la tanda:

- `597e8574631bd2b9d6936b01936590dd70316acc`: enlace nativo a cargo de llvm-sys,
  preferencia dinámica con fallback estático soportado y comprobación estricta22.1.
- `7dffd1388e69019736b870d0bd3e6c22e2ba7eb3`: rechazo del lowering ausente,
  verificación de IR antes de emitir y separación por cfg de helpers exclusivos C.

**762 pruebas Rust distintas +4 Python PASS**: las757 base se repiten y se agregan
cinco específicas LLVM. Los13 lockfiles versionados permanecen byte-idénticos.
Se conservan Inkwell0.11.0, llvm22-1 y llvm-sys221.1.1 resuelto; no se migra a23.
[Recibo completo](llvm22-bounded-qualification-20261029.json).

## Contrato y defecto reproducido

El checkpoint previo de dependencias calificaba enlace/19 tests antiguos, pero
advertía que no probaban lowering LLVM. Se releyeron los límites de
[D07S: módulos CL](../architecture/D07S-native-cl-modules.md),
[D07I: escalares C](../architecture/D07I-cl-scalar-declarations.md) y
[D07K: aritmética C](../architecture/D07K-cl-exact-arithmetic.md), más los guards
LLVM existentes en Compiler. No se trasladan esas capacidades C a LLVM por suposición.

`CodeGenerator::generate_command` sólo imprimía un diagnóstico y devolvía éxito.
Así podían emitirse objetos que omitían mensajes/CALL/asignaciones. La fase roja,
con SDK real ya enlazado, dio1 PASS (programa vacío) y4 FAIL: comandos ignorados,
parámetros ignorados, árbol de sentencias omitido y sobrescritura de un objeto
previo desde la ruta interna. Se conservaron los fallos de preparación y de TDD.

La prevalidación acepta únicamente AST sin parámetros, operaciones o control de
flujo, con marcos PGM/ENDPGM sin argumentos. Revisa tanto commands como statements
antes de crear main. Los demás casos devuelven un diagnóstico que requiere el
backend C. La ruta de emisión comprueba la validez del IR. Los guards anteriores
de aritmética, módulos y otras capacidades no implementadas se conservan.

## SDK, enlace y ABI

Se materializa el [SDK oficial LLVM22.1.8](https://github.com/llvm/llvm-project/releases/tag/llvmorg-22.1.8)
Linux X64 en un directorio privado. SHA256 del archive:
`df0e1ecf16caf3489a272a5eea4eec9b0d82878f6477fa309504f918a0006384`.
No se presupone que la ruta histórica de otra VM exista. Se conservan los headers
y todas las bibliotecas requeridas por el llvm-config del SDK.

El SDK sólo ofrece LLVM estático: `--libs --link-shared all` devuelve error por
libLLVM-22.so ausente. El build.rs anterior ignoraba ese estado y consultaba un
llvm-config ambiental. Se elimina ese script y se usa el mecanismo documentado
de [llvm-sys221.1.1](https://docs.rs/crate/llvm-sys/221.1.1/source/README.md):
`LLVM_SYS_221_PREFIX`, prefer-dynamic/fallback estático y strict-versioning.
Las versiones de los manifests y sus locks se conservan.

El primer enlace también identificó la falta de nombres de desarrollo XML2/FFI.
Se extrajeron privadamente libxml2/libxml2-dev y libffi8/libffi-dev desde Debian
trixie: firma válida del [InRelease](https://deb.debian.org/debian/dists/trixie/InRelease)
con el llavero público del OS, SHA256 del índice firmado y de cada paquete.
Son las mismas versiones de runtime ya presentes en el host. No se instalan
paquetes, ejecutan maintainer scripts o modifican llaveros/configuración del sistema.
GPG usa un home privado y el llavero OS sólo de lectura. Hashes/versiones/firmantes
se conservan en el recibo; no se fabrican nombres o implementaciones de bibliotecas.

La prueba positiva consulta LLVMGetVersion del código enlazado y observa22.1.8.
La prueba negativa usa el llvm-config oficial23.1.4: el perfil22.1 lo rechaza
con exit101/No suitable version. Luego se restaura22 y cargo check all-targets PASS.
Esto no califica LLVM23 ni mezcla ese ABI con los bindings22.

## Pruebas de consumidor y regresión

| Selección | Resultado |
| --- | --- |
| Cinco tests específicos LLVM | PASS; vacío enlazado/ejecutado con exit0 y salida vacía; cuatro regresiones negativas pasan. |
| Suite CL con feature LLVM, workspace independiente | 99 PASS; incluye94 tests C/frontend preexistentes. No son99 pruebas de semántica LLVM. |
| Clippy LLVM bin/tests | all-targets, -D warnings PASS. Helpers de emisión C se excluyen del bin LLVM mediante cfg y se mantienen en C/tests; no se silencian warnings globales. |
| CLI LLVM privado | Emite/enlaza vacío contra el archive real Cargo del runtime; ELF propio exit0. Mensaje y módulo se rechazan sin output/temporales ni publicación de catálogo. No se ejecuta CALL instalado. |
| Base agregada | 757 Rust +4 Python PASS sobre7dffd13, con formato focalizado, auditor estático y siete perfiles Clippy base. Sin fallos/ignorados; incluye354 TUI y el productor RPG nativo. |
| Restauración C | Binario normal reconstruido sin features. SNDPGMMSG compila/enlaza a ELF privado sin catálogo; ese ELF no se ejecuta. |

Los cinco LLVM son adicionales a757. La suite99 y la repetición94 del workspace
CL no se cuentan de nuevo. TUI reutiliza el mecanismo temporal autorizado de
sockets privados; no se añaden capacidades/privilegios operativos. El CLI usa
L400_TOOLCHAIN_ARTIFACT_ONLY y un nombre canónico privado para el archive Cargo
real, cuyos bytes se verifican. El compilador LLVM se conserva aparte antes de
restaurar el binario C normal para los siguientes consumidores.

Con el SDK y dependencias/cachés ya preparados, desde el checkout:

```sh
env LLVM_SYS_221_PREFIX="$LLVM_TOOLS/sdk" \
    LIBRARY_PATH="$LLVM_TOOLS/system-deps/usr/lib/x86_64-linux-gnu" \
    LD_LIBRARY_PATH="$LLVM_TOOLS/system-deps/usr/lib/x86_64-linux-gnu" \
    cargo test -p clc --features llvm-backend --locked --offline -- --test-threads=1
cargo build -p clc --no-default-features --locked --offline
```

El segundo comando restaura el compilador C. No se incorpora el SDK al PATH,
shell o configuración persistente de otros consumidores.

## Pendientes y rollback

La [auditoría posterior](dependency-audit-llvm22-20261029.json) consulta29 crates
y Rust: unresolved=[]/exit0, manteniendo la excepción explícita llvm-sys221 frente
a231. LLVM23 requiere una migración coherente de feature/bindings/locks y su propia
calificación. Esta tanda conserva los locks como se solicitó y acredita sólo el
alcance mínimo descrito; no cierra esa excepción ni el gate global del sistema.

Sigue pendiente el lowering real de comandos, valores, control de flujo, módulos
y ABI CALL de CL por LLVM. Avanzar por contratos D07 existentes y pruebas
diferenciales con C; no quitar guards hasta implementar y probar cada semántica.
No se prueba aceptación instalada, BPF/kernel/VM, recuperación global o Db2.
No hubo permisos nuevos, credenciales, cambios de seguridad persistente o deploy.

Rollback de la serie: revertir primero el commit del recibo/documentación,
luego `7dffd1388e69019736b870d0bd3e6c22e2ba7eb3` y después
`597e8574631bd2b9d6936b01936590dd70316acc`. Revalidar antes de publicar por
fast-forward en la WIP. No reset/force push ni ramas permanentes.
PR17 sigue draft hacia develop; su cuerpo denegado no se reintentó.
