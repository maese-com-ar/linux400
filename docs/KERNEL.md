# Platform contract

**Waimanu Linux® distribution**

Linux/400 combines a typed object catalog, an authenticated service and a
character-based terminal. Operators should be able to run the application,
inspect work, manage access and recover the system without a source checkout.
The Linux host administrator is part of the trusted computing base.

## Profiles

| Profile | Purpose | Conditions |
| --- | --- | --- |
| `dev` | Local development | Test user-space contracts without kernel enforcement or a ZFS installation. Some integration tests require additional services. |
| `degraded` | Installed operation with reduced protection | Make the missing enforcement visible to operators. Retain service authorization. Verify the application and its limitations on the installed disk. |
| `full` | Installed system with active kernel policy | Require BTF, active BPF LSM hooks, cgroups v2, the service and loader checks, and persistent ZFS storage at `/l400` with `xattr=sa`. |

The project targets Linux kernel version 6.11 or later for the BPF LSM path. A kernel version
alone cannot prove hook availability, attachment or authorization. The
[loader](../l400-loader/src/main.rs) locates the policy artifact. The
[shared contract](../l400-ebpf-common/src/lib.rs) defines policy version,
hooks, supported object types and status data. Compare the effective state
shown in the console with the actual loader, service and storage checks.

## Security and persistence

- Resolve the current job, profile, library list, type and object identity
  before an operation. Keep temporary work private to its job. A path or
  caller-provided environment variable is insufficient proof of identity.
- The catalog uses `user.l400.objtype`. Authority state includes
  `user.l400.auth.manifest`. Validate the full type and applicable authority,
  including revocation. The kernel policy supplements the application checks.
- Maintain the PostgreSQL transaction boundary when a program uses record
  and SQL access together. Verify the restored journal after recovery.
  Distinguish local file storage from the configured service.
- If a required capability fails, investigate loss of protection and verify
  recovery before reporting Full again. Treat an unresolved status as
  unqualified. Record the observed failure and affected operations.

## Verification

Inspect [kernel policy](architecture/kernel-policy.md) for enforcement
boundaries. The [installed kernel test](../scripts/test/test_installed_kernel.py)
uses a qualified Full installation. Test shutdown, reboot, denied direct
access, lost protection and restoration on disposable machines. Keep
[installed results](plan/rc18-qualification.md) separate from development
checks. The current reference environment covers x86_64 UEFI under KVM.
Physical disk portability and other architectures require separate evidence.

The target interface uses 80×24 and 132×27 screens. See [console](CONSOLE.md)
for actual controls and [acceptance requirements](plan/requirements.md) for
the expected workflows. Linux/400 defines its own formats and command
semantics.

Linux® is the registered trademark of Linus Torvalds in the U.S. and other countries.
