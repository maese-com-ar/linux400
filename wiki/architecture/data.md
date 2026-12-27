# Files, transactions and journals

**Waimanu Linux® distribution**

## Choose the correct data path

| Path | Ownership and persistence |
| --- | --- |
| [Direct PF/LF library](../../libl400/src/db.rs) | Embedded sled data. `PF_MEMBER` is the default physical member. Logical indexes use `LF_IDX_<name>`. Queue storage uses `DTAQ`. A direct library test does not exercise service authentication. |
| [Service data ports](../../libl400/src/data/session.rs) | Internal `Engine` and `JobSession` traits carry authenticated context, catalog lookup, command handling, record operations and transaction state. Shared orchestration lives in `libl400/src/data/`. |
| [PostgreSQL adapter](../../libl400/src/postgres/mod.rs) | Explicitly configured integrated SQL and record service. One restricted connection per job. A separate administrative connection performs DDL and catalog management. |
| [Optional native store](../../libl400/src/bdb_native.rs) | A separately qualified development backend. Consult [dependencies](../DEPENDENCIES.md) before building its SDK. |

Use the [owned storage handles](../../libl400/src/storage/sled_handles.rs)
for direct storage operations. `SledDb`, `SledTree` and `SledIter` preserve
the original lifetime through derived trees and iterators. Keep the handle
and propagate errors from operations such as `len()` and `tree_names()`.
There is no raw database reference to extract or pass between untrusted
callers. A matching pathname cannot replace a service-issued lease. An
additional integrated provider would need transaction, catalog, authority,
cursor, cancellation and recovery parity tests.

## Integrated files and access

The installed service uses PostgreSQL 19. Access to its socket and private
configuration is restricted. A non-login role represents the UID's grants.
Each job has a separate role inheriting those grants, with isolated access
to its own temporary schema. File views use invoker rights. Verify both
[object authority](runtime.md) and the database grants, including revocation
on an open connection. Closing the job rolls back its pending transaction.
Committed private objects and roles may remain isolated after restart.
Account for their storage until safe reclamation is qualified.

- A physical file (PF) has typed fields and members. The server assigns
  positive member-local relative record numbers (RRNs). `UNIQUE(*YES)`
  enforces keys per member. A logical file (LF) references a PF through
  a view and an index maintained in the same transaction.
- SQL names take the form `library.file` and expose the first member.
  Record operations can select other members. `DSPFD` describes access
  paths, formats and members. `DSPFFD` reports fields. `DSPDBR` reports
  authorized dependencies. `CHKOBJINT` checks the definition, stored source,
  relations, indexes, triggers, members and RRN invariants without repairing.
- `CPYOBJ` takes a committed snapshot and gives the copy its own identity
  and owner. A PF copy can omit data. An LF copy retains its base PF.
  Perform catalog changes outside application transactions.
- Distinguish empty text from NULL. Transfer signed 64-bit integers and
  exact decimal values as text. The database supports up to 63 decimal
  digits and applies its declared scale. Check language limits separately.
  [Date and time fields](../../libl400/src/postgres/temporal.rs) use
  `YYYY-MM-DD`, `HH:MM:SS` and `YYYY-MM-DD HH:MM:SS.ffffff`, with years
  0001–9999 and no time zones. Timestamp input may omit the fraction or
  supply one to six digits. Presentation always includes six.

## Record cursor contract

[Record operations](../../libl400/src/postgres/records.rs) share the SQL
transaction, including `STRCMTCTL`, `COMMIT` and `ROLLBACK`. A job can hold
64 named cursors. Check the CPF result first. On success the status table
uses `00` for success, `10` for end or a different key on an equal read and
`23` for a missing search key. A returned row includes its RRN.

```text
L400RCD OP(OPEN) ID(BAL) FILE(QGPL/BALANCES) MODE(*INPUT)
L400RCD OP(SETLL) ID(BAL) KEYS('["A001"]')
L400RCD OP(READ) ID(BAL)
L400RCD OP(CLOSE) ID(BAL)
```

