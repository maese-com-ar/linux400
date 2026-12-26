# Linux/400 native RPG example

The build script generates Rust modules from RPG fixtures in `OUT_DIR`.
The example links the generated code with record bindings and the display
and printer models.

Run from this directory with Rust, a C11 compiler and `ar` available.

```sh
cargo run --locked
cargo test --locked
```

The tests cover native record access, SQL plans and calls from C.
The [COBOL caller](tests/cobol/) has a separate toolchain check.
