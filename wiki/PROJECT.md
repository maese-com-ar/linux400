# Project status

**Waimanu Linux® distribution**

**Experimental alpha.** The [public distribution](https://github.com/maese-com-ar/linux400-releases)
identifies each release by source commit, ISO checksums and container digest.
The earlier [private preview](plan/preview-0.3.0-alpha.1.md) at `16976682`
passed installation, functional recovery, upgrade and rollback on x86_64
UEFI guests. Its hashes identify only those private files.
The alpha requires technical tests on the final build. It excludes the
24-hour endurance runs. Reference capacity, 10 GiB recovery and independent
operator acceptance remain separate objectives.

## Preview scope

The distribution label is `0.3.0-alpha.3`. Its numeric maintenance level
is `0.3.0`. Read both values from the [manifest](../libl400/Cargo.toml)
using the [version helper](../scripts/build/release_version.py).
The current [matrix](COMMAND_MATRIX.md) has 199 definitions. The console
supports field editing, additional prompt parameters, keyword labels,
diagnostic help on visible CPF messages, per-profile menus,
qualified job names, [live connections](CONSOLE.md#inspect-connected-jobs),
queue selection, operator inquiries and local save
file review. The record editor detects a changed database row before
replacing it. The runtime can distinguish a program from a database file of
the same name and restore supported application libraries. Operators
can review a journaled physical file in QTEMP at a sealed capture or
an available UTC commit time.

The [native RPG debugger](architecture/languages.md#step-through-a-compiled-rpg-program)
can inspect newly compiled free-form and fixed-column calculations in the
calling job. It supports stepping into a procedure and reading its variables
while the caller retains its database session.

The [local TN5250 experiment](DEVELOPMENT.md#local-tn5250-experiment)
connects a client started by a development account to a private job. It
exercises menus, command prompts and row options. Installed and container
terminals retain their existing SSH access policy.

No independent operational fidelity score has been established.

## What the system does

| Capability | Implementation and boundary |
| --- | --- |
| Interactive work | Local console and SSH sessions, per-job context, command help, source editing and operations views. Some administrative actions require the local console. See [console](CONSOLE.md). |
| Objects and authority | Libraries, typed objects, profile and group rights, authorization lists and audit. The authenticated service checks identity and job scope. Full also checks [kernel policy](architecture/kernel-policy.md). |
| Data | Configured PostgreSQL service shares record and SQL transactions. Direct file and queue APIs use local stores. See [data contracts](architecture/data.md). |
| Work management | Jobs, queues, subsystem routing, messages, writers and spool records. Recovery must distinguish pending work from uncertain external effects. See [jobs](architecture/jobs.md). |
| Development | CL, C, COBOL and RPG tools, source members, record and display formats, printer output and service bindings. Supported constructs vary by tool. See [languages](architecture/languages.md). |
| Application | Order entry, search, stock, journal checks, concurrent sessions and batch close. See [order processing](architecture/orders.md). |
| Operations | Selective object and application library saves, checked restore, offline recovery, signed maintenance and rollback. See [recovery](BACKUP_RESTORE.md) and [updates](PTF_FORMAT.md). |

## Evidence by revision

| Revision | Evidence | Remaining work |
| --- | --- | --- |
| [`16976682`, preview](plan/preview-0.3.0-alpha.1.md) | Both installation profiles, disk loss, interrupted maintenance, upgrade, rollback, two SSH image trials and a separate 32-profile exercise | Reference load and 10 GiB recovery on these ISOs, independent operators, dependency and license review, release decisions. |
| `0be8d35fa85e`, RC18 | Both installed profiles, recovery after disk loss, upgrade and rollback, 600-second capacity baseline | Review the uninterrupted 24-hour run per profile, operator exercises, dependency constraints and licensing. |
| `468b896590fd`, maintenance changes | Local backup and installer checks, signed packages, simulated GitHub Releases, local application and removal, terminal tests | Rebuild both profiles and repeat the installed checks. No live release was created by these tests. |
| `17893e91`, local preview exercise | Both UEFI installations, disk-only restarts, two SSH sessions, console orders, offline restore, maintenance interruption and rollback | Repeat on the distribution images with the [corrected tool paths](DEPENDENCIES.md). This run did not measure reference capacity. |

The [development plan](plan/implementation_plan.md) gives the exit criteria.
The [checkpoint](plan/resume.md) identifies where to resume. A build, a CI
result or a signed file alone cannot close the acceptance review.

Linux® is the registered trademark of Linus Torvalds in the U.S. and other countries.
