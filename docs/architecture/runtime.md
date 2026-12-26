# Runtime, terminal and catalog

**Waimanu Linux® distribution**

## Admission and job ownership

The installed supervisor starts the database and publishes the runtime
socket before enabling operators. The installer creates separate UIDs and
grants socket access through `l400users`. The primary console admits
`QSECOFR`. Additional local operators use tty2 through tty6. Optional SSH
entry requires a provisioned public key, the configured interface and address,
and a PTY. The forced command rejects remote commands, shell selection and
file transfer. Verify the host key before sign-on. `SIGNOFF` ends the job.
See [installed access](../../scripts/runtime/l400_installed_access.py),
[session entry](../../scripts/runtime/l400-session.sh) and [console operation](../CONSOLE.md).

[The service](../../libl400/src/service/mod.rs) obtains UID and primary GID
with `SO_PEERCRED` on a Unix stream. Before resolving the name and groups
or allocating any job, [peer admission](../../libl400/src/service/peer_namespace.rs)
checks both ID maps against procfs. A complete identity map can admit a real
UID 65534. Restricted maps must cover both credentials and exclude the
kernel's configured overflow IDs, even if a local account has that number.
Malformed, oversized or unauthenticated map data produces `CPF9898` without
a session. User input and environment variables cannot select the identity.

| Version 1 wire contract | Requirement |
| --- | --- |
| Envelope | Four-byte big-endian byte count and UTF-8 JSON, 1 byte through 1 MiB. Reject unknown fields and unsupported versions. |
| Request | `version`, `command`, string array `arguments` and optional `structured`. Preserve the command's invocation syntax. |
| Response | `version`, CPF `code`, `message`, optional `session` and structured results when available. |
| Server limits | Up to 128 active clients, 300-second read timeout and 5-second write timeout. |
| Session | One connection, one server-generated job ID, profile, UID, current library, library list and private `QTEMP`. |

The job context applies during the operation. `CALL` supplies a private
channel into that job, so record and SQL work can use its transaction.
A client disconnect ends access to the job. Closing the database session
rolls back uncommitted changes. A missing reply after dispatch can leave the
outcome unknown. Check the job log and resulting state before retrying a
mutation. A catalog write timeout before dispatch has no effects.

[Root ownership](../../libl400/src/service/lifetime.rs) ties every live
lease to the original lock and catalog directories. A name, an old status
file or another process acquiring the same root cannot authorize disposal.
Startup inspects retained `.jobs/<id>/QTEMP` trees. It does not prune them,
adopt old jobs or reconstruct missing scheduler metadata. New jobs get fresh
namespaces. A controlled stop or a dropped local handle alone cannot prove
all borrowers have exited.

An explicit interactive `SIGNOFF` finishes program resources, joins the job's
writers and checks the original directory descriptors and library ID.
The single-command clients `l400cmd` and `l400-session --command` also request
sign-off on their own connection after delivering the result. An inherited
program channel stays with the caller. Review a cleanup warning separately
from the command result. Retrying a completed mutation can duplicate work.

The [publication tracker](../../libl400/src/service/signoff/publications.rs)
keeps up to 64 live descriptors per job for private data areas, message
files, source files, source members, compiled programs and modules.
It accepts a compiled object only from the matching compiler operation
with the expected mode, size limit, toolchain and manifest. A replacement
must supply its own descriptor. The tracker captures each staged
inode before publication and records it only after the catalog audit
commits. An empty QTEMP also qualifies. An unknown file, alias, untracked
member, changed identity or pending catalog operation stops retirement
before the SQL transaction. A new process cannot reconstruct this evidence.

With no open SQL transaction the service verifies backend exit and retires
the job's PostgreSQL files, schema and role in one transaction. Logical files
go first. Permanent bases, audit and record history survive. The service then
isolates the job directory without replacing an entry, verifies the inventory
again, removes the identified files and closes the empty directories. The
SQL commit and filesystem removal are separate steps. A failed acknowledgment
requires inspection.

An unexpected disconnect, a batch job, an uncertain close, a changed
identity, an outstanding borrower or unrecognized content leaves the
namespace for review. Private local record and queue stores need their
own storage checks and remain outside automatic removal.

## Objects and authority

