# Primer CI nativo Oracle — checkout estándar y cuatro tests Rust

Propuesta2026-10-12, no publicada/despachada. Padre remoto536181b167346c1563917edf643ff95effc90153,
backlog local preservado. Smoke SUCCESS informado por coordinador no cuenta como
pruebas de aplicación. Producto sigue x86_64-unknown-linux-musl; ARM no certifica ISO.

## Contrato operativo completo

Un job `oracle-rust-native`, visible `Rust shared policy tests (ARM64 sandbox)`.
Workflow `.github/workflows/setup-branch-protection.yml`, ID registrado259395659,
nombre YAML `Oracle Linux400 native Rust contracts`. Mismo grupo repo de concurrencia
que smoke; el coordinador existente controla el único lease/slot global entre repos.
Evento workflow_dispatch, repo andrescastiglia/linux400, actor/triggering_actor
andrescastiglia, ref WIP exacta, inputs confirmation=linux400-rust-native-reviewed
(default not-ready), expected_sha=SHA_CI_REAL_PUBLICADO_APROBADO. SHA ejecución debe
igualar input; preflight también compara fuente del workflow. No forks/PR/bots/tags.
Labels sólo oracle-linux400+infra-prepared; timeout5min. Nunca dispatch sin --ref WIP:
main conserva antiguo workflow de protección. No main/develop/testing ni rama nueva.

### Cómo se obtiene y valida fuente privada

1. Preflight Bash sin profiles/BASH_ENV verifica identidad/ref/SHA/ARM64, UID no-root,
   `ORACLE_CI_SANDBOX_CONTRACT=linux400-rust-common-v1` y RUSTC_BIN absoluto existente.
   Oracle debe establecer ese marker sólo tras verificar aislamiento y lease; el
   marker por sí solo no es frontera de seguridad. No ejecutar un helper inventado.
2. Checkout estándar oficial fijado por commit
   actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1 (v7.0.1; tag/action.yml
   verificados por lectura oficial, Node24). `repository` literal linux400,
   `ref` exacto input aprobado, fetch-depth1, persist-credentials:false, sin LFS/
   submodules/fetch-tags/safe-directory global. No checkout de rama mutable o PR.
3. **Permiso adicional propuesto: contents:read de GITHUB_TOKEN**, necesario porque
   repo private=true. Resto de permisos queda none. No PAT, SSH key, secreto nuevo,
   id-token ni escritura. No aplicado aún: requiere aprobación/publicación coordinada.
   Token predeterminado sólo para checkout y no persiste en config Git. Código de
   prueba se lanza con GITHUB_TOKEN/GH_TOKEN/ACTIONS_RUNTIME_TOKEN/SSH_AUTH_SOCK fuera
   de su ambiente. No dumps de env o uploads de configuración/tokens.
4. Dentro del runner ya aislado de Oracle, comando real esperado:

   ```bash
   bash scripts/ci/oracle_rust_native_contracts.sh \
     "$GITHUB_WORKSPACE" "$APPROVED_SHA" "$SCRATCH_EN_RUNNER_TEMP"
   ```

   Scratch se crea con mktemp en RUNNER_TEMP privado, fuera de fuente. No nuevo
   `/usr/local/libexec/oracle-ci-sandbox`, servicio, socket, helper o instalación.
   Entry verifica HEAD exacto y checkout limpio, desactiva hooks/fsmonitor/config
   global al leer Git, compiler real no proxy rustup y release exacta 1.101.0 según `scripts/ci/rust.version`.
   El coordinador debe revisar también ese archivo junto con el script.
   Compila y ejecuta harness; exit no-cero propaga y logs stdout/stderr se conservan.
   Workflow valida receipt source_sha/native_test_target/qualification/resumen.
   Un entry vacío o fallo no se presenta como tests pasados.

### Qué espera del host/perfil linux400-rust-common-v1

Perfil es nombre contractual de ejecución del runner existente, **no ejecutable**.
Child Oracle confirma antes de anunciar readiness o dispatch:

