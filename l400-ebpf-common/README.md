# Shared policy definitions

**Waimanu Linux® distribution**

The runtime, loader and eBPF programs share this `no_std` crate. It defines
object types, policy versions, counters and authority checks.

When adding a type, update `VALID_OBJ_TYPES`, catalog validation, access
rules and tests together. Match the complete type name.

Run `cargo test --locked -p l400-ebpf-common` from the repository root.
See the [kernel overview](../wiki/KERNEL.md).

Linux® is the registered trademark of Linus Torvalds in the U.S. and other countries.
