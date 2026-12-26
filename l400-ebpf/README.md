# Kernel policy

**Waimanu Linux® distribution**

The eBPF LSM hooks check access to typed objects, executable programs,
catalog names and protected attributes. They use the
[shared policy definitions](../l400-ebpf-common/).

Build from the repository root with the dedicated nightly BPF toolchain,
`rust-src`, `bpf-linker` and a BPF-capable Clang 23. Set `L400_BPF_CLANG`
to select the compiler. Keep the repository's BTF settings.

```sh
cargo +nightly build --locked -Z build-std=core -p l400-ebpf --target bpfel-unknown-none --release
```

Building the program does not attach it. See the [loader](../l400-loader/)
and [kernel requirements](../docs/KERNEL.md).

Linux® is the registered trademark of Linus Torvalds in the U.S. and other countries.
