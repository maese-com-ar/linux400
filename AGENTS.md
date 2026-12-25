# AGENTS.md - Linux/400 Development Guide

## Project

Linux/400 is an OS/400-style object model on Linux backed by ZFS xattrs, an eBPF LSM, and an authenticated local runtime. Direct `*FILE`/`*DTAQ` APIs use sled; the configured PostgreSQL service shares SQL and record transactions. Refer to:
- `docs/KERNEL.md` for the project vision and target experience
- `docs/PROJECT.md` for current implementation status
- `docs/plan/implementation_plan.md` for the roadmap and gap analysis
- `docs/plan/resume.md` for the latest verified checkpoint and continuation

## Workspace

- `libl400/` - Core runtime for objects, PF/LF handling, data queues, aligned I/O, and ZFS helpers
- `l400-ebpf-common/` - Shared `no_std` contract between user space and the eBPF program
- `l400-ebpf/` - Aya-based LSM program
- `l400-loader/` - Privileged loader for the eBPF program and policy status
- `cl_compiler/clc/` - CL compiler with the shared invocation grammar and optional LLVM backend
- `c400_compiler/` - C frontend that builds native `*PGM` objects
- `cob400_compiler/` - GnuCOBOL frontend that builds native `*PGM` objects
- `os400-tui/` - OS/400-style green-screen TUI

## Remote branch organization

The permanent remote branches are `develop`, `testing`, and `main`. Keep all
three. At most one additional remote branch may exist, associated with the
single active PR. Reuse the active WIP branch rather than creating parallel
remote work, backup, or recovery branches. See [docs/BRANCHES.md](docs/BRANCHES.md).

Before changing remote refs, inspect their actual tips, open PRs, worktrees,
concurrent changes, upstream configuration, and workflows at the relevant SHA.
This organization does not authorize promotion, synchronization of permanent
branch tips, PR retargeting/merging, force pushes, tags, releases, deployments,
or permission changes. Never dispatch branch-protection setup automatically.

Retire an obsolete remote ref only after proving that every commit is preserved,
that no open PR uses it, and that a complete local bundle can be independently
recovered. Record the original SHA and recovery procedure. Ask for specific
approval if deletion would cause irreversible loss. Preserve local archival
refs/bundles; they are not additional remote development branches. Do not bypass
403 responses or alter credentials/security to publish.

Current authorized workflow (Andrés, 2026-10-10 12:59 UTC): continue cloud
development, tests and coherent local commits with independently recoverable
bundles. Do not push until Actions minutes return. Keep PR 17 draft and reuse
its WIP branch when publication is authorized again; no merging or promotion.
Do not evade the deliberate zero spending budget by reruns/workflow changes.

## Build Commands

