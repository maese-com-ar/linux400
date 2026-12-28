# Building and testing

**Waimanu Linux® distribution**

Run commands from the repository root on a Linux host. Use a normal user, a private
work directory, a filesystem with user xattrs and enough space for build
outputs. Keep compiler, VM and installation tests separate. Never use live
customer data as a fixture.

## User space

Install rustup with the [pinned toolchain](../rust-toolchain.toml), a C compiler,
linker, development headers, pkg-config, Python 3.11 or later and OpenSSL.
Run the [dependency checks](DEPENDENCIES.md) before changing a component.

Test fixtures include private catalogs and operator-owned backups. Set
the shell creation mask before running Cargo so new directories pass those
checks even when the host normally allows group writes.

```sh
umask 077
cargo build --locked --workspace --exclude l400-ebpf --lib --bins --examples
cargo fmt --all --check
cargo clippy --locked -p l400 --all-targets -- -D warnings
python3 -IB scripts/test/test_workspace.py
cargo test --locked -p clc
cargo test --locked -p '*-tui'
cargo test --locked -p l400-ptf-create
python3 -B scripts/dev/check_documentation.py
```

The workspace driver prepares the C, COBOL and RPG compilers for native
report tests and runs tests serially. It requires GnuCOBOL development
files or a private `L400_COBOL_ROOT`. The quoted package selector matches
the terminal in the root workspace.
The other [standalone packages](../Cargo.toml) have separate manifests and
locks. Run `bash scripts/test/test_standalone.sh` to exercise those graphs.
Check skipped and environment-dependent cases in each log.

For a small local check after building the package validator, run

```sh
python3 -B scripts/test/test_ptf_github.py --validator target/debug/l400-ptf-create
python3 -B scripts/test/test_github_http.py
```

Substitute the actual target directory if `CARGO_TARGET_DIR` is set. These
tests use temporary identities and a simulated remote. See the
[maintenance guide](PTF_FORMAT.md) for signing and distribution.

## Integration tests

- [Workspace tests](../scripts/test/test_workspace.py) build fresh compiler and
  report inputs, including C, GnuCOBOL and RPG probes. Provide a GnuCOBOL compiler,
  headers and development library. Set `L400_COBOL_ROOT` for a private SDK
  containing `usr/bin/cobc`, `usr/include` and `usr/lib/<multiarch>`.
- [Local integration](../scripts/test/test_integration_local.sh) takes the
  directory of built binaries, the PostgreSQL binary directory, the GnuCOBOL
  root and a **new** evidence directory, in that order. It uses disposable
  services. Check the required executable list in the script first.
- [Runtime database tests](../scripts/test/test_runtime_database.py) use
  disposable PostgreSQL credentials. A supervisor can supply configuration
  to `l400-runtime --database-config-stdin` through a private pipe owned
  by the service user. Close the writer after sending the configuration.
  The limit is 65,536 bytes. Use either this option or `--database-config`.
  Keep passwords out of command arguments, logs and test reports.
- [Terminal coverage](../scripts/test/test_native_terminal.py) exercises the
  built console with fragmented input. Pair it with installed console and
  SSH probes. A captured screen alone does not establish authorization.
- [Command surface](../scripts/test/test_command_surface.py) checks the
  documented inventory, object identities, parameter order, levels and
  individual stale-definition refusals in an isolated runtime. Invoke it
  with `--bin-dir "$BIN" --evidence "$OUT/commands.json"`. Each evidence
  path must be new.
- [Application restore](../scripts/test/test_application_restore_local.py)
  requires `--bin-dir "$BIN" --postgres-bin-dir "$PG_BIN"` and
  `--evidence "$OUT/restore.json"`. Run as a regular user. With
  `--upgrade-from "$OLD_BIN"` it also creates a disposable catalog with the
  trusted previous bootstrap and service, migrates it and checks existing
  permissions and data. Keep the source disk offline. A local test cannot
  verify a boot, a disk upgrade or rollback.
- [Component backup](BACKUP_RESTORE.md) requires a consistent, quiescent
  source unless a specific online operation is documented. Use the
  [verification matrix](plan/verification_matrix.md) to select failure cases.

## Local TN5250 experiment

