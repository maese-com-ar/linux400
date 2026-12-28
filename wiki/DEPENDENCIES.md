# Dependency policy and audit

**Waimanu Linux® distribution**

Use stable releases and the repository lockfiles. Keep the kernel program's
specialized compiler separate from the stable user-space toolchain. Review
the relevant native packages, SDKs and images whenever a component changes.
Run these checks from the repository root. A fresh audit needs network
access to the registries and upstream release metadata.

## Reproduce the audit

```sh
python3 -B scripts/dev/audit_dependency_versions.py --check-locks --output target/dependencies.json
```

Use `--berkeleydb` for the optional native adapter and `--native-inputs` for
the development environment, test images, LLVM or BPF linker. For media
and installer work use the same private signed APK cache for the audit and
offline build. The following command includes all three scopes.

```sh
python3 -B scripts/dev/audit_dependency_versions.py --check-locks --berkeleydb \
  --alpine-cache "$L400_APK_CACHE" --media-tools --output target/dependencies.json
sha256sum target/dependencies.json
```

Save each audit with the matching candidate before generating another one.
The [auditor](../scripts/dev/audit_dependency_versions.py) checks input
hashes, manifests, stable releases, resolved dependencies and Cargo's
dry-run result. The [candidate reviewer](../scripts/test/candidate_dependencies.py)
compares those inputs to Git and the actual component inventories.
Use `--require-latest` for a strict comparison. Inspect `unresolved`,
`requires_adaptation` and `all_registry_versions_current` separately.
Index metadata alone cannot establish the signatures of the installed
packages. Preserve offline builder verification as separate evidence.

## Verified inputs

The 2026-12-28 editorial check verified the PyPI versions and wheel hashes
for markdown-it-py 4.4.0, mdurl 0.1.2 and PyJWT 2.15.1. The library uses
Rust 1.101.0 directly for the command catalog. The separate Cargo audit
found pending updates to syn 3.0.12 and thiserror 2.0.26. Update the
affected locks and offline build inputs together before the next product
release. The editorial update leaves the signed alpha inputs unchanged.
Audit SHA-256 `9602bec943ea7b0bd526f23b9c92ab26e47b82f633ee5b9c943d81ee15eca911`.

The signed channel pipeline audit on 2026-12-27 at 21:12 UTC verified the
updated Alpine build script and all 64 inputs. It covered 13 locks with
233 registry versions, zero unresolved checks and the same 29 constraints.
Report SHA-256 `64f21842d8eda30d881d972f302621f1ef9241e8ed58c28b82b472733a16ffbd`.
The isolated Oracle publication worker uses the official ARM64 runner
2.338.2 and Skopeo 1.22.0. The workflow syntax check used actionlint 1.7.12.

The 2026-12-27 19:28 UTC audit for alpha.3 covered Berkeley DB, both Alpine
indexes, host media tools and native inputs. All 64 input hashes matched.
The 13 lockfiles cover 31 direct dependencies and 233 registry versions.
The audit reported no unresolved lookups. The 29 transitive constraints
listed under N08 still require adaptation. Report SHA-256
`2d73ea0336562e8762c51e35d001106bbddc1a162ef44944bcd39a43fe30f056`.

The earlier 17:21 UTC audit covered 231 registry versions after the
`syn` 3.0.11 update. A follow-up check found new stable releases.
Nine lockfiles now use `proc-macro2` 1.0.113. The runtime and packaging
builds use `tokio` 1.55.1 and `flate2` 1.2.0 where applicable. The latter
adds `sirocco` 0.4.3 and `adler32furious` 0.1.2. The independent ARM64 cache
contains all 233 registry versions. The root Cargo.lock SHA-256 is
`3a6b860d249b00a26fda7ced8a4c521808d7305d4052cca280a787e4cb60fdf4`.

The ISO host uses GNU mtools 4.0.51. Its source signature, archive hash and
FAT file round trip were verified separately. The Alpine builder uses the
repository package 4.0.50-r0 from its signed index.

