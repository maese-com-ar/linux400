# Frontend RPG libre y bindings de registros

`l400-rpg-frontend` compila el perfil explícito RPG-FREE1 a un AST tipado y lo
evalúa en memoria. Incluye declaraciones CHAR/PACKED/IND, estructuras QUALIFIED,
INZ literal, asignaciones, cálculo decimal exacto y condiciones. No genera un
ejecutable RPG nativo ni registra programas en Linux/400.

```sh
cargo test --manifest-path rpg_frontend/Cargo.toml --offline
cargo test --manifest-path prtf_compiler/Cargo.toml --offline --test logical
cargo run --manifest-path rpg_frontend/Cargo.toml --offline --bin rpg-check \
  < rpg_frontend/examples/line_amount.rpgle
cargo run --manifest-path rpg_frontend/Cargo.toml --offline --example rpg_records
```

El programa [.rpgle](examples/line_amount.rpgle) transforma registros DSPF/PRTF
reales mediante RecordAdapter, rechaza cantidades negativas y calcula los
importes. Los renderizadores existentes generan dos páginas de pantalla e informe
con total 9999999899000000.21. CHAR se rellena con espacios hasta su longitud.

Bindings y ejecución son estructurales, sin servicio, CALL instalado, jobs,
historial, terminal o spool. SQL embebido, formato fijo, procedimientos, bucles,
arrays y operaciones de archivo siguen pendientes; se rechazan explícitamente.
[Contrato, límites y evidencia](../docs/architecture/D07AS-rpg-record-frontend.md).
