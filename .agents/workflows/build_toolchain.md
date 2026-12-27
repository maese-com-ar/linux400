---
description: Build the Linux/400 runtime and native CL compiler
---
# Build the user-space toolchain

**Waimanu Linux® distribution**

Run from the repository root with the [development prerequisites](../../docs/DEVELOPMENT.md).

```sh
cargo build --locked --release -p l400 -p clc
./target/release/clc --help
```

If `CARGO_TARGET_DIR` is set, use its `release` directory instead.
The kernel policy has a separate build.

Linux® is the registered trademark of Linus Torvalds in the U.S. and other countries.
