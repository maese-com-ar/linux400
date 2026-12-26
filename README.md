# Linux/400

Linux/400 is a multiuser Linux system with a text console, an object catalog,
job queues, program compilers and transactional data services. It includes
an order-entry application and tools for backup, recovery and signed updates.

**Status** — [0.3.0-alpha.1](docs/plan/preview-0.3.0-alpha.1.md) is a private
preview. Check the [verified scope](docs/PROJECT.md) before installing.

## Quick start

From the repository root on Linux, install Rust through rustup and a native
C toolchain. The repository pins the Rust version.

```sh
cargo build --locked -p l400 -p clc
cargo test --locked -p l400-ptf-create
```

These commands build user-space components and run a local test. They do
not install a system or require a kernel policy.

## Documentation

- [Build and test](docs/DEVELOPMENT.md)
- [Install and operate](docs/OPERACION.md)
- [Run the SSH container](docs/CONTAINER.md)
- [Use the console](docs/CONSOLE.md)
- [Documentation index](docs/README.md)
