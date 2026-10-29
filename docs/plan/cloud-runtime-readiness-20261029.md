# Continuación exclusivamente Cloud — 29/10/2026

## Diagnóstico observado, separado de la configuración editable

La nueva herramienta soportada `cloud_environment.environment_status` informa
para la instancia de esta tarea: `observations_current=true`, fase `running`,
revisión observada2 igual a revisión2 y política HTTP `mode=disabled`,
`state=enforced`. El archivo no secreto `/etc/codex/network-policy.json`,
versión1, coincide: política restricted, `egress_rules=[]`; no VPN ni grants TCP.
No se modificó ese archivo: editarlo no concede acceso.

Esto establece que la instancia actual no tiene destinos HTTP de usuario
permitidos. Los CONNECT403 anteriores son coherentes con esa política. No se
reintentaron las URLs. No hay un fallo reciente de otro endpoint que diagnosticar
por analogía. El error `tools/list ... network` del helper de Library sigue
separado: no se conoce su respuesta HTTP ni se inició otra subida. Las llamadas
nativas de apps y la política de comandos son mecanismos distintos.

Rust/Cargo/rustup/rustfmt/Clippy siguen ausentes del PATH. GCC, Python, Git y
pkg-config están disponibles. Son dos bloqueos concretos: red deshabilitada y
toolchain/cachés sin preparar. La lectura describe esta instancia, no la última
configuración editable ni el estado de la tarea original de configuración.

## Preparación mínima en la tarea original

Conservar `01a18023-8773-7730-99a5-29a93fe2c028`, comprobar que edita la
configuración fuente de esta instancia y usar su flujo soportado de cambios y
revisión del usuario. Esta tarea de desarrollo no tiene una operación para editar
esa configuración y no solicita escalación de shell ni permisos alternativos.

1. Revisar acceso HTTP restringido a `static.rust-lang.org` e `index.crates.io`
   (destinos que recibieron403), y a `sh.rustup.rs` y `static.crates.io`
   (bootstrap y crates; no probados aquí). Mantener proxy y CA heredados. No
   habilitar todo Internet, cambiar endpoints ni inferir acceso de una variable.
2. Preparar rustup oficial y Rust1.99.1 host `x86_64-unknown-linux-gnu` en un
   directorio privado del entorno, con `rustfmt` y Clippy. No apt/sistema,
   Dockerfile completo, LLVM opcional, GnuCOBOL, BPF, Db2 u Oracle para este corte.
   Registrar CARGO_HOME, RUSTUP_HOME y PATH en la configuración persistente.
3. Cuando el flujo autorizado confirme acceso, preparar las dependencias exactas
   de `rpg_frontend/Cargo.lock` y `Cargo.lock`, conservando sus bytes. El primero
   contiene11 paquetes de registry y el segundo296, con solapamiento. Instalación
   de Rust sola no acredita cobertura offline. No `cargo update` ni cambio de pins.
4. Comprobar en setup versiones/host/componentes y después seleccionar el runner
   existente para una tarea de desarrollo Cloud que tenga esa preparación.

Comandos de preparación después de que rustup oficial exista y el acceso haya
sido autorizado por el flujo de configuración; **no ejecutados en esta tarea**:

```sh
rustup toolchain install 1.99.1 --profile minimal --component rustfmt --component clippy
cargo +1.99.1 fetch --locked --target x86_64-unknown-linux-gnu --manifest-path rpg_frontend/Cargo.toml
cargo +1.99.1 fetch --locked --target x86_64-unknown-linux-gnu --manifest-path Cargo.toml
```

No se ejecutan bajo la política actual `disabled/enforced`. Antes de cualquier
instalación se requiere evidencia de la configuración aplicada, no sólo un draft
guardado. Si falla una descarga, conservar el error y detenerla; no usar rutas
alternativas. La propia preparación registra sus comprobaciones oficiales.

## Preservación y traslado entre tareas Cloud

El candidato previo63df4591, árbol0a5f3c827164b2d790f3f63fbb75c6b327040c36,
permanece en la historia y en los artefactos canónicos. Se agregan sólo pruebas
unitarias: clave CHAR después de otro campo con rechazo de bytes no ASCII/control,
y READ por clave en Context2 sin ejecutar SQL. El decoder/callback de producción,
parser, bridge y adaptador siguen idénticos a63df4591. Las pruebas Rust nuevas o
ampliadas no se compilaron ni ejecutaron.

Se repitió el auditor estático sobre los cambios: cuatro pares fuente/config,
declaraciones ABI1/2 y bridge sin cambios y cuatro verificaciones C syntax-only.
No se produjeron ni ejecutaron módulos. `git diff --check` y sintaxis Bash del
runner se comprobaron; no se presenta esto como PASS funcional Rust.

La ruta independiente del canal de archivos es el delta textual completo desde
737bbdc8, entregado como contexto autorizado a una futura tarea de desarrollo
Cloud. Se verifica su SHA256, blobs/archivos y árbol reconstruido antes de probar;
no requiere publicar código ni trasladar el archivo grande. Los artefactos
anteriores se conservan. Library sigue bloqueada y no se reintenta ni se cambia
su ruta. Ninguna ruta `/workspace` se presume accesible desde otra VM.

Republish prepara el entorno reutilizable para tareas futuras; no transforma
automáticamente esta VM. No existe una prohibición global de futuras tareas de
desarrollo Cloud: lo que no se reemplaza es la tarea de configuración original.
No se crea una tarea o entorno nuevo en este trabajo. No se usa Andrex.

DELETE conserva el bloqueo de contrato primario IBM i, independiente de Rust.
F09, recuperación instalada, ocho cambios del Cloud anterior, ramas permanentes,
PR17, software factory, motores reales, CI y despliegue conservan sus límites.
