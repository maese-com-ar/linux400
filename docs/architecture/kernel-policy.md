# Kernel policy and platform status

**Waimanu Linux® distribution**

The [shared contract](../../l400-ebpf-common/src/lib.rs) defines version
`v2.9`, 25 hooks and 21 object type tags. Keep their order stable because
the policy uses those indices in counters. `*MODULE` has index 19 and `*MENU` has index 20. Only
`*PGM` can be executed directly. Extend the shared list and both sides of
validation together.

## Boot sequence

1. On a Full installation, the supervisor imports the configured ZFS pool
   by GUID and recorded device. It checks `xattr=sa` and mounts the catalog
   before starting the loader. The supported platform needs kernel 6.11 or
   later, BTF, BPF LSM and delegated cgroups v2 controllers. A Degraded
   installation reports its reduced protection explicitly.
2. [The loader](../../l400-loader/src/main.rs) takes the same root lock
   used by the runtime while [indexing the catalog](../../l400-loader/src/catalog.rs)
   and attaching the complete hook set. It reads kernel layouts from BTF.
   The [relocator](../../l400-loader/src/kfunc.rs) checks the ELF and
   instructions before resolving `bpf_get_file_xattr` and
   `bpf_get_dentry_xattr`. The report identifies the original object digest.
   A missing explicit artifact or partial attachment fails the Full path.
3. [Runtime admission](../../libl400/src/service/kernel_guard.rs) verifies
   trusted status, version, hooks, service UID, catalog device and inode,
   boot, PID namespace, loader PID and process start time. A stale report
   cannot establish active enforcement. An exclusive lock protects the
   loader report. The runtime acquires the original root lock for its own
   lifetime after loader setup.
4. The service sends `L400READY1` on an inherited pipe once its resources
   and worker lock are ready. The supervisor checks the socket, pool,
   measured artifact, distinct processes and delegated controllers before
   confirming a maintenance IPL or admitting operators. The public
   [installed lease](../../libl400/src/runtime/installed.rs) at
   `/run/l400/platform-live` is refreshed every five seconds and expires
   after twenty seconds of boot time. Readers check the loader, supervisor,
   runtime and database identities against procfs.

## Decisions

| Boundary | Enforced behavior |
| --- | --- |
| Open | Preserve previous LSM denials. Untagged files follow native rules when absence of the tag is established. Unknown tags, missing required metadata or malformed authority projections deny access. |
| Read and write | Require `*USE` for reading and `*CHANGE` for write, append or truncate. Resolve owner, UID, strongest matching GID and public authority in that order. The parser checks the entire projection up to 4,096 bytes. |
| Execution | Require `*PGM` with exact attribute `C`, `CL` or `ELF` and permission to use it. Type checking does not verify an application's signature. |
| Metadata | Reserve reads and mutations of `user.l400.*` to the configured service UID, including descriptors and as-yet untagged objects. Ownership or UID 0 alone grants no exception. |
| Namespace | Protect tagged sources, replacement targets, exchange renames, links and both parents. Creating an untagged child under a cataloged directory still needs the service. |
| Handles | Bind each allowed open to the credentials and object generation. Check permission, descriptor receipt, locks, ioctl and truncation against that decision. Invalidate it on reserved metadata changes. Regranting the same authority does not revive a stale descriptor. |
| Mapping | Deny ordinary client mappings of cataloged files. Permit the reviewed executable load. The policy cannot recall delivered bytes, running images or preexisting mappings. |

[The registry](../../l400-ebpf/src/registry.rs) keys entries by device and
inode. The loader walks without following symlinks. The hook reserves a slot
before assigning a type and fails closed at 65,536 entries. Successful tag
removal releases the reservation. Final disposal of an unlinked inode checks
the instance before removing the mark. Evicting a linked inode preserves it.
A failed change can leave a restrictive entry until index reconstruction.
If attribute access fails, exhaustive absence is trustworthy only under the
verified, private, single mounted catalog with no aliases or inner mounts.
Unknown state stays restricted.

See [hook dispatch](../../l400-ebpf/src/main.rs),
[credential access](../../l400-ebpf/src/access.c) and
[open-file decisions](../../l400-ebpf/src/handles.rs).

## Loss of protection and checks

`l400-loader --status` reads the effective state. A lost loader yields
`phase=lost`. The runtime rechecks while accepting connections and executing
commands. It cancels data queue waits and SQL requests, closes sessions and
exits on loss. Pending transactions roll back. Already committed effects
remain. Expired public status makes the display conservative. Failed renewal
stops the protected installation. The [support report](../../scripts/runtime/l400-support-report.sh)
checks the live report, hook set and version. Keep it synchronized with the
shared constants.

`scripts/test/test_kernel_policy_vm.py` checks the isolated kernel, including
invalid tags, revocation on open handles, group decisions, catalog indexing,
duplicate loaders, forced loss and interrupted waits.
`scripts/test/test_platform_support_status.py` checks status interpretation.
`scripts/test/test_installed_kernel.py` links the installed evidence to its
kernel and guest disk. Compilation, diskless policy tests and installed
[qualification](installed-capacity.md) establish different properties.

Linux® is the registered trademark of Linus Torvalds in the U.S. and other countries.
