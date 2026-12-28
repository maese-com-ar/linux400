# 0.3.0-alpha.1 verification

**Waimanu Linux® distribution**

**Private evaluation, 2026-12-26 UTC.** Both x86_64 installation images
passed the local release gates. Independent acceptance and publication
remain open. Use a disposable UEFI VM with Secure Boot disabled and a blank
virtual disk, or follow the [SSH container guide](../CONTAINER.md).
The installer replaces the selected disk.

## Identify the build

The source is `1697668249c3d2f59d1e8682626c324e5a2b8f88`. The maintenance
base is `0.3.0`. The [command catalog](../COMMAND_MATRIX.md) is at level
130 with 199 definitions, including 171 partially implemented commands.

| File | Bytes | SHA-256 |
| --- | ---: | --- |
| `linux400-0.3.0-alpha.1-full-x86_64.iso` | 520263680 | `ed98c53fea30d0fd8bf82a66f2a3a453fcc41526cc911362e6ac8d19d4bf2eec` |
| `linux400-0.3.0-alpha.1-degraded-x86_64.iso` | 478779392 | `cba5444f7304e13f0fc369dc534e6a49996680ad5a51618ae0017011efdbdfb6` |
| `linux400-0.3.0-alpha.1-ssh-amd64.docker.tar.gz` | 473817566 | `59d06ad8e3dc4532f9e1813f9b072f17e7c49e40c67d35e4b49471122ed3a917` |

