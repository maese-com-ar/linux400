# R07/F06: sealed per-file receivers and manual retention

Decision, 2026-10-18: add catalog-backed receivers for the PostgreSQL journal.
This increment is a Linux/400 extension, not IBM `*JRN`/`*JRNRCV` objects or
an active journal switch. The permanent PF remains the authority and identity
boundary. No object-type/kernel allowlist change is involved.

`L400JRNRCV FILE(lib/pf) OP(CREATE) RCV(name)` atomically copies the committed
journal events and their before/after images in one repeatable-read transaction.
The receiver is sealed: supported commands cannot append to or replace it.
It records its immutable ID, capture-time names, creator UID/job, row count,
logical UTF-8 byte estimate, minimum/maximum allocated sequence and capture
timestamp. Those sequences and timestamps are not commit watermarks. Each
capture is an independent snapshot, can overlap another receiver and can omit
an older uncommitted sequence that appears later. No existing journal entry is
reassigned, deleted or truncated, and no missing historical identity is inferred.

`OP(LIST)` lists active receivers. `L400DSPJRN FILE(...) RCVID(id)` reads only
their bounded metadata, retaining the existing D04A columns and pagination
warning. Record images remain internal and inaccessible through these commands.
Every operation revalidates the permanent PF binding and current `*ALL` in its
administrative transaction. QTEMP/LF are rejected. User SQL obtains no additional
table privileges. CREATE/DELETE require ended job commitment control; a failed
capture publishes neither a receiver nor a lifecycle event.

Retention defaults to KEEP indefinitely. No age policy or automatic purge is
invented. `OP(DELETE) RCV(reviewed_name) RCVID(reviewed_id) CONFIRM(*YES)` removes
only that sealed copy, with a durable deletion manifest in the same transaction.
Names may be reused after deletion, but IDs must not be substituted: stale IDs
fail. `OP(HISTORY)` reads bounded creation/deletion manifests for the currently
authorized PF; historical numeric UID/job values are stored observations, not
NSS-resolved person identities. Receiver storage is trusted PostgreSQL state,
not a cryptographically signed or tamper-evident archive.

At most 32 active receivers per PF, 4096 events and 16 MiB of logical image/text
bytes per receiver are admitted. Exceeding a limit fails the whole capture,
without truncation or eviction. LIST/HISTORY use FROMID inclusive and MAXENT
1..128 with explicit next-page information. These are per-operation/per-PF
bounds, not global disk quotas or a hard PostgreSQL memory bound. Capturing or
deleting a receiver does not change the source journal. A PF with retained
receivers cannot be deleted; rename preserves the object ID and captures keep
their original names. Copied PFs do not inherit receivers.

Catalog v6 -> v7 adds the private tables and object/sequence journal index in one
migration transaction, preserving existing journal rows, records and authorities.
The runtime remains exclusively leased; migration failure rolls back rather
than proceeding with a partial schema. No production database is migrated by
the development fixtures.

Still pending: `*JRN`/`*JRNRCV` object lifecycle, active binding/switch/rotation,
safe source-journal retention across in-flight commits, operational age policies,
durable historical identity provenance, replay, recovery checkpoints, consistent
backup/restore and installed crash acceptance. Receivers are stored in the same
database and contain events rather than a complete file image; their existence
does not constitute a usable backup or recovery capability.
