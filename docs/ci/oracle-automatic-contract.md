# Proposed automatic ARM64 native qualification

2026-10-12. Supersedes the earlier all-platform-blocked proposal. Not activated;
no live workflow changed. This native profile does not complete the CI migration.

## Event, context and admission

Proposal: docs/ci/proposals/oracle-auto-ci.yml. Intended registered path:
.github/workflows/oracle-auto-native.yml; no workflow ID exists yet. Workflow name
Linux400 Oracle ARM64 native qualification; job ID oracle-native; visible context
Oracle ARM64 native checks (no product gates). This deliberately does not replace
Tests + smoke or ISO/full required contexts.

Only push in andrescastiglia/linux400 by actor and triggering_actor
andrescastiglia; deleted=false; exact refs develop, testing, main and the sole
wip/cloud-f05-writers-2026-10-08. No PR/fork triggers. Labels oracle-linux400 and
infra-prepared; contents:read, pinned checkout without credential persistence.
One final SHA per substantial batch; no push+PR duplication. Proposed60-minute
budget must be qualified in the existing1.5CPU/2GiB child, no quota increase.

scripts/ci/oracle_ci_selector.py is a pure selector. The coordinator must run its
reviewed copy before runner assignment/setup, using verified GitHub metadata and
an immutable root-reviewed manifest, never an untrusted repository's selector or
self-supplied approval. Reviewed contract binds workflow_path plus workflow_blob,
driver_blob, selector_blob and rust_version_blob (Git blob IDs), revision linux400-auto-native-v1,
and platform gate arm64-native-ci=qualified. Event/ref/actor/source SHA/run ID,
attempt/job and revision are validated. Eligibility returns a candidate binding,
requires_global_lease=true and runner_assignment_allowed=false. It does not
allocate a runner, acquire a lease, or authorize promotion. Caller must enforce
lease and deduplication before assignment, across all three repositories. GitHub
concurrency is supplementary; a hook after runner setup is insufficient.

Selector CLI consumes JSON on stdin with request and reviewed objects; outputs
JSON, exit0 for candidate,78 for denial. request fields:
event,repository,owner,actor,triggering_actor,deleted,workflow_path,job,revision,
ref,source_sha,run_id,run_attempt,workflow_blob,driver_blob,selector_blob,rust_version_blob.
The last field identifies the regular file `scripts/ci/rust.version`.
Older reviews without this field cannot qualify a changed toolchain.
run_id/attempt are positive decimal strings, deleted is JSON false, SHA/blobs
lowercase40hex. reviewed fields: revision,workflow_path,the four blob IDs,gates.
The coordinator must resolve actual immutable workflow, driver, selector and Rust version blobs at
the event source SHA, compare the approved revision and enforce the returned exact
binding. All source code executed remains governed by the trusted-push policy.

## Executable native profile

Entry: bash scripts/ci/oracle_auto_ci.sh SOURCE_ROOT SOURCE_SHA SCRATCH.
Environment: ORACLE_CI_SANDBOX_CONTRACT and ORACLE_CI_ROOT_MANIFEST_REVISION both
linux400-auto-native-v1; absolute CARGO_BIN/RUSTC_BIN for private Rust 1.101.0;
ORACLE_CI_PLATFORM_MANIFEST absolute read-only injected manifest, root-owned,
non-symlink, not group/world writable, same revision and arm64-native-ci=qualified.
No other platform qualification is required to run native checks. Missing native
qualification fails78 before Cargo. This filesystem check is defense in depth,
not a replacement for coordinator admission before setup.

Requires non-root Linux ARM64, Python3, Git, rustfmt/Clippy, offline locked Cargo
sources and toolchain, C compiler/libc headers/linker for native smokes, writable
scratch and isolated process/socket/PTY facilities. Native loader smoke remains
userspace/mocked; no root/kernel certification. No sudo, privileged Docker,
credentials, kubeconfig, host permissions or proc visibility changes requested.
Platform must qualify scratch capacity/runtime within existing resource limits;
no dependency downloading is implicit in this offline profile.

Single-job grouped commands:

    cargo fmt --all -- --check
    cargo clippy --offline --locked -j1 -p l400 -p clc -p c400c -p cob400c -p os400-tui -p l400-ebpf-common --all-targets -- -D warnings
    cargo test --offline --locked -j1 -p l400 -p clc -p c400c -p cob400c -p os400-tui -p l400-ebpf-common -- --test-threads=1
    cargo build --offline --locked -j1 --workspace --exclude l400-ebpf --lib --bins --examples

Also selector, cache, ISO boot-protocol and terminal unit tests, live-demo checks,
objects/toolchain/workload/loader-mode/support-profile smokes and actual native
TUI PTY test. ISO protocol unit tests do not imply an ISO/boot pass. Artifacts use
SCRATCH/native-target, CARGO_INCREMENTAL=0, CARGO_BUILD_JOBS=1,
CARGO_PROFILE_DEV_DEBUG=0, CARGO_NET_OFFLINE=true. Smokes use
L400_TEST_PREBUILT=1 and the exact compiled bin directory, avoiding rebuilds.
Success emits SCRATCH/native-profile.json with profile arm64-native-ci, source SHA,
revision, status passed, promotion_allowed=false and all product gates pending.
Evidence retention/retrieval must be qualified by the coordinator; no upload
permission or Actions artifact upload is assumed.