This development exercise for Linux hosts uses the [client release](DEPENDENCIES.md)
and the display record format from [RFC 1205](https://www.rfc-editor.org/rfc/rfc1205.html).
Use a trusted client executable, an ordinary account and a fresh evidence
file. The command below creates a disposable catalog and runs real clients
against the same local runtime.

```sh
umask 077
cargo build --locked -p l400 --lib --bin l400-runtime --bin l400-bootstrap
cargo build --locked -p clc -p c400c --bins
cargo build --locked -p '*-tui' --features terminal-5250 --example block_terminal
BIN="${CARGO_TARGET_DIR:-target}/debug"
python3 -B scripts/test/test_tn5250_local.py --bin-dir "$BIN" \
  --client "$CLIENT" --evidence "$QA/terminal.json"
```

For interactive use, start a private development runtime in a directory
with mode 0700 owned by the current user. Set `SOCKET` to the absolute
socket path. Allow one extra row for client status. Add `--wide` for
132×27. The default is 80×24.

```sh
python3 -IB scripts/dev/tn5250_local.py --socket "$SOCKET" \
  --client "$CLIENT" --terminal "$BIN/examples/block_terminal"
```

The launcher creates a temporary loopback socket, accepts one connection,
closes the listener and verifies that the connecting socket belongs to the
child it started. Only then does it open a job for the current kernel UID.
It refuses root, shared socket directories and installed systems. The client
uses printable ASCII through code page 37. The terminal accepts modified
fields on menus, command entry, F4 forms and supported Opt lists. F1, F3,
F10, F11, F12 and paging reach the existing console. Cancel or clear an
input that cannot fit the field. Use the regular console for program
dialogs, full-screen editors and account changes. Installed systems and
containers continue to use SSH. Remote TN5250 access remains outside
the [acceptance scope](plan/implementation_plan.md#deferred-clients).

## Optional Berkeley DB

The optional development adapter needs a private SDK. Set `BDB_SOURCE` to
the source archive matching the [recorded digest](DEPENDENCIES.md). Choose
a fresh destination. The adapter requires a Linux host with `/proc/self/fd`.

```sh
python3 -B scripts/dev/audit_dependency_versions.py --check-locks --berkeleydb --output target/dependencies.json
export L400_BDB_ROOT="$PWD/target/berkeleydb-$(cat libl400/berkeleydb.version)"
python3 -B scripts/build/berkeleydb_sdk.py --archive "$BDB_SOURCE" --destination "$L400_BDB_ROOT"
python3 -B scripts/test/qualify_berkeleydb.py
cargo clippy --locked -p l400 --features berkeleydb --all-targets -- -D warnings
```

For a cross-version test add `--legacy-include "$BDB53_INCLUDE"` and
`--legacy-library "$BDB53_LIBRARY"` to the qualification command. Use the
5.3.28 header directory and library. The test changes a copy of a temporary
tree. Prevent concurrent external writes. The native adapter covers the base
member, indexes and simple FIFO. Extra members, keyed queues and bounded
binary receives require the default direct backend.

## Kernel program

The kernel build requires rust-src for the specialized toolchain,
`bpf-linker` on PATH and a Clang build with the BPF target. Set
`L400_BPF_CLANG` if the executable is outside the expected location.

```sh
cargo +nightly build --locked -Z build-std=core -p l400-ebpf --target bpfel-unknown-none --release
```

This toolchain exception applies to the kernel program. Use stable Rust for
user space. Loading the artifact requires a prepared host and privileges.
See [platform requirements](KERNEL.md) and [kernel policy](architecture/kernel-policy.md).

## Build a candidate

Use an isolated clean checkout at a known commit. Both media must come from
that revision. The offline x86_64 pipeline needs Docker, KVM, the pinned
Alpine builder already present, verified signed APK indexes and packages,
a native musl Rust SDK, a separate Cargo registry cache and the verified
[media tools](../scripts/build/media_tools.py). Install the musl target for
the host toolchain. Prepare fresh private directories. Store credentials
outside all mounted inputs.

Set the following absolute paths before running the build.

| Variable | Input |
| --- | --- |
| `L400_APK_CACHE` | The audited `main/x86_64` and `community/x86_64` repositories |
| `L400_RPG_RUST_HOME` | Native musl SDK containing `bin/rustc` and `bin/cargo` |
| `L400_RPG_CARGO_HOME` | Isolated offline cache containing `registry/` |
| `L400_RECOVERY_TOOLS` | Fresh directory for the two reviewed ISO recovery programs |
| `L400_RPG_WORK` | Empty private directory for the RPG build and receipt |
| `L400_MEDIA_TOOLS` | Verified tools with `bin/` and `OVMF/` |
| `OUT` | Fresh output root outside the checkout |
| `MINIROOTFS` | Audited x86_64 archive with the filename expected by the [base builder](../scripts/build/build_alpine_base.sh) |

Export the variables above. The Full build also needs the kernel tools.
The following commands build media and test disposable guest disks.

```bash
set -euo pipefail
umask 077
# Populate the isolated Go module cache once on a connected station.
# Use the reviewed Go version from scripts/build/recovery/go.mod.
export GOMODCACHE="$OUT/gomod" GOCACHE="$OUT/gocache"
export L400_RECOVERY_TOOLS="$OUT/recovery-tools"
python3 -IB scripts/build/recovery_tools.py build "$OUT/recovery-first" --fetch
python3 -IB scripts/build/recovery_tools.py build "$L400_RECOVERY_TOOLS"
cmp "$OUT/recovery-first/age" "$L400_RECOVERY_TOOLS/age"
cmp "$OUT/recovery-first/age-keygen" "$L400_RECOVERY_TOOLS/age-keygen"
python3 -IB scripts/test/test_savsys_transfer.py --age-bin "$L400_RECOVERY_TOOLS"
export L400_QEMU_ACCEL=kvm RUN_E2E_INSTALL=1 L400_RELEASE_GATE=all
scripts/build/rpg_native.sh build
export RPG_TOOLCHAIN_PACKAGE="$L400_RPG_WORK/build/package"
export L400_RPG_BUILD_RECEIPT="$L400_RPG_WORK/build/release-receipt.json"
export RPG_RUSTC_PATH=/opt/l400/rust/bin/rustc
scripts/build/rpg_native.sh gate
for profile in full degraded
do
  mkdir "$OUT/$profile"
  cp "$MINIROOTFS" "$OUT/$profile/"
  VERSION="$(python3 -IB scripts/build/release_version.py)" ARTIFACT_PROFILE="$profile" ISO_NAME="linux400-$profile" \
    OUTPUT_DIR="$OUT/$profile" scripts/build/build_release_rc.sh
done
```

Use the version approved for the candidate. Each profile produces a separate
`rc-evidence/<version>/` directory. Keep the ISO, original guest disk,
manifest, inventory, hashes and logs together. Never reuse an existing
evidence path. Continue with [qualification](plan/gates/System-qualification.md).
The [CI guide](ci/Continuous-Integration.md) explains which automated jobs cover a subset.

For prior backup compatibility set `L400_PREVIOUS_ROOT` to the verified
earlier ISO root tree, keep `L400_RECOVERY_TOOLS` exported and run
`python3 -IB -m unittest discover -s scripts/test -p test_recovery_tools.py`.
The compatibility case must run without a skip. Test actual installation,
recovery and readback in both guests. Preserve the guest reports.

## Updating the documentation

The [project wiki](Home.md) is the single source for manuals. Edit the
Markdown files under `wiki/` in the same change as the code. Each release
uses that revision for offline tests, the technical library and signed
archives. Link to pages and source files with relative paths so that
navigation works in a local checkout and on a release branch.

Give each page a unique filename across the wiki. Link new material from
the [index](Home.md) or one of its guides. After a command metadata
change, regenerate and review the [command matrix](COMMAND_MATRIX.md).
Run the documentation checks from the repository root.

```sh
# Only when command metadata changed
python3 -B scripts/dev/check_documentation.py --update-commands
git diff -- wiki/COMMAND_MATRIX.md

# For every documentation change
python3 -B scripts/dev/check_documentation.py
```

Keep README files short. Put procedures in one guide and link to it. Use
English for explanations and preserve command names, exact prompts and
protocol identifiers where the implementation requires them. Separate
requirements, tested results and outstanding work. Record the test scope,
commit and media hashes for measured results.

The checker compiles the command definitions, compares acceptance IDs,
checks local links and confirms that every wiki page is reachable from
the index. It also checks the publication logo and the trademark notice
and parses shell examples with Bash. It does not run the examples or contact external
sites. When a guide supplies material for the [technical library](ci/web.md),
review the rendered manuals and run the library tests as well.

Linux® is the registered trademark of Linus Torvalds in the U.S. and other countries.