Use the latest stable Rust toolchain and stable releases of project crates,
packages and build dependencies. Verify versions against official release
metadata/registries during development; update compatible manifest pins and
lockfiles in coherent blocks, then validate important features together.
Do not interpret latest as preview/nightly. Record incompatible stable updates
with the affected component, reason, evidence and adaptation plan in
`docs/plan/resume.md`; an exception is not a completed upgrade or accepted gate.
Keep specialized eBPF toolchain requirements separate from userspace validation.
Do not update unrelated host tools or operational configuration.
When starting work on a component, run
`python3 -B scripts/dev/audit_dependency_versions.py --check-locks --output target/dependencies.json`
from the root. Check its external tools, images and OS packages against their
stable upstreams too. Review Cargo's constrained versions even when the audit
passes. Record dated evidence and outstanding exceptions in `docs/DEPENDENCIES.md`.
For the optional Berkeley DB backend, include `--berkeleydb`. Use the
[private SDK and opt-in test](scripts/README.md#berkeley-db-opcional).
For development containers, PostgreSQL test images, LLVM or bpf-linker,
also use `--native-inputs`. It checks both SDK architectures, the Rust
toolchain in Docker and the Ubuntu and PostgreSQL image digests.
For a media, installer or native Alpine component, include
`--alpine-cache <cache-dir> --media-tools` to check both minirootfs targets,
the two builder pins, both x86_64 repository indexes, native inputs, firmware and the
tools for ISO creation, VM tests and offline handover. Use the same private cache for the
offline build. Reuse a current audit for components in the
same change only if the inputs recorded in the report are unchanged.

Use targeted Cargo commands from the repository root. Plain `cargo build` pulls in `l400-ebpf` and may fail without the BPF toolchain.

```bash
# eBPF (requires BPF toolchain)
cd l400-ebpf && cargo build --target bpfel-unknown-none --release
```

`os400-tui` is now part of validated test gates; include in `cargo test -p os400-tui` runs.

## Test Commands

```bash
# Core library and toolchain
cargo test -p l400
cargo test -p clc
cargo test -p os400-tui
cargo test -p l400 test_pf
cargo test -p l400 db::tests::test_name -- --exact

# V1 demos / smoke tests
./scripts/test/test_objects_v1_demo.sh
./scripts/test/test_toolchain_v1_demo.sh
./scripts/test/test_workload_demo.sh
./scripts/test/test_loader_modes.sh
./scripts/test/test_release_rc.sh
RUN_E2E_INSTALL=1 ./scripts/test/test_release_rc.sh
```

## Lint / Format

```bash
cargo fmt --all --check
cargo clippy -p l400 --all-targets -- -D warnings
```

These are part of the rapid local gate. The full quality gate also includes `./scripts/test/test_release_rc.sh` and (for release candidates) `RUN_E2E_INSTALL=1 ./scripts/test/test_release_rc.sh`. The tree is not always baseline-clean outside the code you are touching.

## Environment-Dependent Flows

These require root and/or host setup:

```bash
sudo ./test_e2e_bpf.sh
sudo ./test_e2e_zfs.sh
./build_docker_env.sh
./run_dev_env.sh
./scripts/build/build_release_rc.sh
```

## Platform Requirements

- Kernel >= 6.11 for the eBPF LSM flow
- ZFS with `xattr=sa`
- Root privileges for loader and end-to-end flows

### Platform Profiles (from `docs/KERNEL.md`)
| Profile | Objective |
| --- | --- |
| `dev` | Local development without BPF/ZFS/root; all user-space components testable. |
| `degraded` | Installable system without full kernel enforcement; TUI/reports explicitly indicate degraded mode. |
| `full` | Active BPF LSM, BTF available, cgroups v2, `/l400` persistent with xattrs (preferably ZFS `xattr=sa`). |

## High-Level Architecture

- `libl400/` owns the authenticated service, object operations, authorities, PF/LF over sled or configured PostgreSQL, and data queues.
- `l400-ebpf-common/` centralizes policy/version constants and the valid Linux/400 object types.
- `l400-ebpf/` enforces object-type policy in the kernel.
- `l400-loader/` attaches the eBPF hooks and persists loader status for support/reporting flows.
- `clc`, `c400c` and `cob400c` produce native Linux binaries cataloged as `*PGM`; service CALL preserves the calling job and transaction.
- `os400-tui/` provides the green-screen interface for workload and system views.

## Key Conventions

### Object Types

`user.l400.objtype` is the authoritative object-type boundary. If you add a new object type, update `l400-ebpf-common/src/lib.rs` because both `libl400` validation and the eBPF allowlist depend on it.

```rust
pub const VALID_OBJ_TYPES: &[L400ObjType] = &[
    L400ObjType { prefix: *b"*PGM", name: "*PGM" },
    L400ObjType { prefix: *b"*FIL", name: "*FILE" },
    L400ObjType { prefix: *b"*USR", name: "*USRPRF" },
    L400ObjType { prefix: *b"*LIB", name: "*LIB" },
    L400ObjType { prefix: *b"*DTA", name: "*DTAQ" },
    L400ObjType { prefix: *b"*CMD", name: "*CMD" },
    L400ObjType { prefix: *b"*SRV", name: "*SRVPGM" },
    L400ObjType { prefix: *b"*OUT", name: "*OUTQ" },
];
```

### Runtime Storage Names

- PF members: `"PF_MEMBER"`
- LF secondary indexes: `"LF_IDX_<name>"`
- Data queues: `"DTAQ"`

### Auth Manifest
`user.l400.auth.manifest` stores structured authorization data with fields: profile, UID, authority, origin (`explicit`, `public`, `owner`), and version. `GRTOBJAUT`/`RVKOBJAUT` maintain both the manifest and flat format entries for runtime/eBPF compatibility.

### Workspace Notes

- `cl_compiler/clc` links against the top-level `libl400`, not `cl_compiler/libl400`.
- `l400-ebpf-common/` is `#![no_std]`; keep it limited to shared core types/constants.
- `l400-loader` expects the compiled eBPF artifact at `../l400-ebpf/target/bpfel-unknown-none/release/l400-ebpf`.
- Prefer paths relative to the current repo root. Some older scripts/docs still contain historical absolute paths.
