# READ COBOL recuperado y validación Cloud — 29/10/2026

## Integridad y rama

La Page privada `page_a5a932c3a2308191b8c9628f52d59641` entregó el adjunto
canónico mediante `read_page_reference`, con `text_representation=source`.
Se reconstruyeron sus bytes UTF-8 sin conversión: 49.282 bytes, LF final,
SHA256 `2954352c1d6807226d7fb043f9157ab141345019f4edde422b7653953fa5ee5b`.
No se usó una URL inventada ni se supusieron paths de otra VM.

El checkout inicial `work` conserva `07226f9723f18c8327e992be8f1ae3f6d02a1912`.
Un fetch HTTPS normal del repositorio autorizado obtuvo el commit original
`737bbdc8020b17c60a9e330224425558c6c4988b`, árbol
`555350458aa5b70b3793e5637fc35433708a90a5`. `ls-remote --heads` confirmó que
es también el tip actual de `wip/cloud-f05-writers-2026-10-08`.
`main`, `develop` y `testing` conservaron sus tips publicados.

En un worktree nuevo y una rama exclusivamente local se comprobaron
`git apply --check`, `git diff --cached --check` y el árbol completo
`2eab43ba27eba6aa78e11d5d62ee420767f4a2fd`, idéntico al candidato recuperado.
El commit local de recuperación es `4dad4769910e12aa0fd402fbcb7818bc82abda3e`.
La metadata del commit es nueva; no se presenta como el commit original
`affdb478a9c31103ca9519851e794a652483fba2`.

## Capacidad real y resultados

El runtime Cloud informa `running`, observaciones actuales y política restringida
aplicada con preset de gestores de paquetes. El snapshot local concuerda y no
configura VPN ni grants TCP. No se usaron la variable SSH heredada ni secretos.
El setup instaló Rust en un directorio privado; cargar su `env.sh` selecciona
Rust 1.99.1 (`58cf8f9c3`, 13/10/2026), con Cargo, rustfmt y Clippy instalados.
No se instalaron herramientas ni se modificaron controles o permisos.

El runner recuperado se ejecutó con `CARGO_NET_OFFLINE=true`, un job y las
opciones originales `--locked --offline --no-default-features`:

| Paso | Resultado actual |
| --- | --- |
| Versiones, diff y formato focalizado | PASS. |
| Auditor estático | PASS: cuatro pares fuente/config, ABI1/2 y bridge idénticos a la base, cuatro comprobaciones C syntax-only. |
| Tests frontend `cobol_records` | BLOQUEADO antes de compilar: falta `serde_json 1.0.154` offline; salida101. |
| Tests caller `cobol_records::tests`, intento independiente | BLOQUEADO al resolver el workspace: falta `psm` en el índice local, requerido por `pest 2.9.4` vía TUI; salida101. |
| Clippy frontend/caller del runner | No ejecutado: el runner se detuvo ante el primer fallo. |

No hay PASS funcional Rust del candidato ni `FOCUSED_CHECKS_OK`.
Los logs basales del setup acreditan530 pruebas sobre el checkout anterior;
no acreditan esta WIP ni los lockfiles actuales.

El inventario de archivos `.crate` encuentra tres ausentes entre los11 paquetes
de registry de `rpg_frontend/Cargo.lock`: `serde_json 1.0.154`, `syn 3.0.9` y
`unicode-ident 1.0.27`. En `Cargo.lock` encuentra73 ausentes entre296. Esa última
cifra incluye plataformas/features opcionales y no significa73 dependencias
necesarias para los tests seleccionados. El inventario tampoco certifica la
cobertura del índice; el error `psm` es evidencia independiente.
Ambos lockfiles permanecen idénticos a la base.

## Acción pendiente y continuación

La preparación Cloud debe completar la caché para los lockfiles de la WIP
publicada, no para main antiguo. El contrato del runner exige trasladar ese
bloqueo a la tarea de configuración: no se retiró `--offline` ni se intentaron
descargas desde esta tarea. Los comandos previstos para esa preparación son:

```sh
cargo +1.99.1 fetch --locked --target x86_64-unknown-linux-gnu --manifest-path rpg_frontend/Cargo.toml
cargo +1.99.1 fetch --locked --target x86_64-unknown-linux-gnu --manifest-path Cargo.toml
```

Después, repetir el runner en un directorio de evidencia nuevo, preservando
el intento fallido. Sólo tras las pruebas y revisión pertinentes se evalúa
integración/publicación en la WIP existente con destino develop. Esta tarea
no publicó refs ni abrió PR, no movió ramas permanentes y no hizo deploy.

La revisión del delta confirma que READ5 decodifica sólo RECORD KEY y que
WRITE6/REWRITE7 conservan la decodificación completa. El adaptador consume
únicamente la clave para CHAIN; parser, bridge y ABI no cambiaron. Es revisión
de fuente, no ejecución. DELETE sigue rechazado; no se retomaron fuentes IBM
previamente denegadas ni se inventó su contrato. F09, motores reales,
integración instalada y demás límites del plan vigente siguen pendientes.

Evidencia local de esta sesión: `/workspace/linux400-recovery/`, incluidos el
parche, provenance de Pages, `focused-initial/`, `caller-offline.log` e inventario
`cache-coverage.json`. Las rutas describen este Cloud, no un mecanismo de traslado
entre VM. El bundle del código se valida también mediante clon independiente.