- Runner dedicado al usuario CI aislado y lease global de este repo/SHA/job/run/attempt.
  Fuente, workspace/scratch/homes/caches pertenecen a ese usuario, no datos productivos;
  sin socket Dockerhost/sudo/kubeconfig/SSH agent ni montajes/credenciales del host.
  No inferir aislamiento FS/red solamente de que exista otro usuario Unix.
- Recursos disponibles informados0.5CPU/2GiB; mantener límites agregados existentes,
  PIDs64/scratch256MiB/wall120s/log64KiB si política existente los soporta. Si no,
  identificar ajuste exacto para coordinación, no ampliar privilegios desde YAML.
  Parada/timeout limpia árbol/temporal según supervisor existente; checkout necesita
  conectividad GitHub, build/test no necesita red. No firewall/cgroup edits del job.
- Rust 1.101.0 minimal+clippy+rustfmt se provisiona por usuario CI, homes/caches privados,
  sin paquetes del host ni Docker/sudo nuevos. `RUSTC_BIN` suministrado por configuración
  del runner apunta al compilador real 1.101.0 (p.ej. ruta que entrega rustup which rustc
  del usuario tras provisionar); no proxy que descargue por rust-toolchain del repo.
  Confirmar std ARM64, linker/cc/base utils y Node24 del runner para checkout v7.
  No CargoAPT1.93 ni dependencia Cargo en este job. Provisioning no acredita ejecución.
- `ORACLE_CI_SANDBOX_CONTRACT` y RUSTC_BIN son settings del runner/perfil, no secretos
  ni permisos nuevos; si faltan sólo hay que configurar esos valores en el mecanismo
  ya gestionado por child Oracle. No config automática desde repo. Un perfil aún no
  validado permanece bloqueado, sin fallback al host de producción fuera de aislamiento.

## Código, pruebas y siguientes plataformas

Entrypoint ejecuta rustc --test --edition2024 -Dwarnings, codegen-units1/debuginfo0,
target ARM64 Linux GNU o musl que reporta compiler nativo (coherente con sandbox).
No Cargo/workspace/deps externas/instalación. Harness completo threads1, sin filtros/
ignored: cuatro casos presentes de tipos/formato, overflowu32, precedenciaautoridad,
rechazo de metadata y lookup malo. Caps por proceso sólo suplementan perfil agregado.

Validación local:7 tests workflow (guards, checkout pin/ref/no persistencia, marker
previo) y2 entry (SHA/dirty/host/version1.93/compile/test fallidos); ARM/compiler
simulados explícitamente.4 tests Rust reales pasaron cloud x86_64 con1.99. Fuente y
flags no cambiaron, reutilizados; no se afirma ejecución ARM ni funcionamiento global
F05. Un fallo inicial del fixture esperaba receipt antiguo, conservado/corregido.

| Área | Estado |
| --- | --- |
| Este crate común |4 tests reales x86 cloud; ARM 1.101.0 pendiente de perfil/dispatch |
| Userspace ARM/F05/PG |Bloques posteriores, caches/deps/C/attrs/storage y fixture privada; binarios PG no prueban fixture |
| Cross x86_64-musl |Target/std/linker/C/LLVM propios; ARM nativo no ejecuta ni sustituye producto x86 |
| Alpine rootfs/ISO/IPL/full |Inputs/boot/plataforma/hardware/capacidades propios; no acreditados por este job |

Sin artifacts/cache GitHub mientras cuota llena; logs normales y scratch/cachelocal
permitida bajo política del child. No PG/Java/Android/ISO en este incremento. Si
sandbox/rootfs necesitan Alpine, usar más reciente efectivamente descargable con
hash/fecha; observación3.24.2 Oct10 no acredita disponibilidad actual. No nuevos
intentos de CDN403 sin causa ni bloquear Rust común porlatest; no Dockerhost.

Diff CI-only sobre remoto536181b, cinco archivos sin backlog; publicación futura
puede tener SHA nuevo manteniendo árbol/padre. expected_sha siempre real publicado,
no hardcode ni referencia circular. No publicar hasta aprobar permiso mínimo y
confirmar perfil/runtime. Contrato para allowlist y evidencia acompañan diff.
