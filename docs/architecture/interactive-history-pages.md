# Bounded interactive history pages

Interactive history records authenticated command intents and observed responses.
It does not certify effects, durability of command targets, or exactly-once
execution. Command arguments, message bodies and SQL credentials are not stored.

The original version 1 header remains readable. Once its 1024-event active page
is full, the next append publishes an immutable archive and atomically replaces
the header with version 2. The header binds archive SHA-256 digests to the same
session, UID/profile and history-directory device/inode. Every archive additionally
binds its ordinal. Global event/request sequences continue across page boundaries;
an intent and its response may occupy different pages.

Limits are 16 pages per session, 1024 events and 256 KiB per page, and 1024
retained sessions. Both intent and response capacity are reserved before dispatch.
Reaching the whole-session limit rejects new commands before their effect. There
is no automatic deletion, truncation, retention rotation or adoption of an old
session by a new connection. The bounded storage allowance is approximately
4 MiB per session, plus filesystem metadata. This is a finite development limit,
not an operational retention policy or a total-volume guarantee.

Archive publication uses private files, fsync and Linux RENAME_NOREPLACE;
existing archives must match exactly and are never replaced. The header is the
commit point. An interrupted publication can leave one inert archive only when
its bytes exactly reproduce the full active prefix already committed in the old
header. Startup validates it without advancing history. A missing, corrupt,
foreign, linked or unexpected page fails closed. Uncertain writes poison the
manager until explicit restart. These rules do not constitute a completed
power-loss/filesystem fault acceptance gate.

L400DSPSESSIONLOG returns at most 128 rows per response. Continue with FROM(last
returned sequence + 1); a response with additional matching rows advertises the
next FROM value in its status message. CLASS filters retain their existing
meaning. The seven table columns and command metadata schema are unchanged.
Reading a page does not alter history. Current reads reconstruct the bounded
logical session in memory; streaming large histories is not claimed. Startup
also revalidates archive entries against their owning history. Performance at
the maximum number of full sessions has not been qualified.

Unit coverage exercises legacy migration, nested requests crossing a boundary,
pagination without missing or repeated sequences, reopen, full-session result
reservation, interrupted publication, linkage rejection and immutable corruption
rejection. Native PostgreSQL/record and batch polling fixtures qualify the real
clients separately. Installed ISO, ARM64 enforcement and operational retention
remain independent acceptance requirements.
