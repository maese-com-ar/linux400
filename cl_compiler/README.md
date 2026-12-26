# Linux/400 Control Language compiler

[clc](clc/) parses CL source and builds native programs using the C backend
by default. Use `--input` for the source and `--output` for a new program
path. A relocatable module requires both `--module` and `--entry`.

From the repository root, run the tests or inspect the compiler options.

```sh
cargo test --locked -p clc
cargo run --locked -p clc -- --help
```

See the [CL examples](../examples/cl/) and the
[CRTCLPGM command](../docs/COMMAND_MATRIX.md).
