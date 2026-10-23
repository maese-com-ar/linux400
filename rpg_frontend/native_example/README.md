# RPG-FREE1 compilado a código nativo

```sh
cargo test --manifest-path rpg_frontend/native_example/Cargo.toml --offline
cargo run --manifest-path rpg_frontend/native_example/Cargo.toml --offline
```

`build.rs` analiza los fuentes RPG y genera módulos Rust en OUT_DIR. Rust los
compila y enlaza antes de ejecutar las pruebas y el ejemplo. El programa de
registros usa el mismo `line_amount.rpgle`, SDK y modelos DSPF/PRTF del recorrido
interpretado; el frontend no se vuelve a ejecutar dentro de su función nativa.

Las pruebas comparan resultados y diagnósticos de ambos motores, además de
asserts de valores conocidos. La aritmética y validación de registros son helpers
compartidos: la paridad por sí sola no demuestra semántica RPG general.

El binario de ejemplo es nativo para el host Cloud. No representa un *PGM
catalogado, ABI IBM/C/ILE, CALL instalado, SQL embebido ni aceptación ISO/full.
No necesita servicio, jobs, historial, terminal instalada o spool.