The private preview manifest `SHA256SUMS` has digest
`9fddf0c3d08a78f9ed7add01a0a63a922d047342e60945850bffc3386e43422a`.
Check this value against a trusted copy before running `sha256sum -c SHA256SUMS`.
The [preview procedure](../HANDOVER.md#private-evaluation) checks both
release records, the original upgrade media and the container archive.
Run that procedure from the exact source above. The SSH test receipts
include the hashes of their original verification scripts.

## Installation and recovery

Each profile passed 863 Python tests, 30 service tool tests, 67 DDS checks
and 3,475 Rust tests across the workspace and standalone suites. Of the 62
Rust cases skipped by the general runner, 48 passed against isolated
PostgreSQL 19 and nine generated 76 service fixture files. Five native
process control cases still require an authorized test window. The standalone
client probe also passed the library load and two live SQL tests.
The 48 PostgreSQL cases passed again on a second test executable. Both
executables used the same Cargo output path at different times. The
second run used a private copy and verified its digest on both sides
of the test.

Both live systems reached sign-on. Degraded also completed a temporary
database job and displayed the result. On each installed disk the test
wrote a record, verified it through SQL, rebooted without the ISO and
rechecked the same value. The console handled an order with two items.
Both profiles accepted independent SSH clients at both terminal sizes.

| Profile | Kernel | Application and policy checks | SSH echo p95 | SSH navigation p95 |
| --- | --- | --- | ---: | ---: |
| Full | 7.3.11-0-lts | 203 on the installed snapshot, 182 in a diskless guest | 21.25 ms | 21.58 ms |
| Degraded | 7.3.11-0-virt | 182 in the isolated filesystem, 187 on the installed snapshot | 21.61 ms | 21.34 ms |

The last two columns show the largest observed p95 across both boots and
screen sizes. The suites overlap. Reference capacity and latency require
the separate [workload](gates/System-qualification.md#capacity-and-latency).
Full verified ZFS with `xattr=sa`, 25 LSM hooks, BTF and cgroups v2.
Degraded retained its visible restrictions after reboot.

Both profiles created an encrypted system save. The wrong key and altered
receipt failed before destination writes. A separate VM booted the restored
disk and verified the orders, inventory, journal, spool and authorities.
The recovered application survived an interruption during a signed patch,
its completion and its removal. The [10 GiB recovery drill](../BACKUP_RESTORE.md#10-gib-media-loss-drill)
remains due for this pair.

Both [RC18](rc18-qualification.md) installations upgraded to command level
130 and reached `CONFIRMED` after starting from level 116. Independent
rollback disks returned to 116. SQL remained at level 8. The application
digest matched across preparation, upgrade and rollback within each profile.

## Docker and SSH

The Degraded stage produced local tags `acastiglia/linux400:0.3.0-alpha.1`
and `acastiglia/linux400:preview`. Both resolved to
`sha256:0789864904ae9c9042700159b8ead0a22badf0ece0122ec1b46b7daf679cd8ce`.
All 15 SSH checks passed on the original and reloaded image. They covered
personal menus, job isolation, editor conflicts, journal recovery, native
debugging, live revocation, host keys, replacement and SQL persistence.

The [profile test](../CONTAINER.md#check-the-enrollment-limit) at
`3e2dec73` then kept 32 jobs connected with distinct keys, 16 per screen
size. Each operator saw their own job, read their own `QTEMP/LOCAL` and
signed off. Every other active job directory survived that sign-off.

At `72a5f3b1` the 32-profile exercise passed again. The separate
[prompt exercise](../CONTAINER.md#verify-all-command-prompts) checked
199 F4 forms at each screen size, including 750 fields and 760 F1 help
panels. Ten commands have no parameters. F10 exposed 185 additional fields
across 55 commands. F11 displayed the parameter names in service order.
`SNDPGMMSG` and `WRKPOOL` required paging at 80×24. F12 cancelled every
form. The test compared the catalog before and after the exercise.
These observations do not establish execution coverage for every command.

## Development tests

A separate optimized Linux build of the same source ran against private
PostgreSQL 19 fixtures. The database suite passed 582 checks covering
native calls, interactive clients, records, formats, journals, batch
processing and decimal data areas. The other service exercises checked
199 command contracts, 137 authority cases across four identities, 79
job cases and 52 application restore cases. The job exercise covered a
queued cancellation. It left reconciliation of an interrupted native
attempt untested.

The [order application](../architecture/orders.md#evidence-and-limits)
passed 79 order-entry checks and 104 close checks, including overlapping
workers, stock conservation and cancellation. At `c535f56e` an additional
80-check run verified 11 races across 22 jobs. An orderly restart, a
runtime failure and a database failure preserved the same business
records, object IDs, job results and logs. The race test used one UID
and did not interrupt workers at commit. The suites overlap.

The optional [local terminal adapter](../DEVELOPMENT.md#local-tn5250-experiment)
passed 484 terminal tests and 20 live checks with each of two client builds,
0.18.0 and a development build reporting 0.19.0. These tests used a local
account. Remote login on the media and container uses SSH.

## Open decisions

The [candidate review](gates/System-qualification.md#generate-the-review) returned
exit 1 with the following outstanding checks. Its JSON SHA-256 was
`77c04a75a25fbb0b72d19e7788b5af1eba132acc7f04d5540d28391643273eef`.
The unsigned offline rehearsal compared all 48 packaged files with Git
and reproduced the two transfer tools from the archived sources.

| Control | Evidence still required |
| --- | --- |
| N03–N05 | Reference capacity, latency and 86,400 continuous seconds per profile on an isolated host. RC18 has different media. |
| N06 | A separately measured 10 GiB restore for each profile, with journal, RPO and RTO verification. |
| N07 | [Independent exercises](gates/exercises.md) covering all 16 tasks per profile with at least three experienced participants per profile. No operational fidelity score has been established. |
| N08 | Resolve the [29 constrained versions](../DEPENDENCIES.md#constrained-versions) and repeat the affected checks. The audit covered 31 direct dependencies and 13 locks. |
| F13 | Resolve 16 missing local license declarations, check notices and sources, obtain owner decisions and complete signed handover. |

## Verification after the build

Changes after the source revision did not replace the ISO or container
files. The local branch packaging check at `9055f50d` preserved the preview
suffix on the main artifact. All 52 local CI checks passed. Replaying both
profiles with verifier `a31cc710` produced the same review and operator notes.
The worksheet
generator now preserves the preview byte order when reading the same
identifiers from a saved report. Its SHA-256 is
`729538d04ec50eac26a2925f8a489600160a247b2c21f975028997c859a2ac17`.
The empty sheet and synthetic rejection tests supply no operator results.
All 13 Cargo projects passed formatting at `48dc672c`. The native RPG
example and the interpreter produced the same sequence of record operations.
Strict Clippy passed for the user-space workspace. At `c535f56e`, 222
order, container and review tests passed. Repeating the SSH profile and
prompt exercises produced the same observations as `72a5f3b1`.
The laboratory index `secondary/verification-1.json` records the hashes
of 38 files. Its own SHA-256 is
`b111d365d9f89651a4b3742181e68e79871edb300498425e8b3c2ed9c7fa5bce`.
Keep the raw reports private.

The two optional private archives are separate from `SHA256SUMS`.
Check these digests independently before opening either one.

| Archive | Purpose | SHA-256 |
| --- | --- | --- |
| `Linux400-0.3.0-alpha.1-QA.zip` | Blank worksheet, task guides and local review tools | `c86e0b967c43b20816bfc5f5244d6ee9859c94398b09bf22eb3da8d82f41eab7` |
| `Linux400-0.3.0-alpha.1-inputs.zip` | Source and notice inventory for owner review | `74496dbb71b7d50bc743fb8f36cf7a80bf0c595ab2a78edb251cc46698da42fb` |

Linux® is the registered trademark of Linus Torvalds in the U.S. and other countries.
