# Policy loader

**Waimanu Linux® distribution**

The loader attaches the eBPF LSM hooks and records their status. Full mode
requires kernel BTF, BPF LSM support and permission to load the program.
The catalog must be idle while the loader registers its contents.

From the repository root, query the current status without attaching hooks.

```sh
cargo run --locked -p l400-loader -- --status
```

Use `--help` to inspect the startup options. The `--once` mode attaches
and then detaches the hooks. Use a dedicated service account for
`--service-uid`. See the [kernel requirements](../docs/KERNEL.md).

Linux® is the registered trademark of Linus Torvalds in the U.S. and other countries.
