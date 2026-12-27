# CI qualification

**Waimanu Linux® distribution**

## Check the contracts locally

Run from the repository root with Python 3.11 or later, PyYAML, Bash and Git.

```sh
python3 -IB -m unittest discover -s scripts/test -p 'test_oracle_*.py'
python3 -IB -m unittest discover -s scripts/test -p 'test_ci_*.py'
python3 -IB -m unittest discover -s scripts/test -p test_alpine_build_inputs.py
python3 -IB -m unittest discover -s scripts/test -p test_release_version.py
```

These tests simulate runner and compiler responses, check the image cache
policy and replay terminal output. They run without a remote runner or VM.

## Verify the Oracle build

The following workflow applies only to a private checkout under the
configured repository policy. For the current public repository, see
[the isolated release checks](Continuous-Integration.md).

The [automatic workflow](../../.github/workflows/oracle-ci.yml) accepts
`andrescastiglia` as both actor and triggering actor in the private repository
`maese-com-ar/linux400` (ID `1197487873`). It accepts pushes to
`wip/cloud-f05-writers-2026-10-08`, `develop`, `testing` and `main`.
Pull requests, reviews and comments from any author start no workflows.

Each accepted push also builds and checks the [technical library](web.md)
inside the offline worker. The separate publication job runs on approved
main merges only. It has no source checkout or cluster credentials.

### Qualify each promotion

1. The maintainer reviews contributions and pushes the approved integration
   tree to the active work branch. Follow the branch sequence above, one
   pull request at a time.
2. Require a successful `Tests (l400)` job on `oracle-maese` for the exact
   source tip. A skipped job provides no evidence. Record the push run ID,
   attempt, workflow SHA, approved commit and tree ID.
3. Immediately before merging, check the current base and head against
   the reviewed commits. Fetch GitHub's `refs/pull/<number>/merge` and
   verify it has exactly two parents in order, the reviewed base and
   tested head. Its tree must equal the approved tree. If the preview is
   missing or stale, stop. If either tip changes, review the updated
   integration and require a successful push run for the new source tip.
4. Check the actual merge parents and tree against the same values. Require
   a fresh successful push run on that exact destination commit before
   the next promotion or publication.

### Verify the worker and build evidence

1. Check that the push SHA, workflow SHA and checked-out commit match.
2. The worker uses `ci-maese` without supplementary groups, effective
   capabilities or privilege escalation. Check for one worker, at most two
   CPUs and 4–6 GiB of memory at the service and slice levels. Checkout is
   shallow, pinned to the exact commit and restricted to a fresh directory.
   The checkout token is read-only and never passed to the compiler.
3. The installed [launcher](../../scripts/ci/oracle_runner.py) must match
   the root-owned platform manifest. Supply the per-run checkout, commit
   and runner temporary directory. Keep the workflow, launcher, driver,
   selector, workspace test driver, test runner, Rust pin and both Cargo lock hashes
   under independent review.
   A mismatch requires a new review before admission. Use a private
   writable build area, a global lease and read-only source and vendor
   trees. When the isolated namespace shows an unmapped owner for
   `/platform.json`, the driver checks the read-only bind, the manifest
   digest supplied by the host, the single worker UID mapping and the
   absence of effective capabilities and new privileges.
   Keep credentials, the Docker socket and networking outside the
   isolated build. Retain the checkout until the runner finishes its
   checkout cleanup. Reclaim only completed Linux/400 run directories.
4. The [offline driver](../../scripts/ci/oracle_auto_ci.sh) uses the
   [pinned ARM64 toolchain](../../scripts/ci/rust.version), one Cargo worker
   and one test thread. Mount GnuCOBOL 3.2 with its development headers
   at `/cobol`. The workspace tests build the C, COBOL and RPG compilers
   and stage the corresponding runtime libraries. The [test runner](../../scripts/ci/oracle_libtest.py)
   lists all library tests and runs groups of up to 24 exact names in
   separate processes. This releases background database threads between
   groups. The local account database includes non-login test identities
   for authority checks. A read-only copy of the system timezone data
   matches the owner of the isolated root directory.
   Check the reported counts, Python contracts, formatting, lint,
   unit tests, native build, five smoke scripts and the terminal exercise.
   Save the logs including `native-terminal.json` and `native-profile.json`.
   The native profile reports `promotion_allowed=false`. It supplies only
   the ARM64 result. Each product check needs its own evidence.

The worker's AppArmor profile denies execution from sealed memory files.
The [specified cases](../../scripts/ci/sealed_execution.txt) require successful
native launches. The ARM64 job records them under `required_on_release_host`.
Run the unfiltered workspace suite on the x86_64 release host before promotion.
Each [release gate](../../scripts/test/test_release_rc.sh) also checks the
test log for exactly one passing result per name. Missing, ignored, failed
or duplicate results block the build. Review changes to this list alongside
the root-owned manifest. Keep the worker's security controls enabled.

## Verify the local x86_64 release

Use the [release procedure](../DEVELOPMENT.md#build-a-candidate) in an
isolated clean checkout of the final source. Record the verified commit
and the SHA-256 of each image. Build both profiles with the signed Alpine
cache, RPG toolchain, native kernel inputs and all release checks enabled.
The [release suite](../../scripts/test/test_release_rc.sh) checks default
live sign-on for both images, a temporary PostgreSQL batch on Degraded,
installation, persistence and the profile-specific behavior. Compare
the guest evidence and boot files with the original media before using
the [SSH container procedure](../CONTAINER.md).

For a separate Degraded rehearsal, the
[staging script](../../scripts/build/stage_ci_rootfs.sh) takes a full
local Alpine image ID and a fresh output directory with the user-space
tools. Supply the verified minirootfs and `L400_APK_CACHE` for offline use.
Check `kernel-version`, the guest modules and static BusyBox, the UEFI
entry, a single `/live/rootfs.squashfs` and both version files under
`opt/l400`. Verify `bin/bbsuid` has mode `4111` and owner `0/0`
using `unsquashfs -lln`. Keep rehearsal results separate from release
evidence.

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

## Historical runner proposals

The [personal repository proposal](../../scripts/ci/proposals/oracle-auto-ci.yml) and the
[archived comment bot](../../scripts/ci/proposals/opencode.yml) are outside the active
workflow directory. The personal proposal uses its own selector.
Before assignment, its coordinator must verify the event and reviewed source,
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

Linux® is the registered trademark of Linus Torvalds in the U.S. and other countries.
