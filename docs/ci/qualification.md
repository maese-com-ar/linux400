# Linux/400 CI qualification

## Check the contracts locally

Run from the repository root with Python 3, PyYAML, Bash and Git.

```sh
python3 -IB -m unittest discover -s scripts/test -p 'test_oracle_*.py'
python3 -IB -m unittest discover -s scripts/test -p 'test_ci_*.py'
python3 -IB -m unittest discover -s scripts/test -p test_alpine_build_inputs.py
python3 -IB -m unittest discover -s scripts/test -p test_release_version.py
```

These tests simulate runner and compiler responses, check the image cache
policy and replay terminal output. They run without a remote runner or VM.

## Inspect the CI image

Both workflows build one **Degraded** x86_64 image. The
[staging script](../../scripts/build/stage_ci_rootfs.sh) takes the full
local Alpine image ID after acquisition. It requires a fresh output
directory with the staged user-space tools. The container updates the
builder packages and installs Python before reading the version. It
mounts the inputs read-only and streams the guest files to the runner.
For an offline rehearsal, supply the verified minirootfs in the output
directory and set `L400_APK_CACHE` to the signed Alpine cache.

Check `output/kernel-version` against the sole module tree and the
initramfs name. The guest uses Alpine `linux-virt` and static BusyBox
from the same repositories. The ISO must contain a UEFI boot entry,
the staged kernel, and a single live filesystem at
`/live/rootfs.squashfs`. Extract that filesystem with `xorriso` and use
`unsquashfs -lln` to verify `bin/bbsuid` has mode `4111` and owner
`0/0`. Check both version files under `opt/l400` before starting a VM.
Keep these artifacts separate from the [two release builds](../DEVELOPMENT.md).

## Review a pull request

1. Match the tested commit and run attempt to the candidate. Check both
   `Tests + smoke` and `Build ISO`. An optional eBPF step can skip the build
   when its toolchain is unavailable.
2. Check image provenance and the ISO digest in the guest evidence. The
   [PR workflow](../../.github/workflows/pr-ci.yml) uploads the ISO for 14 days
   **before** the guest tests. An artifact can survive a failed boot.
3. Inspect the default live sign-on log and summary, then the database
   batch evidence from the second [offline guest](../../scripts/test/test_ci_iso_boot.py).
   Check each step's outcome even when logs exist. Installation, persistence,
   recovery and full kernel enforcement require separate evidence.

The [branch packaging job](../../.github/workflows/branch-packaging.yml)
builds a fresh ISO and stops after uploading it. Guest tests and release
publication are separate steps. For `testing`, expect `linux400_unstable.iso`.
For `main`, compare the filename with the output of
`python3 -IB scripts/build/release_version.py`. The artifact must keep
any preview suffix, for example `linux400-0.3.0-alpha.1.iso`. Only the
maintenance base uses the numeric version alone.

## Review a manual ARM64 job

Inspect the [manual workflow](../../.github/workflows/setup-branch-protection.yml)
at the intended ref before any authorized run. Never dispatch this filename
on an implicit or default branch. Other revisions can change branch protection.
This revision requires `wip/cloud-f05-writers-2026-10-08`, both actor checks,
the exact `expected_sha` and a job-specific confirmation. The default
`not-ready` selects no job.

| Repository owner | Job | Evidence |
| --- | --- | --- |
| `maese-com-ar` | `oracle-maese-smoke` | Unprivileged runner identity, architecture, resource limits and worker count. No checkout. |
| `maese-com-ar` | `oracle-standard-checks` | Runner checks, zero effective capabilities, exact sparse checkout and the automatic CI contract suite. |
| `andrescastiglia` | `oracle-rust-native` | The [policy harness](../../scripts/ci/oracle_rust_native_contracts.sh) checks the shared policy crate with native Rust. |
| `andrescastiglia` | `oracle-native` | The [offline driver](../../scripts/ci/oracle_auto_ci.sh) runs formatting, lint, tests, userspace builds, smoke checks and a terminal session. |

The organization jobs also check repository ID and workflow ref. Both require
one worker, `NoNewPrivs` and limits of two CPUs and 4 GiB at service and slice
level. Neither job builds the product. The two native jobs are restricted
to the personal repository.

## Native runner safeguards

Before assignment, the coordinator must verify the event and reviewed source,
isolate the non-root runner, deduplicate requests and obtain a global lease.
Workflow concurrency only serializes this repository. For the grouped profile,
the [selector](../../scripts/ci/oracle_ci_selector.py) checks the workflow,
driver, selector and [Rust version](../../scripts/ci/rust.version) against
reviewed Git blob IDs. Exit 78 denies eligibility. A successful selection
still leaves `runner_assignment_allowed` false.

Use a clean checkout at the approved commit, private scratch space and the
pinned native toolchain. The grouped driver also requires offline dependencies,
a C toolchain and a root-owned platform manifest qualifying `arm64-native-ci`.
Keep the run ID, attempt, source SHA, exit status, logs and any
`native-terminal.json` and `native-profile.json` files. A passing native
profile leaves product checks pending and `promotion_allowed` false.

For an isolated runner, the [boot identity reader](../../libl400/src/boot_id.rs)
tries the private bind only when the native procfs path is absent. The open
descriptor must identify a read-only bind of the kernel boot ID in the
runner's own mount table. Copies, symlinks and ambiguous records fail.
Verify this inside the runner without logging the UUID or widening access.
