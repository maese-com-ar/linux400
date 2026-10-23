# RPG-FREE1 compilado a código nativo

```sh
cargo test --manifest-path rpg_frontend/native_example/Cargo.toml --offline
cargo run --manifest-path rpg_frontend/native_example/Cargo.toml --offline
```

`build.rs` analiza los fuentes RPG y genera módulos Rust en OUT_DIR. Rust los
compila y enlaza antes de ejecutar las pruebas y el ejemplo. El programa de
registros usa el mismo `line_amount.rpgle`, SDK y modelos DSPF/PRTF del recorrido
interpretado; el frontend no se vuelve a ejecutar dentro de su función nativa.

También requiere `cc` y `ar` locales: compila `tests/native_call.c` con C11,
-Wall -Wextra -Werror -pedantic y lo enlaza en proceso con los exports RPG
generados. `tests/c_abi.rs` valida los buffers C resultantes mediante SDK y modelos
DSPF/PRTF reales. Las 88 comprobaciones C incluyen tipos, capacidades, contrato,
errores sin cambios parciales y alias de datos in/out permitido.

Las pruebas comparan resultados y diagnósticos de ambos motores, además de
asserts de valores conocidos. La aritmética y validación de registros son helpers
compartidos: la paridad por sí sola no demuestra semántica RPG general.

El binario de ejemplo es nativo para el host Cloud. El adaptador de argumentos C
local es versión 1, mismo target/arquitectura. No representa un *PGM catalogado,
ABI IBM/ILE, CALL instalado, SQL embebido ni aceptación ISO/full.
No necesita servicio, jobs, historial, terminal instalada o spool.

Para un consumidor C separado, generar `ordline.h` con rpg-c-bindgen y construir
la biblioteca con `cargo rustc --manifest-path rpg_frontend/native_example/Cargo.toml
--offline --lib -- --print=native-static-libs`. Compilar `tests/c_driver.c` con
el header generado, `rpg_frontend/include/l400_rpg_v1.h`, el archivo
`libl400_rpg_native_example.a` del target y las bibliotecas nativas que informa
Rust. No copiar flags de otra arquitectura. El driver ejecuta el mismo fixture
C y una llamada directa; la evidencia D07AU registra los comandos exactos Cloud.