[Object resolution](../../libl400/src/object.rs) validates each path component
before joining it to a library. Command-specific naming limits may be tighter.
Check the requested type while walking the current library or library list.
A persistent `user.l400.id` distinguishes an object from a later occupant of
its name. A rename preserves identity. Destructive confirmations must still
match the current object ID.

The filesystem catalog stores type, attribute, owner, UID, dates and other
metadata as xattrs. A typed lookup and authority check precede access. For a
program or command, `CHKOBJINT` also examines the toolchain manifest and
payload. A library check covers the directory itself. Check its children
separately. Database files have their own [integrity rules](data.md).

| Effective authority | Typical operations |
| --- | --- |
| `*EXCLUDE` | Deny access. |
| `*USE` | Read, or execute an eligible program. |
| `*CHANGE` | Read and mutate data, including an update lock. |
| `*ALL` | Administer authorities and object-specific management operations. |

[Authority resolution](../../libl400/src/auth.rs) starts with the owner,
then an explicit private entry, a linked authorization-list entry where
supported, the strongest matching group, and finally `*PUBLIC`. An explicit
private exclusion wins over a group grant. Missing authority denies access.
Keep the versioned manifest, flat entries, numeric projection and group
metadata consistent through `GRTOBJAUT` and `RVKOBJAUT`. Never edit xattrs by
hand. The [granular representation](../../libl400/src/service/authority.rs)
is an explicit, journaled message-queue migration. It distinguishes object
operation, management, existence, alteration and reference from read, execute,
add, update and delete. Inspection or a proposed plan does not activate it.

[Authorization lists](../../libl400/src/service/catalog/autl.rs) allow one
list per target, up to 32 members and 32 targets per list. A member grant can
be `*USE`, `*CHANGE` or `*EXCLUDE`. Each member binds a profile to its UID.
Check `REV` before an edit. Linking requires administrative authority on list
and target. An empty target set and confirmation precede deletion. The
filesystem tracks both directions and projects list grants onto the target.
Unlink before operations that would lose those references. `DOMAIN(*DATABASE)`
selects a separate list namespace for persistent qualified PF/LF objects.
Database changes lock the affected definitions and update grants and history
together. A downgrade can disconnect affected SQL sessions even if the
administrator's operation later fails. Recheck `DSPAUTL` before reconnecting.

## Publication, observation and failure

[Catalog writers](../../libl400/src/service/filesystem.rs) stage content,
validate identities and record durable intents before publishing changes.
A regular object copy strips elevated mode bits and assigns the destination
its own grants. Renames and deletes must respect active users and registered
dependencies. Completed operations move into `.catalog-audit`.
**Retained intent or staging blocks normal startup.** Preserve it for
offline inspection. Production `initialize_retaining` does not replay,
repair or discard an old intent. Replay fixtures only exercise historical
algorithms. Use the [recovery guide](../BACKUP_RESTORE.md).

`DSPAUD SCOPE(*CATALOG)` filters completed events by authenticated actor UID.
`USER(*ALL)` requires current `QSYS *ALL`. Use an exclusive `BEFORE` cursor
with the reported timestamp and ID, with 1–64 entries per page. This history
does not cover every denial or data mutation. `DSPPOLICY SCOPE(*RUNTIME)`
reports the current admission policy, captured job budget and program limits.
See [job dispatch](jobs.md) and [effective kernel protection](kernel-policy.md).

## Verification and open work

Run `cargo test -p l400 --locked service::` for service fixtures. The scripts
under `scripts/test/` exercise independent boundaries.

- `test_runtime_authority_domain.py` uses real distinct principals. A blocked
  identity matrix remains incomplete. `test_runtime_unmapped_peer.py` needs
  its specific restricted map and can skip with exit 77.
- `test_catalog_audit_view.py` and `test_runtime_policy_view.py` check
  authenticated views. `test_ssh_terminal_entry.py` checks forced entry.
- `test_ci_iso_install.py --terminal-pair` exercises two simultaneous jobs
  at 80×24 and 132×27 from an isolated guest, including a second boot.

A separate network display protocol remains future work. It would need
bounded session negotiation, escaped and fragmented records, terminal model
and character conversion, field protection and cursor semantics, authenticated
application access, clean disconnect and independent client traces. SSH
terminal evidence covers only the implemented PTY path.

Linux® is the registered trademark of Linus Torvalds in the U.S. and other countries.
