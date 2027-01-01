# Waimanu Linux® distribution

<img src="branding/waimanu-linux.svg" alt="Waimanu Linux® distribution logo" width="384">

The distribution provides a multiuser text console, an object catalog,
job queues, program compilers and transactional data services. It includes
an order-entry application and tools for backup, recovery and signed updates.
Linux/400 is the internal engineering project. The published
0.3.0-alpha.1 images predate this branding.
See the [branding and compatibility policy](branding/README.md).

**0.3.0-alfa.3** is experimental. Check [public releases](https://github.com/maese-com-ar/linux400/releases)
for the Full and Degraded ISO images and [Docker Hub](https://hub.docker.com/r/acastiglia/linux400)
for the SSH container. Review the [verified scope](wiki/PROJECT.md) before installing.

[![Waimanu Linux analysed by DistroScope](https://www.distroscope.com/badge/waimanu-linux/analysed.svg?lang=en&style=cims)](https://www.distroscope.com/en/distro/waimanu-linux/)

## Quick start

From the repository root on a Linux host, install Rust through rustup and a native
C toolchain. The repository pins the Rust version.

```sh
cargo build --locked -p l400 -p clc
cargo test --locked -p l400-ptf-create
```

These commands build user-space components and run a local test. They do
not install a system or require a kernel policy.

## Documentation

[Complete System Reference & Operating Guide](https://waimanu.maese.com.ar/)

- [Build and test](wiki/DEVELOPMENT.md)
- [Install and operate](wiki/OPERATIONS.md)
- [Run the SSH container](wiki/CONTAINER.md)
- [Use the console](wiki/CONSOLE.md)
- [Project wiki](wiki/Home.md)
- [AI transparency](AI-DISCLOSURE.md)

Original Linux/400 code is licensed under the [Apache License 2.0](LICENSE).
Third-party components retain their own [licenses and notices](NOTICE).

Help equip the [SLS and DAX research lab](SPONSORSHIP.md) through
[GitHub Sponsors](https://github.com/sponsors/andrescastiglia) or
[Patreon](https://patreon.maese.com.ar).

Linux® is the registered trademark of Linus Torvalds in the U.S. and other countries.