[Overrides](../../libl400/src/postgres/overrides.rs) apply at open.
`OVRDBF` can replace file, member or position. Walk the current call level,
then its ancestors, then the job. A replacement filename becomes the lookup
key at the next level. Resolve and authorize the final target. Use
`DSPOVR MRGOVR(*YES)` to inspect the effective chain. `DLTOVR` removes the
selected scope. Returning from a call drops its own overrides even on error.
There are at most 128 overrides.

| Operation | Position or effect |
| --- | --- |
| `SETLL` / `SETGT` | Position before or after a typed key prefix without consuming a row. Support `*START` and `*END`. RRN positioning requires an unkeyed PF. |
| `READ` / `READP` | Return the next or previous row. Changing direction steps to the strict neighbor. |
| `CHAIN` | Find the first matching key prefix or an exact PF RRN. A miss exhausts the cursor. |
| `READE` / `READPE` | Read an adjacent matching key. A mismatch or end remains exhausted until a new position or search. |
| `WRITE` / `UPDATE` / `DELETE` | Require a PF opened for update. Update and delete require a current locked row from the same transaction. |

Ordering uses typed components with declared direction, NULL last ascending
and first descending, then ascending RRN. Reverse traversal inverts the
whole order. A concurrent commit can affect a read-committed scan. A close
leaves transaction locks in place. After a transaction boundary, read again.
The mutation path rechecks the lock and row version because savepoint
rollback can release a lock. A failed update invalidates the selection.

The initial lock wait is two seconds. Engine requests have a 30-second
budget. Presentation results are bounded to 1,000 rows and 512 KiB of
content. A row can occupy memory before it is checked. A timeout or lost
reply does not prove an autocommit write failed.

## Journal and recovery

The data change and its journal images commit together. An administrator
with current `*ALL` on a permanent PF can inspect committed metadata using
`L400DSPJRN FILE(QGPL/BALANCES) FROMSEQ(1) MAXENT(128)`. Validate the
lookahead row as well as the returned page. Sequence allocation order is
not commit order. A later commit can expose an older sequence.

[Receivers](../../libl400/src/postgres/journal_receivers.rs) are sealed
repeatable-read copies. `L400JRNRCV` supports `CREATE`, `LIST`, `HISTORY`
and confirmed `DELETE` with reviewed name and ID. Create and delete require
ended commitment control. A PF can have 32 active receivers, each up to
4,096 events and 16 MiB of logical content. Reject an oversized capture
as a unit. Snapshots can overlap. Deleting one preserves the original journal.
Metadata views expose no row images. There is no automatic purge.

The [recovery path](../../libl400/src/postgres/journal_receivers/recovery.rs)
supports `POINTS` and `RECOVER`. It checks the capture receipt, source
identity, aggregate bounds and original journal images. Each member and
record number has an independent before/after chain. A single transaction
creates a private PF, checks the typed round trip and records `JRNRECOVER`.
The original PF and other jobs stay unchanged.

For `ATUTC`, each time group includes every event at the same verified
commit instant. A commit omitted by the capture limits the available
prefix. The service checks transaction age, writer identity and timestamps
against the [PostgreSQL commit history](https://www.postgresql.org/docs/current/functions-info.html#FUNCTIONS-COMMIT-TIMESTAMP).
Recovery of the entire receiver works without that clock. See the
[operator procedure](../BACKUP_RESTORE.md#review-one-file-from-its-journal).

The [component backup](../../libl400/src/postgres/backup.rs) supports
database majors 18 and 19. `l400-pg-backup` captures one exported snapshot,
verifies the inventory and restores into an isolated empty target. Confirm
identity mappings, grants, catalog level and service reopen. Use [system
recovery](../BACKUP_RESTORE.md) when state also spans the filesystem.

## Checks

Run `cargo test --locked -p l400 test_pf` and
`cargo test --locked -p l400 journal`. The integrated probes under
`scripts/test/` include `runtime_record_probe.py`, `runtime_override_probe.py`,
`runtime_journal_probe.py`, `runtime_journal_receiver_probe.py`,
`runtime_journal_recovery_probe.py` and
`test_postgresql_backup_local.py`. Retain actual role, transaction and
restart evidence. A direct-store test cannot qualify a database migration.

Linux® is the registered trademark of Linus Torvalds in the U.S. and other countries.
