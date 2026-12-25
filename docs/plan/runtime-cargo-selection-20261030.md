# Runtime con Cargo y grafo calificado — 30/10/2026

La entrada actual `l400-runtime` ya compila mediante **Cargo build real** en el
workspace CL, perfil `dev`, offline y con lockfiles intactos. El cambio corrige
la selección del grafo de build; no modifica RPG, el runtime o sus dependencias.
[Recibo](runtime-cargo-selection-20261030.json).

La selección aislada de `l400` pedía `l400_rpg_frontend-70833ab1b459092d.rlib`,
ausente. Las features superficiales de serde coincidían, pero los fingerprints
transitivos de serde_derive/syn y serde_json/memchr diferían del grafo calificado.
Conservar `clc` y su feature LLVM en la resolución, filtrando al binario runtime,
reutiliza el grafo completo existente. No se inventó ese rlib, copió una variante
a otro nombre, alteró fingerprints o sustituyó el enlace privado por un PASS.

Con las variables existentes de toolchain, target, SDK y librerías del entorno:

```sh
cargo build --manifest-path cl_compiler/Cargo.toml -p l400 -p clc \
  --features clc/llvm-backend --bin l400-runtime --profile dev \
  --locked --offline --message-format=json-render-diagnostics -v
```

[`runtime_cargo_selection.py`](../../scripts/dev/runtime_cargo_selection.py)
centraliza esa selección y valida los archivos/directorios que Cargo emite.
El consumidor debe conservarlos junto con sus hashes e identidad; `fresh` y un
archivo `.rmeta` no demuestran que el `.rlib` exista. Se registraron250 archivos
reales y16 directorios de outputs de build, además del índice LLVM existente.
Esto permite reuso y evita podar dependencias que el próximo build necesita.

TDD: un workspace sintético totalmente local falla con la selección aislada
(`false` en vez de `true`) y pasa al conservar el paquete que aporta las features.
Su otro binario contiene `compile_error!`: la prueba comprueba que sigue filtrado.
Dos pruebas adicionales rechazan un rlib ausente y paths fuera del target, y
conservan directorios generados sin repetir archivos. **Tres pruebas Python PASS**;
el test de Cargo usa su propio target pequeño y no instala dependencias.

Cargo del proyecto exit0:136 artefactos, sólo `l400-runtime` no fresh. Bibliotecas
Rust, RPG y LLVM existentes fresh; no rebuild del núcleo o compilador LLVM.
Repetición en caliente exit0,136 fresh; hash/inodo/mtime del runtime iguales.
`l400-runtime --help` exit0. ELF203.696.096B; Cargo creó su alias normal, sin
otra copia manual. El resultado califica este workspace/perfil; el workspace
raíz con su perfil distinto, release e integración de servicio siguen aparte.

Supervisor: presupuesto320MiB, mínimo inicial5,3125GiB y final≥5GiB; reserva2,
stop3 y guard original intactos. Pico muestreado203.558.912B, final5.570.838.528B
(~5,19GiB). Sin poda, descarga, nueva credencial o arranque PG/runtime. Se
preservan fuentes,13 locks,22 bundles, seis dependencias calificadas y metadata
Clippy. El nuevo runtime e índice de outputs quedan identificados para reuso.

## Próxima validación agrupada, pendiente

Se preparó una propuesta privada exacta para runtime/PG/PF/SQL/CALL CL, sin
ejecutarla. Requiere aprobación específica para retirar dos ELF antiguos
regenerables (512.864.256B físicos estimados), adquirir la imagen PostgreSQL18.6
oficial fijada y ejecutar/retirar un único fixture efímero. Los ELF antiguos son
únicos; sus fuentes/recibos se conservan, pero recompilar no promete bytes ELF
idénticos. No se amplía a otra poda ni se confunde con duplicados idénticos.

Preflight:≥5,625GiB reales antes de descargar, sin bajar el guard previo5,5GiB;
tope conjunto2,5GiB, reserva2/stop3 y final tras limpieza≥5,5GiB. Fixture≤512MiB
RAM,1CPU,256pids; PGDATA tmpfs128MiB, puerto sólo loopback, plazo total≤9min.
Root/directorios/socket nuevos privados, UID propio; contraseña admin SCRAM
sintética y passwords de jobs creados por el runtime confinados al fixture.
Ni secretos reales, persistencia de DB, downgrade de SCRAM o configuración host.

Vectores previstos: SQL tipado NULL/texto/decimal/SQLSTATE, coherencia PF↔SQL,
aislamiento de dos jobs, COMMIT/ROLLBACK y CALL CL conservando job/cursor/
transacción. Compilar un PGM propio mediante CRTCLPGM; no usar el runner integral
que fuerza crash tests o CL→C→COBOL no calificados aquí. Verificar recursos propios
antes de retirar container/imagen/secretos; imagen sin force/prune. Visibilidad
de procesos limitada: no se certifican procesos opacos ni cambian permisos.

No G06 completo, F09/crash, upgrade/restauración, aceptación C/COBOL, CI nueva,
merge o deploy. El preliminar sigue parcial. Se preserva la recuperación Git
incremental sin crear otro bundle o copiar SDK/ELF.

Fuentes primarias Cargo: [selección y filtros de cargo build](https://doc.rust-lang.org/cargo/commands/cargo-build.html)
y [unificación de features](https://doc.rust-lang.org/cargo/reference/features.html).
El comportamiento concreto se comprobó mediante TDD y el build real descrito.
