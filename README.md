# Waimanu Linux®

<img src="branding/waimanu-linux.png" alt="Waimanu Linux logo" width="240">

Waimanu Linux is a multiuser Linux system with a text console, an object catalog,
job queues, program compilers and transactional data services. It includes
an order-entry application and tools for backup, recovery and signed updates.
Linux/400 is the internal engineering project; Waimanu Linux is the
distribution name. The published 0.3.0-alpha.1 images predate this branding.
See the [branding and compatibility policy](branding/README.md).

**0.3.0-alpha.1** is experimental. Check [public releases](https://github.com/maese-com-ar/linux400-releases/releases)
for the Full and Degraded ISO images and [Docker Hub](https://hub.docker.com/r/acastiglia/linux400)
for the SSH container. Review the [verified scope](docs/PROJECT.md) before installing.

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

Original Linux/400 code is licensed under the [Apache License 2.0](LICENSE).
Third-party components retain their own [licenses and notices](NOTICE).

[Sponsor Waimanu Linux](https://github.com/sponsors/andrescastiglia) to help
equip the [SLS and DAX research lab](SPONSORSHIP.md).

Linux® is the registered trademark of Linus Torvalds in the U.S. and other countries.
