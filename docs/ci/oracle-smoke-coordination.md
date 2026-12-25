# Oracle Linux400 — propuesta de smoke sin publicar/ejecutar

2026-10-12. GitHub leído: main07226f9723f18c8327e992be8f1ae3f6d02a1912,
PR17 OPEN/draft, WIP46591442374890f51c1eccbec004c96b82fe042d. Backlog local
754094ddb501a49b1331a2e9d86fa51217b8e55f:33 commits no publicados. No publicar
HEAD local ni bundle completo para activar este smoke.

## Plan y vía de activación

Se reutiliza `.github/workflows/setup-branch-protection.yml`, ID259395659 activo y
con workflow_dispatch ya en main. Su versión WIP reemplaza todos los jobs de
protección por un único smoke. Main/develop/testing no cambian. **Nunca dispatch en
main ni sin --ref:** main conserva el workflow original de cambios de protección.
No depender de que un nuevo workflow_dispatch en rama aparezca en default.

Commit de infraestructura aislado: único padre WIP remoto4659144, sólo workflow,
este documento y test. Backlog conservado en rama local y bundles, sin reset/rebase
ni otra rama de trabajo. Referencia refs/archive es local y no se publica. Antes
de cualquier publicación autorizada, comprobar tip remoto/PR/padre/path allowlist;
si el remoto cambió, detenerse y revisar sin force-push ni pérdida de historia.
No publicar HEAD completo. La referencia remota única WIP recibe sólo el commit
isolado por fast-forward, siempre después de autorización del coordinador.

Ese commit aislado lleva `[skip ci]` para evitar tests/ISO hospedados al sincronizar
el PR con este cambio sólo de infraestructura. No deshabilita workflows/tests ni
acepta gates; checks omitidos pueden quedar Pending. Workflow_dispatch no es uno
de los eventos excluidos por ese marcador. No usarlo para publicar funcionalidades.

Coordinador global debe verificar propietario, runner online/idle, ambos labels
oracle-linux400 e infra-prepared, aislamiento de forks y turno global. API runners
403 aquí, sin retry/bypass ni cambios de credenciales/permisos; labels y disponibilidad
no se dieron por verificados. Concurrency YAML es por repo, no lock entre proyectos.

Tras autorización, publicación aislada y revisión exacta del archivo/ref/SHA en
GitHub, congelar escrituras a WIP durante activación. **Comando propuesto, NO ejecutado:**

```bash
gh workflow run 259395659 --repo andrescastiglia/linux400 \
  --ref wip/cloud-f05-writers-2026-10-08 \
  -f confirmation=oracle-smoke-reviewed \
  -f expected_sha=REVIEWED_INFRASTRUCTURE_ONLY_SHA
```

Reemplazar placeholder por SHA aislado completo, nunca754094d/HEAD del backlog.
Actor y triggering_actor deben ser andrescastiglia; otro maintainer/bot queda skipped.
No ampliar allowlist o credenciales para evitarlo. La vía documentada no demuestra
acceso de escritura actual ni ejecución: ambas esperan coordinación y evidencia.

## Diff y validación

Sólo workflow_dispatch, confirmación default not-ready, SHA obligatorio, gate de
repo/owner/actor/rerunner/ref/SHA antes de runner. Runs-on sólo labels personalizados;
permissions vacío, sin secrets/id-token/actions/checkout/install/sudo/Docker/deploy.
Bash sin perfiles/BASH_ENV, timeout2min; input en env y regexhex40, fuente workflow
igual a SHA esperado. Sólo comparaciones, uname-m y printf de repo/run/attempt/job/
SHA/workflow/arquitectura; no se ejecuta un worktree previo ni se vuelca entorno.

Exige Linux/ARM64 y máquina aarch64/arm64. Producto sigue x86_64-unknown-linux-musl.
Esto prueba ejecución del workflow del repo, no producto/rootfs/ISO/kernel/root,
ni sustitución de arquitectura. Oracle no se certifica con mocks locales.

`python3 scripts/test/test_oracle_smoke_workflow.py`: PyYAML BaseLoader, schema/gates,
bash-n y shell en env mínimo con uname ARM simulado; rechazos por PR/fork/actor/ref/
confirmación/SHA/inyección/x86/OS. PyYAML ya disponible en cloud; no se instala ni
se ejecuta este test en Oracle. Actionlint no instalado/motor GitHub no ejecutado.
Sin builds Rust/ISO para este bloque. Difusión/publicación/dispatch siguen pendientes.

Fuentes primarias: [dispatch manual/ref](https://docs.github.com/en/actions/how-tos/manage-workflow-runs/manually-run-a-workflow),
[API](https://docs.github.com/en/rest/actions/workflows#create-a-workflow-dispatch-event),
[skip workflows](https://docs.github.com/en/actions/how-tos/manage-workflow-runs/skip-workflow-runs).