- The two ISO tools use [age 1.4.0](https://github.com/FiloSottile/age/releases/tag/v1.4.0),
  [Go 1.27.5](https://go.dev/doc/devel/release) and
  [x/crypto 0.62.0](https://pkg.go.dev/golang.org/x/crypto@v0.62.0).
  Two separate builds matched the [reviewed binary and source hashes](../scripts/build/distribution_sources.json).
  The compiler and complete linked module versions are in each v3 component
  inventory. The source ZIP includes the eight upstream Go archives.
- [Docker Scout 1.30.0](https://github.com/docker/scout-cli/releases/tag/v1.30.0)
  reported nine findings on the earlier preview, all in the Go standard
  library and x/crypto. The release process requires a fresh scan after
  excluding the ISO encryption programs.
- The web builder pins [markdown-it-py 4.4.0](https://pypi.org/project/markdown-it-py/4.4.0/)
  and [mdurl 0.1.2](https://pypi.org/project/mdurl/0.1.2/). On 2026-12-27 at
  14:38 UTC both pins and wheel hashes matched the latest stable PyPI releases.
  All 13 lockfiles passed again with the same 29 N08 constraints. Audit SHA-256
  `673e4802951d1162bf09faae7559cf47e735dd6e7b9201ca5d4332bbf59f2ff2`.
  The host publisher
  uses [PyJWT 2.15.1](https://pypi.org/project/PyJWT/2.15.1/) and the host
  cryptography provider. All three wheels were verified against PyPI hashes.
  The [K3s deployment](../web/oracle/k3s.yaml) selects the ARM64 manifest
  of the stable Alpine unprivileged Nginx image, from image index
  `sha256:f5116ed4606f3eb015dd4a8e28cb9b351476dc0ad4bc6e9f93b19cec130cdf03`.

The English interface audit finished on 2026-12-27 at 15:34 UTC. The media,
native and lockfile checks covered 60 inputs and 13 lockfiles with no
unresolved lookups. The same 29 transitive constraints remain under N08.
Report SHA-256
`dd01f09b654206ab329a709fc4df44dec7c2a5c1bb8bbd70564fed1363ef2bbc`.

The cleanup audit finished on 2026-12-26 at 23:23 UTC with `--check-locks`,
`--berkeleydb` and `--native-inputs`. Cargo updated `async-trait` to 0.1.95
in two lockfiles and `proc-macro2` to 1.0.112 in nine.
All 13 lockfiles passed the consistency check, including the CL
workspace after removal of its unused runtime copy. The optional Berkeley DB
adapter still uses the private 18.1.40 SDK. The obsolete 5.3 development
packages are no longer part of the source tree.

The native display validation fixture uses its Rust libraries only in tests
and its build script. The manifest now declares those dependencies in the
corresponding sections. All three native validation tests passed.

The report covered 48 inputs, 31 direct dependencies and 231 registry versions.
It recorded zero unresolved checks and 29 constrained versions. The latter
still require the adaptations listed below. Refresh the offline Oracle
vendor inputs and lockfile hashes before promoting this local change.
The audit SHA-256 was
`d7a60301b5ae6baac3113a16c8f6998bba62e17c213d3244a16603443da38613`.

The distribution branding change was audited on 2026-12-26 at 21:32 UTC
with `--check-locks --alpine-cache <private-cache> --media-tools`. The
report SHA-256 is
`19d13220e33accb8d68d07d00fd7ae32e11e8a01625d1f83bd40dc6dc0dc9fbb`.
Both Alpine 3.25.1 minirootfs targets, the pinned builder digest, both
cached x86_64 APK indexes, seven media-tool pins and Rust 1.101.0 matched
upstream. The branding change kept the existing lockfiles. The audit
identified two compatible updates for the subsequent cleanup.

The 21:41 UTC repeat included the revised Alpine media inputs. The
report SHA-256 is
`38c3f91e5813c8d57e33cb31bfb6488a55e98ed0c74dc3065036b52a84b8db1c`.
That run confirmed the same two updates.

The 2026-12-26 14:21 UTC audit covers the Apache 2.0 project manifests
and read-only notice inputs to the Alpine builders. The workspace,
display terminal and source tools now lock `kasuari` 0.4.15. All 61 inputs, 31
direct dependencies, 13 lockfiles and 231 registry versions were
checked again. No lookups remained unresolved. The 29 constrained
versions below remain open. The audit SHA-256 was
`ecc5a0e2a3b5fbe4a412ac4f718af2937de799c760cc455e8e07800d60cf55e9`.
The isolated Oracle worker uses Rust 1.101.0 for aarch64 from the
stable release manifest, GnuCOBOL 3.2 and attr 2.6.0. Ubuntu package
hashes were checked against the signed index before extraction.

On 2026-12-26 at 09:35 UTC the complete audit covered 61 inputs, 31 direct
dependencies, 13 Cargo lockfiles and 231 registry versions. No compatible
lock changes or unresolved lookups remained. The audit SHA-256 was
`71663f9e640b158c997d4d62932ea2a5cb93201595762258f8c48e42d6b2fe18`.
Only the timestamps changed from the 08:26 UTC report for `0d39b2a1`,
`653395d85e1cd17033227b9f951a8235966b7a0b060f40b197ba35d2042cf2c5`.
The installed test layer gained the application recovery probe. All
version results matched the 06:18 UTC audit with SHA-256
`9ba425aa99137f8171fadc07c736fa024c15fd148d660983c6f6a02e74d8819c`.
The opt-in terminal feature changed one manifest without adding a crate.
The separate 05:43 UTC audit for the `17893e91` media has SHA-256
`672fa099666456a203102fd979fd388444f397a4b9c4a81439f47df6936a19e3`.
The builder streams its binary archive directly to the installer staging
directory. A local stream test verified 65,302,150 bytes against their
source SHA-256 with the Docker log driver disabled on that temporary
builder. Diagnostic output remained available on standard error.

The inventories from `17893e91` identified a host tool discrepancy.
`lsblk` and `findmnt` resolved to util-linux 2.42.2. Both media remain
laboratory builds. The private 2.42.4 installation was checked separately.

On 2026-12-26 the [backup smoke test](../scripts/test/test_l400_backup_restore.sh)
also checked both restored data versions with `getfattr` 2.6.0.
The workstation used a private extraction of the Ubuntu 26.10
`attr` package 1:2.6.0-1 for amd64. Its SHA-512 matched the package
index. This check does not add a dependency to the installed system.
Put its binary directory ahead of the host paths for both builds and
require an empty `tools_to_review` before preparing a preview.

| Component | Version checked | Source of truth |
| --- | --- | --- |
| Stable Rust | 1.101.0 | [Toolchain](../rust-toolchain.toml) |
| LLVM and BPF linker | 23.1.8 and 0.13.0 | [Native inputs](../scripts/dev/native_sources.py) |
| Development base and database | Ubuntu 26.10 and PostgreSQL 19.0 | [Container](../Dockerfile) and [test images](../scripts/test/fixture_images.py) |
| Alpine root and builders | 3.25.1 | [Root filesystem](../scripts/build/build_alpine_base.sh), [media](../scripts/build/build_alpine_media.sh) and [RPG](../scripts/build/rpg_native.sh) |
| Boot and ISO tools | GRUB 2.14, mtools 4.0.51, xorriso 1.5.8, squashfs-tools 4.7.5 | [Media tools](../scripts/build/media_tools.py) |
| VM and system tools | QEMU 11.2.0, OVMF 2026.11, util-linux 2.42.4 | [Media tools](../scripts/build/media_tools.py) |
| Handover tools | cpio 2.15, Git 2.98.0, Python 3.15.3, OpenSSL 4.1.1 | [Media inventory](../scripts/build/media_inventory.py) |
| Optional Berkeley DB | 18.1.40 | [SDK builder](../scripts/build/berkeleydb_sdk.py) |
| Local terminal experiment | tn5250 0.18.0 | [Stable client release](https://github.com/tn5250/tn5250/releases/tag/v0.18.0) |

The terminal experiment uses a separate client executable. The SHA-256
of the tested `tn5250-0.18.0.tar.gz` was
`b936d39d5210fe447245cf08778655a48876ae2dfcb67373910163602128a919`.
The [client exercise](../scripts/test/test_tn5250_local.py) records the
executable digest and reported version for each run. A local development
build reporting 0.19.0 provided an additional compatibility check.
Neither client is packaged in the system images.

The [CI packaging](ci/Runner-qualification.md) reviews on 2026-12-26 at
10:55 and 12:16 UTC matched the published stable releases of
[checkout 7.0.1](https://github.com/actions/checkout/releases/tag/v7.0.1),
[cache 6.1.0](https://github.com/actions/cache/releases/tag/v6.1.0),
[upload-artifact 7.0.2](https://github.com/actions/upload-artifact/releases/tag/v7.0.2)
and [login-action 4.8.0](https://github.com/docker/login-action/releases/tag/v4.8.0).
The Rust action's stable ref resolved to
`e3de266d830a87de7ef0d2a8fd0427848d6e58f1`.
The Alpine tags `latest` and `3.25.1` then shared the Linux amd64 digest
`sha256:4982316723c1242097cdb63f1362899011d8f95168da8a619a774453b7d9e1c1`.
The image still contained apk-tools 3.0.12-r0 and BusyBox 1.38.0-r9.
The [staging script](../scripts/build/stage_ci_rootfs.sh) updated them
to 3.0.15-r0 and 1.38.0-r13 in the temporary builder. Both network and
offline staging produced the preview's Degraded kernel 7.3.11-0-virt,
static BusyBox and module dependency list byte for byte. The online
target and the Degraded preview had the same 136 installed APK versions.

The local packaging rehearsal used the Ubuntu 26.04 amd64 container
`sha256:59ece4bf6b7ecc5850550e13c2703fd252715fa4b0108bddb402651f68274c4c`.
Its signed repositories supplied GRUB 2.14, squashfs-tools 4.7.5,
cpio 2.15, kmod 34.2, mtools 4.0.49, xorriso 1.5.6, QEMU 10.2.1 and
OVMF 2025.11. Several versions trail the audited media tools above.
Ubuntu's static BusyBox omitted the `blkid` applet. Both CI workflows
now use Alpine's static copy and kernel together. Extraction verified
the UEFI entry, guest kernel, initramfs contents, helper mode and both
version files. No guest ran in this packaging check. Verify the actual
runner packages and moving references on the hosted run. The rehearsal
does not qualify those packages for the release images.

The optional SDK source SHA-256 is
`0cecb2ef0c67b166de93732769abdeba0555086d51de1090df325e18ee8da9c8`.
Follow the [private build procedure](DEVELOPMENT.md#optional-berkeley-db).
The versions above describe the audited inputs. Record the tools actually
used on each workstation as well.

## Constrained versions

N08 remains open. The 29 package versions below are held by 81 recorded
consumer constraints across the lockfiles. For each row, inspect the parent
requirements before changing the dependency. Upgrade or adapt the parent,
refresh affected locks together, rerun relevant feature and integration tests
and repeat the audit. Do not override a version range to silence the check.

| Crate | Locked | Newest stable in audit | Direct consumers of this version |
| --- | --- | --- | --- |
| `allocator-api2` | 0.2.22 | 0.4.0 | `hashbrown ^0.2.9` |
| `approx` | 0.5.1 | 0.7.2 | `palette ^0.5.0` |
| `bitflags` | 1.3.2 | 2.13.2 | `redox_syscall ^1.1.0` |
| `compact_str` | 0.9.1 | 0.10.0 | `ratatui-core ^0.9` |
| `convert_case` | 0.10.0 | 0.12.0 | `derive_more-impl ^0.10` |
| `fallible-iterator` | 0.2.0 | 0.3.0 | `postgres ^0.2` |
| `itertools` | 0.14.0 | 0.16.0 | `ratatui-core ^0.14` |
| `libredox` | 0.1.25 | 0.2.3 | `whoami ^0.1.17` |
| `lock_api` | 0.4.14 | 0.5.0 | `parking_lot ^0.4.14, parking_lot ^0.4.5` |
| `lru` | 0.18.5 | 0.19.2 | `ratatui-core ^0.18` |
| `object` | 0.40.0 | 0.41.1 | `aya ^0.40` |
| `parking_lot` | 0.11.2 | 0.13.0 | `sled ^0.11.2` |
| `parking_lot` | 0.12.5 | 0.13.0 | `crossterm ^0.12, tokio-postgres ^0.12` |
| `parking_lot_core` | 0.8.6 | 0.10.0 | `parking_lot ^0.8.4` |
| `parking_lot_core` | 0.9.12 | 0.10.0 | `parking_lot ^0.9.12` |
| `phf` | 0.13.1 | 0.14.0 | `tokio-postgres ^0.13` |
| `phf_shared` | 0.13.1 | 0.14.0 | `phf ^0.13.1` |
| `redox_syscall` | 0.2.16 | 0.10.0 | `parking_lot_core ^0.2.8` |
| `redox_syscall` | 0.5.18 | 0.10.0 | `parking_lot_core ^0.5` |
| `signal-hook` | 0.3.18 | 0.4.6 | `crossterm ^0.3.17` |
| `signal-hook-mio` | 0.2.5 | 0.3.0 | `crossterm ^0.2.4` |
| `smallvec` | 1.16.7 | 2.0.0 | `parking_lot_core ^1.6.1` |
| `syn` | 2.0.119 | 3.0.11 | `derive_more-impl ^2.0.45, palette_derive ^2.0.13` |
| `unicode-truncate` | 2.0.1 | 3.0.0 | `ratatui-core ^2` |
| `wasi` | 0.11.1+wasi-snapshot-preview1 | 0.14.7+wasi-0.2.4 | `mio ^0.11.0` |
| `wasip2` | 1.0.4+wasi-0.2.12 | 2.0.2+wasi-0.2.12 | `wasi ^1.0.1` |
| `windows-link` | 0.2.1 | 0.101.0 | `windows-sys ^0.2.1` |
| `windows-sys` | 0.61.2 | 0.101.0 | `mio ^0.61, tempfile >=0.52, <0.62` |
| `wit-bindgen` | 0.57.1 | 0.64.1 | `wasip2 ^0.57.1` |

## Reproducing prior results

- The 2026-12-26 preview updated `proc-macro2` from 1.0.108 to
  1.0.109 in nine lockfiles. The registry archive and the private build
  cache both matched the Cargo checksum
  `34611df00ec4384840ce3db3961b9140195898b223594a99760834a95c39a2b0`.
- The 2026-12-25 maintenance change updated `proc-macro2` from 1.0.107 to
  1.0.108 in nine lockfiles. The 23:51 UTC audit SHA-256 was
  `fee05409dbf6e4e5a57954c8a2b124a0a30fb17b699529fdb8317194123918cf`.
  The current audit differs only in timestamps and the terminal package
  description input. The 25 GitHub tests passed with the host Python
  3.14.8 and OpenSSL 4.0.3 and with the private Python 3.15.3 and OpenSSL
  4.1.1 SDK.
- [RC18](plan/rc18-qualification.md) uses its original audit, lockfiles,
  APK indexes and media hashes. Never substitute the report from a later
  checkout. The [historical index](plan/history.md) identifies earlier
  compatibility tests and dependency decisions.

Linux® is the registered trademark of Linus Torvalds in the U.S. and other countries.
