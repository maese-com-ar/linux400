# Andrex test artifacts, 2026-11-21

## Scope and identity

Local, isolated `published-pr17`; original checkouts were not changed. Started
at `ac974bbc945aee8e97500686c931d17372545ae8`. Artifact source is
`298afc35f32112604ed18a7e6685b9535ccc3c3c`. No Cloud execution, remote refs,
Actions reruns, Git tags, public registry, promotion, merge or Oracle deployment.
These are **test/degraded** artifacts, not a full-profile product or accepted RC.

| Artifact | Bytes | SHA-256 |
| --- | ---: | --- |
| `linux400-20261121-test-amd64.iso` | 343912448 | `da60f6c6ced55ecaed279eb8c94b98899b8d22ed3e539b522b71f814d3f768f3` |
| `linux400-20261121-test-amd64.docker.tar.gz` | 167316586 | `c181829ac8633f8e9e158af3763f44dc0ec6a5692589ca03d2897d4b70348d0e` |

Docker archive contains exactly `linux400:20261121-test-amd64`, platform
`linux/amd64`, config/image identity
`sha256:0c8ed8ac085af1fb2669b8f875a4509dc004c7d1b953f4449e9c31231a45251c`.
Save/gzip, manifest/config digest, reload and identical image identity passed.
Docker does not boot the ISO. Its default entrypoint is an authenticated local
runtime, with no published ports and no host-data mounts in qualification.

## Fixes and verification

- `15b6db9`: qualified SRC ADDPFM uses the existing authenticated catalog route;
  actual SRC kind is rechecked under the existing lock and policy. Bound SQL
  facades still reject source publication; PF/LIB resolution is unchanged.
- `fb8d16d`: importer catalog/data jobs are separate, preserving transaction
  ownership and inherited-channel refusal. Seventy-two SEARCH Python tests and
  eleven native socket-only PostgreSQL 17.12 checks passed. All nine sources
  installed and independent native FINDRUN returned the seeded C1 result.
  The full same-job scenario still stops at MASTRUN's existing retained-resource
  legacy-ELF/second-SQL-context rejection. It was not bypassed; restarts not run.
- `4bb3e09`: eight `renameat2` call sites retain original flags/errno/failure
  handling through a Linux `SYS_renameat2` wrapper, avoiding the missing musl C
  symbol. No overwrite/unlink fallback. Five exact-module component tests passed
  on both GNU and musl, including collision preserving both files, cross-dirfd
  move and invalid-flags failure. This is not a full lib test-suite pass.
- `b99bb17`: trusted-host ELF runtime dependencies accompany BusyBox/loader in
  initramfs. Runtime-image packaging validates the distribution's C/COBOL hashes
  on the exact archive consumed by Docker. Private root/run/socket preflight is
  before bootstrap; it never chmods/chowns existing mounted data into admission.
  It is not hostile-volume race-proof isolation. Hardlinks are bounded internal
  archive lookups, not extraction. Full profile is rejected by this packager.
- `812998e`: finite 28-name boot set, twenty external modules on the exact vendor
  kernel, with `modprobe --show-depends` closure and regenerated staged depmod.
  Host modules are not loaded or changed. This replaced a full decompressed host
  tree after the first 843 MiB ISO failed actual 2 GiB guest initramfs unpacking
  and panicked. That red evidence remains preserved. Installed initramfs fell
  from about 178 MiB to 4.2 MiB without increasing test RAM or weakening asserts.
- `298afc3`: text-selector UI goes to stderr, while disk/control selection goes
  to stdout. Shell control exits capture before shell execution; EOF stops.
  Exact `INSTALL` confirmation and real block-device predicate remain. Optional
  external account setup defaults off and no longer runs unconditionally/twice.
  Six selector and two effect-stubbed opt-in tests passed; no accounts, real
  host disks or external credentials are used by those tests.

Independent scoped static reviews found no remaining P1/P2 within these changes.
Fifty-seven other targeted distribution/boot/container Python tests passed.
Global `cargo fmt --all --check` still reports unrelated baseline formatting;
changed util formatting/diff checks passed. Full Clippy/test/RC gates are not
claimed, and these results do not authorize publication or merging.

## Actual final-artifact acceptance

**ISO:** QEMU 11.0.3, x86_64 q35, TCG, ordinary OVMF UEFI, 2048 MiB, no NIC,
monitor or host disk. New private sparse 16 GiB qcow2 only. GRUB Install selected;
actual disk list and exact disposable destination observed before confirmation.
GPT/EFI/ext4, filesystem copy, base metadata and clean poweroff passed. Independent
boot of the same disk **with the ISO omitted** reached actual Sign On and the
authenticated main menu. Exact ISO digest rechecked after both stages. Owned
guests closed. An earlier candidate also passed default live sign-on/menu;
the final file's acceptance above is install-mode boot and disk-only sign-on.

**Docker:** final exact image started offline in a disposable container. SESSION,
CRTLIB, logical DTAARA create, real RNMOBJ and retrieval, qualified SRC add/revision
write, native C compilation and authenticated CALL all passed. CALL returned the
actual expected C stdout marker. SIGTERM clean exit zero, no OOM. Toolchain
configuration was explicitly the packaged test configuration. No container
changes were committed to the delivered image. C/COBOL installed compile/ABI and
indexed-decimal checks passed in the rootfs; artifact hashes revalidated during
packaging. Reload of the saved archive preserved the tested image identity.

One rootfs validation attempt was stopped because an inherited container
nofile limit of 2147483584 caused Python's pre-exec FD scan to spin. Recheck with
per-container nofile 65536 passed; no host/system/security settings changed.

## Inputs and limitations

Rust 1.99.1, musl x86_64 userspace; unchanged Cargo lockfile, official missing
crates fetched then offline builds. Alpine minirootfs 3.24.2 SHA verified against
official metadata; runtime packages from stable v3.24, no edge. Kernel package
Ubuntu `7.3.0-9.9`, with corresponding vendor module metadata. Builder images
were official digest-bound Alpine/Ubuntu, private local derivatives only.
Rust stable 1.100.0 and newer Alpine release metadata were observed, but the
repository pin was retained for this reproducible baseline. This is a deferred
upgrade, not an accepted latest-version gate.

No user home/configs, host SSH keys, private source-control directories or real
databases are in delivery. Stock APK log was inspected: public package/install
metadata only. The existing public test account is unchanged, documented only
in the private delivery guide; use disconnected test environments, not real data.

The normal ISO session does not automatically configure the authenticated
runtime socket. DTAARA/business-data persistence, PostgreSQL inside the artifacts,
cross-UID authority, native installed RPG toolchain, recovery, BPF/LSM/ZFS full,
other hardware and full RC qualification remain separate and unaccepted.
The historical source-policy driver also has a stale schema-87 assertion versus
current schema101; focused stale-schema and missing-USE refusals passed without
changing the old driver's assertion. All failures/receipts and local source
recovery remain private and preserved. Delivery must contain only final ISO,
Docker archive, usage guide and checksums, never private evidence or host data.
