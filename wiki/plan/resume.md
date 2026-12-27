# Development checkpoint

**Waimanu Linux® distribution**

Recorded on 2026-12-27 UTC. The [project status](../PROJECT.md) distinguishes
the installed candidate from subsequent changes. Verify live jobs before
allocating a VM. A log entry showing a start is insufficient to claim a pass.

## Alpha 3 preparation

The source label is `0.3.0-alpha.3`. Keep all previous release files and checksums intact.
This revision brings English console, installation, recovery and maintenance
prompts to the boot media and SSH image. The numeric PTF base remains `0.3.0`.
The [media procedure](../DEVELOPMENT.md#build-a-candidate) rebuilds the
ISO-only recovery tools from pinned modules. The [SSH image](../CONTAINER.md)
excludes them before the first layer. The earlier image had nine Go findings.
The current release requires new Scout, installation, recovery and SSH evidence
from the final main revision. The 24-hour capacity runs remain excluded.
The [library](../ci/web.md) has a separate publication gate. The current
public repository does not satisfy the private runner requirement.
Independent verification is recorded separately from automated deployment.

Use the [wiki index](../Home.md) for manuals. It is the source for the
website and offline handover. The [dependency audit](../DEPENDENCIES.md)
records the new offline package set and 29 remaining transitive constraints.
The security fixes cover private database configuration, debugger value
checks, diagnostic privacy and safe kernel fixture creation.

Preceding development checks covered 2,727 passing workspace tests including 25 sealed
execution cases, 62 ignored cases, 163 media and packaging tests, nine
backup transfer checks and a 213-page site. Both profiles restored test
data encrypted by the earlier recovery program and rejected corrupted
archives. These checks precede the final ISO runs. See the
[dependency audit](../DEPENDENCIES.md) for the 29 pending transitive
updates. Wait for compatible upstream constraints or review and test
the affected adapters individually before changing those lockfile entries.

## Local cleanup

On 2026-12-26 the workstation retired 35 disposable virtual disks, including
the RC18, preview and published alpha test installations. ISO images, logs,
checksums, reports and Git recovery bundles were retained. The old results
describe the runs at the time. Checks that read the original guest disks
require a fresh installation and a new recovery run. Keep new results
separate from historical records.

Both CL workspaces use the top-level runtime. The toolchain demo checks the
object type on freshly compiled programs. The [dependency audit](../DEPENDENCIES.md)
records the two compatible updates and the remaining constraints.

## Distribution identity

Linux/400 remains the internal engineering project. The previously published 0.3.0-alpha.1 artifacts and their
SHA-256 manifest retain the original Linux/400 label. Future builds use
the [branding policy](../../branding/README.md), while preserving API,
package, service, command, tag, filename, disk label and signature
identifiers. Local validation: 86 focused Python tests; 462 Rust TUI
tests; two actual GRUB/xorriso fixture volume labels. These results do
not qualify the next full media build. Keep the published media unchanged.

The follow-up ran 480 TUI tests and the native PTY probe, including
F1 and F12. The builders mount the original logo read-only. A new
installation must show the new name. An upgrade test takes the original
brand from the boot menu and checks it again on rollback. Retain the
existing catalog migration limits.

A private Degraded build at `95ccdae9` booted and installed in a VM.
A disk-only restart recovered the original record through SQL. A second
Degraded ISO from the same source included the RPG toolchain. The upgrade
from RC18 and a separate rollback boot preserved ORDAPP data. Replaying
six live boot records and seven installation or upgrade records verified
historical titles against the original builds for both profiles. Only the
new Degraded build ran in a VM during this follow-up.

The publication logo adds the registered mark without changing the PNG.
The documentation check covers the name and notice on every page.

## Published alpha

The [first alpha](https://github.com/maese-com-ar/linux400-releases/releases/tag/release/0.3.0-alpha.1)
was built from `42d5eb1e`. Its source snapshot `79d83a81` has the
same Git tree, `cd9d7858197c7c28e4db4505740c9d5613b1ae9f`.
Use the [published manifest](https://github.com/maese-com-ar/linux400-releases/blob/92aa5d9a95b063184b4b256fcc6a0bd7f8df30c6/manifest.json)
for the ISO and Docker hashes. The [earlier preview](preview-0.3.0-alpha.1.md)
has the same version label and separate evidence.

Both profiles passed installation, offline recovery, the signed patch
cycle, upgrade from RC18 and rollback. The SSH container passed before
and after reloading the archive and by registry digest. All nine public
assets were downloaded without credentials and verified. Do not replace
these artifacts when releasing a new distribution build.

The owner cancelled the old PTF rebuild and RC18 endurance series on
2026-12-26 at 13:16 UTC. The interrupted Full run is diagnostic only.
The Degraded endurance series did not start. Preserve the logs and
both RC18 images. The alpha excludes 24-hour runs. Keep
[reference workloads and 10 GiB recovery](gates/System-qualification.md)
and [operator acceptance](gates/exercises.md) open for qualification.

Oracle run `51968050120` rejected candidate `e24ea223` after two service
restart failures. The corrected build passed Oracle run `51993493602`.
Keep the rejected build separate from release evidence.

### Local laboratory paths

These paths describe a single workstation. Use the [build procedure](../DEVELOPMENT.md)
and [review commands](gates/System-qualification.md) to create fresh evidence elsewhere.
For the preview, `target/alpha1/preview-location.txt` locates the private
build folder. Check its `frozen-commit`, `audit-candidate.json` and both
original `ISO.sha256` files against the preview report and dependency
audit. Keep the original media and evidence directories in place. The
local `embedded-files.txt` describes how to recover temporary staging
copies of the two compressed root filesystems from the original ISOs.

| Unit | Relative evidence path under `target/l400-dec24/` |
| --- | --- |
| `linux400-rc18-8hdfhsya-accept` | `accept18.8HDfhsyA/queue.log` and `accept18.8HDfhsyA/baseline/revision.json` |
| `linux400-ptf-468b8965` | `ptf.R6OcEju2/run.log`, then `build.exit` and `qualification/queue.log` in that directory |

## Maintenance changes

The maintenance station supports [GitHub Releases](../PTF_FORMAT.md#github-releases),
local copy and mutual TLS. Distribution requires an independent digest and
signer policy. The absolute file size limit is 2,000,000,000 bytes. Installed
packages have a stricter 64 MiB limit. The installer asks only for local
credentials. Legacy save-file helpers reject unsupported destinations before
writing.

The source checks covered 180 Python tests, 26 signature checks, 9 Rust
creator tests, 66 backup tests and 446 terminal tests. The GitHub tests
used signed fixtures with a simulated remote. They did not publish a release.

The [dependency audit](../DEPENDENCIES.md) identified 29 transitive versions
held by parent requirements. Update those consumers or adapt the affected
interfaces and repeat the relevant gates. See [history](history.md) for
older investigations and original evidence.

## Service checks leading to the preview

The first checks used command schema 127 and SQL catalog 8. The
[command contract test](../../scripts/test/test_command_surface.py)
verified 199 definitions and denied altered definitions. The
[authority fixture](../../scripts/test/test_runtime_authority_domain.py)
passed 129 checks across four kernel identities, including live SQL,
editor revocation and power review. The [database matrix](../../scripts/test/test_runtime_database.py)
passed 514 checks covering the catalog, clients, native calls, records,
formats, journals, receivers and batch jobs. These are local service
results. The interrupted installed qualification used RC18.

The [journal recovery probe](../../scripts/test/runtime_journal_recovery_probe.py)
checked sealed captures, simultaneous writers with reversed commit order,
exact decimals, null values, missing clock data and altered images against
PostgreSQL 19. The two local clock configurations passed 37 checks in
total. Recovery creates one fresh job-local file. See the
[recovery procedure](../BACKUP_RESTORE.md#review-one-file-from-its-journal).

The field editing changes passed 73 display compiler and adapter checks
and 473 terminal checks. The local terminal probe selected an earlier
commit at both geometries. It verified cancellation, required confirmation
and compared the private result against the unchanged source.
The Docker SSH test repeats the workflow as a nonadministrative operator.

For schema 127 the [native RPG exercise](../../scripts/test/installed_toolchain_probe.py)
adds five application checks. A local build using the development compiler
and a private PostgreSQL 19 cluster exercised both source formats. It paused
at a fixed loop, stepped into an invoice calculation, read the exact
decimal value, cancelled execution, refused to continue after a source edit
and kept the original database connection. The terminal probe repeated the
prompt, help, step and cancellation path with both screen dimensions.
The [installed checks](../../scripts/test/fixtures/installed_checks.json)
subsequently passed on both preview images with command schema 130.

The earlier `92694fad` Full installation exposed two issues. Its event
panel labels the authorized `DSPLOG` command directly. The install verifier
now checks the older event label only for the recorded RC18 source.
The console then refused a power review after an order and a read-only SQL
query. A private PostgreSQL job reproduced the refusal even after rollback.
Power review now requires idle SQL, the original authorized console job
and a matching power option. The order and shutdown drill subsequently
passed on fresh media. Retain both earlier attempts as failed installations.

Both `17893e91` laboratory builds completed the console drills,
recovered the application on a blank virtual disk and ran the interrupted
maintenance and rollback checks. The SSH container passed the multiuser
exercise, including native RPG inspection and authority revocation.
The Full and Degraded images used earlier host utilities. Keep these
[tool findings](../DEPENDENCIES.md#verified-inputs) with their results.

Command schema 128 retains 199 definitions. The service and terminal
share selection rules for `WRKLIB`, `WRKMBRPDM` and `DSPPFM`. A request
for `LOCK(*UPDATE)` without commitment control now reports SQLSTATE
`25P01` before sending the row query. A PostgreSQL 19 probe checked both
screen sizes, the original job after refusal, explicit record locks,
an edited value and rollback. The command contract test passed with
171 partial definitions and 28 at level 3.

Schema 129 adds `DSPPFM DETAIL(*EDIT)` and conditional
`WRTPFM REVISION(...)` for a physical row. The previous PostgreSQL
matrix completed 528 checks on schema 128. Six additional checks on
schema 129 covered stale writes across two jobs, two updates in a
transaction, rollback, reused record numbers and duplicate input fields.
Both console sizes refused an old edit and F5 showed the second writer's
data. The catalog test covered all 199 commands and the RC18 application
upgrade drill passed 40 checks with the new fingerprint.

An eight-check PostgreSQL 19 probe compiled, ran and replaced a CL
program in the same temporary library as a database file of equal name.
Signing off retired that job's program, module, source and database file.
A separate job kept its own copies. Changing the module, adding a hard link,
replacing its inode or removing its manifest retained the entire job,
including the database file, for review.

Schema 130 retains 199 commands and adds connected jobs to `WRKACTJOB`,
`WRKJOB` and `DSPJOBLOG`. The [job exercise](../../scripts/test/test_runtime_job_metadata.py)
passed 79 checks including disconnect, sign-off and restart. Four Linux
identities passed 135 authority checks, including denial across profiles
and live revocation of both log commands. The terminal passed 480 checks
in the default build and 484 in the optional terminal build. The live
session probe navigated both screen sizes through the current job,
details, a bounded log review and refresh. The application upgrade from
RC18 passed 40 checks against the new command fingerprint. The complete
PostgreSQL 19 matrix passed 543 checks with no blocked cases. The library
suite passed 2,045 checks and left 61 environment-dependent cases separate.
The media preflight found both `lsblk` and `findmnt` at 2.42.4 and no
remaining builder tool differences. Both final ISO inventories confirmed
these tool versions.

The first local integration run after the connected job changes failed
an outdated three-field prompt assertion. Both batch fixtures now verify
the five parameters, the current-job default, the 1,024-event page and
the explicit batch selector. The full local rerun passed, including
the 16,384-event limit, PTF signature and transfer checks, database
backup and the order application after service and database failures.
These fixtures use one Linux identity. The four-identity authority
exercise above remains a separate check.

### Local terminal interoperability

The [client exercise](../../scripts/test/test_tn5250_local.py) passed 20
checks with tn5250 0.18.0 and repeated them with the locally installed
development build reporting 0.19.0. Each run used six jobs on one ordinary
account with two display sizes. It checked additional parameters, labels,
help on invalid input, library creation, filtered refresh, row selection, command revocation,
isolated temporary data, client loss and a clean sign-off. The exercise
changed a private catalog definition to verify denial, then restored it.

These results cover a client launched on the development host. No network
login, remote device policy or multi-account certification is implied.
See the [local procedure](../DEVELOPMENT.md#local-tn5250-experiment).

### Reproduce the service review

Set `BIN` to the private directory containing the runtime binaries, compilers,
native library and terminal probes. Prepare a new `QA` directory and the
[pinned test containers](../../scripts/test/fixture_images.py). Configure
the C and GnuCOBOL tools, development headers and libraries before running
the database and close checks. For a private SDK, use the environment
prepared by `configure_cobol` in the [workspace driver](../../scripts/test/test_workspace.py).
Follow the [order procedure](../architecture/orders.md#evidence-and-limits)
for the separate two-worker races.

```sh
umask 077
python3 -B scripts/test/test_command_surface.py --bin-dir "$BIN" \
  --evidence "$QA/commands.json"
python3 -B scripts/test/test_runtime_job_metadata.py --bin-dir "$BIN" \
  --evidence "$QA/job-details.json"
python3 -B scripts/test/test_runtime_authority_domain.py --bin-dir "$BIN" \
  --journal --journal-receivers --postgres-backup --evidence "$QA/authority.json"
python3 -B scripts/test/test_runtime_database.py --bin-dir "$BIN" --catalog \
  --clients --call --cobol --records --dds --journal --journal-receivers \
  --batch --decimal-data-areas \
  --evidence "$QA/database.json"
python3 -B scripts/test/test_runtime_database.py --bin-dir "$BIN" --call \
  --order-entry --evidence "$QA/entry.json"
python3 -B scripts/test/test_runtime_database.py --bin-dir "$BIN" --call \
  --cobol --order-close --order-close-concurrency --evidence "$QA/close.json"
```

## Application library recovery

The PostgreSQL 19 application drill restored 15 objects including a program
and data file with the same name, a private command and its original native
program. Seven damaged archives failed inspection and restore. The test
rebuilt a program from source, resolved a binding directory and refused
an application command after its program was replaced.

The local drill covered interrupted publication, aborted and committed votes,
a changed staged menu and two restarts. With the RC18 binaries supplied
to `--upgrade-from`, all 52 local checks passed. They include catalog migration
over a populated database with an attached authorization list. Verify the
source ISO and extracted binaries before running the earlier version.
See [selective saves](../BACKUP_RESTORE.md).

The first extension of this fixture exhausted its ten log names before
the final restart. The rerun used one new path for each startup. Both
application libraries were emptied with reviewed commands. The second
exercise used two real `l400-session` clients to check a stale update,
restore the accepted value and rebuild after restart. The new installed
inventory requires these ten checks as part of the 182 application checks.
The local run enforced the bootstrapped command catalog. A separate run
with four identities passed 137 authority checks. A user with change
rights on the source file and library could not delete it. After an
authorized removal and recreation, the original ID could not select
the replacement.

Use a private build of the runtime, bootstrap, `l400-session`, CL and C
compilers, and the runtime library in the same directory. Run as an
ordinary user.

```sh
python3 -B scripts/test/test_application_restore_local.py \
  --bin-dir "$BIN" --postgres-bin-dir "$PG_BIN" \
  --upgrade-from "$RC18_BIN" --evidence "$QA/restore-application.json"
```

The installed application checks passed on both profiles at `16976682`.
The local fixture uses the original account and boot. Review
[media loss](../BACKUP_RESTORE.md#full-disk-recovery) and recovery to a
selected journal point separately.

## Preview release checks

The PostgreSQL 19 service matrix passed 545 checks on the application
recovery revision. The first two attempts stopped on a missing DDS binary
and an interrupted COBOL link. Rebuilding the test binaries and running
the matrix separately completed all cases. The optional Berkeley DB SDK
passed 41 checks and the sled adapter passed 101. Six native compiler
profiles and 198 language tests passed. A second read matched the hashes
of all 198 test logs and 62 supporting files.

The Full build at `0d39b2a1` failed the release gate. All 862 Python
tests passed. Of the Rust tests, 2,723 passed, 62 were ignored and the
RPG transport test expected command schema 123 instead of 130. Preserve
this attempt as diagnostic evidence. The [transport check](../../libl400/tests/rpg_transport.rs)
now verifies the three required parameters and compares the advertised
source formats and default with the compiler's entry descriptor. The
seven transport checks and 26 schema and upgrade tests passed.

A separate diagnostic installation of that Full ISO exposed a missing
pair of `*MENU` checks in the diskless review inventory. The policy probe
requires authorized open and denies native execution even for the owner.
The [review tests](../../scripts/test/test_candidate_review.py) now compare
the shared types, C probe and inventory before boot and reject a transcript
without those checks. A fresh run with the corrected inventory verified
203 checks in a snapshot and 182 in a diskless guest. The original release
attempt remains failed. The [new build](preview-0.3.0-alpha.1.md) at
`16976682` completed both release gates with the corrected checks.

Linux® is the registered trademark of Linus Torvalds in the U.S. and other countries.