## Pending product gates and safe integration

native-runtime-postgresql, cross-x86_64-musl, rootfs-iso-x86_64, boot-x86_64 and
full-enforcement remain pending in native output even if the platform manifest
claims other qualifications. Missing cross/rootfs/boot/full adapters no longer
block native checks and are never executed or marked passed here.

Existing develop/PR/main-testing product workflows and required contexts remain
untouched. Do not retire them or substitute this bounded context to permit a
promotion. Complete migration still requires x86_64-musl sysroot/linker, exact
Alpine/ISO inputs and retention, real x86_64 guest/QEMU/runtime/PostgreSQL tests,
BPF build coverage and separately qualified full enforcement, with per-SHA
proof. ARM success cannot substitute for any of those gates.

Protection GET main/testing/develop returned403 Resource not accessible by
integration: read-only limitation only, no bypass or rule change. Coordinator
must inspect existing required-context mapping with its authorized access before
cutover. Current deliverable is the selector/profile diff ready for platform
qualification, not activation or product acceptance.

## Integrated candidate and manual qualification before automatic activation

Published infrastructure baseline e0695a8faf3a2d1a90f69f1e4516d99e5caa69db was
fetched read-only and merged into the sole local WIP. Merge left the tree exactly
unchanged:03f601f1163272489150592505dff6142f93c768. Subsequent changes are CI-only;
functional source and D05AG evidence are reused, without routine recompilation.
Existing product workflows remain byte-identical to that remote baseline.

Manual workflow reuses .github/workflows/setup-branch-protection.yml, already
registered (historical ID259395659), workflow_dispatch only. Keeps its original
oracle-rust-native/four-test option. New oracle-native job requires confirmation
linux400-arm64-native-reviewed, expected_sha equal to github.sha, same exact WIP,
owner/actor checks, and workflow SHA equal to source SHA. Default not-ready means
neither qualification starts accidentally. Root admission/global lease still must
precede runner assignment. No dispatch or publication is performed here.

The pure selector now also accepts workflow_dispatch only on the sole WIP and
MANUAL_WORKFLOW path, with confirmation linux400-arm64-native-reviewed and
expected_sha matching source_sha. Reviewed manifest's workflow_path/blob must
match this manual workflow, not the automatic proposal. Push mode retains its
separate intended oracle-auto-native.yml path. Neither mode grants assignment.

Before any publication, the host can recover the candidate bundle to an isolated
workspace, verify SHA/blobs/lockfile against the review inventory, admit a manual
qualification through its coordinator and invoke the same entry script directly
in the approved child. GitHub dispatch is not necessary for that local-to-Oracle
qualification. Direct host qualification uses the coordinator's own verified admission record;
the GitHub-event selector must not be fed invented GitHub IDs for a direct run.
If using GitHub dispatch later, actual verified GitHub run/attempt IDs are mandatory. Automatic push
proposal remains outside .github until separate coordinator approval.

Host readiness/cache checklist:

- Actual private Cargo/rustc 1.101.0 absolute binaries, matching cargo-clippy and
  rustfmt in the private bin directory. Driver exports RUSTC and prepends that
  bin directory; host Rust unchanged. Offline source registry/git dependencies
  and toolchain components must cover the candidate Cargo.lock/workspace; no
  network fallback. CARGO_NET_OFFLINE=true applies to subprocesses too.
- Native ARM64 C compiler, libc headers/linker for compiler/demo smokes. Default
  CL backend is used; optional LLVM backend is not qualified by this profile.
- Source checkout clean and exact; scratch capacity sufficient within existing
  2GiB/1.5CPU child. Test full profile once to measure peak disk/time/resources;
  do not infer from the old four-test pass. Cache key must include ARM target,
  Cargo.lock, Rust 1.101.0, profile flags and sources; never reuse x86 product outputs.
- Grouped workspace userspace libs/bins/examples including libl400.a, l400cmd,
  l400-dds/runtime/session/bootstrap, sbmjob, clc/c400c/cob400c, loader, TUI and
  objects/workload examples. Five smokes validate presence and use prebuilt paths.
  Toolchain smoke requires actual native C compile/link/execute. Loader/support
  tests remain userspace contract checks, not kernel/full evidence.
- Isolated writable temporary roots, xattrs as exercised by demos, Unix sockets,
  process execution, setsid/controlling PTY and zero-size TUI observation. Qualify
  these within sandbox policy; no permissions/proc/host changes implied.
- Retain stdout/stderr, exit statuses, native-terminal.json and native-profile.json
  plus source/blob/toolchain/input inventory under coordinator-controlled storage.
  Never treat product_gates pending/promotion_allowed false as product success.

Integrated diff and immutable blob inventory are delivered as local evidence.
Only after a real host qualification and coordinator decision should one final
coherent source SHA be published. No credentials/security/branch rules changed.
