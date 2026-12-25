# D07EX — RPG record I/O on the caller session

## Useful unit and actual connections

`IoProgram::bind_port` binds DCL-F schemas without loading a file into memory.
The interpreter and generated native RPG body now share a typed borrowed record
port. `libl400::rpg_records::CallerRecords` implements that port using the same
retained `l400_sql_session::Session` and existing `JobDriver`/`L400RCD` command
path. `JobView::with_rpg_records` statically connects the trusted host to its
existing `with_sql` facade. It does not open another connection or authenticate a
session from a name, hash or client flag. It is not an installed program entry.

This unit implements CHAIN, READ, READE, WRITE, UPDATE and DELETE. Caller code
explicitly binds each RPG alias to an authorized PF/LF cursor and member; OPEN
applies the existing job overrides and object/member/authority checks. READ/READE
request one record from the existing cursor. No file snapshot, local sorting or
second record store is introduced. PF mutations remain subject to the existing
backend rules; opening an LF does not authorize writes through it.

The additive `OPEN DETAIL(*YES)` result describes the actual resolved object,
member, access mode and field/key schema of that cursor. Metadata is obtained
before insertion. Omitting DETAIL preserves the old single STATUS table exactly.
A known incompatible schema keeps the acknowledged handle for explicit CLOSE;
a malformed acknowledgement poisons the caller session and is never retried.

## Finite contract

* Complete nonnullable CHAR/DEC record layouts and complete declared search keys
  are validated before execution. Values use the existing exact decimal/record
  codecs and typed JSON command arguments. No floating-point conversion.
* Update-capable bindings require the caller's explicit active transaction. The
  backend retains current record identity, version and transaction locks; an old
  read cannot authorize UPDATE after COMMIT/BEGIN. CLOSE does not release active
  transaction locks. BEGIN/COMMIT/ROLLBACK/CLOSE are never inferred on return or
  Drop. Caller SQL can inspect the same work before/between/after RPG executions.
* A returned record is validated completely before changing the RPG data
  structure. Authority/SQLSTATE failures propagate. Unknown effects or malformed
  replies make the same Session unusable: no reconnect, retry, replay or rollback
  promise. Already completed statements retain their effects for the caller.
* EOF and unsuccessful CHAIN follow the existing D04 cursor contract. Sequential
  reads require explicit repositioning afterwards. SETLL is rejected at binding:
  its current command result does not expose the RPG found/equal indicators, and
  probing with READ would consume/lock a record. No guessed indicator semantics.
* The Rust generated native I/O context contract changes from
  `RPG-FREE1-NATIVE-IO-1` to `RPG-FREE1-NATIVE-IO-2`; stale generated modules are
  rejected before entry and must be regenerated. Existing local service ABI2,
  C resource ABI3 and their descriptors are not reinterpreted.

The IBM reference remains explicit caller-owned resources/commitment scope, as
mapped from primary material already read in [D07ED](D07ED-borrowed-caller-resources.md).
Detailed local positioning, authority, member and lock rules remain those of
[D04](D04-record-cursors.md), not a claim of general IBM RPG/ODP compatibility.
New reads of IBM SETLL and commitment-control pages returned HTTP403 during this
unit; they were not retried or replaced with a route around the denial. No new
IBM semantics are asserted from an unread page.

## Evidence and remaining development

Real RPG parser/interpreter and generated native body, exact format codecs,
Session, JobDriver and wire Server execute in process. The storage, transaction
receipts, locks and LF order in the adapter fixture are explicitly synthetic.
The native example compiles generated RPG to native Rust using the existing GNU
Rust1.99 toolchain; it is not a hand-written replacement for RPG results. Its
storage port is scripted, independently of the core adapter fixture. The actual
PostgreSQL implementation and JobView host connection are compiled, not executed.

The unit tests cover shared uncommitted SQL visibility and explicit rollback,
member/LF traversal, all six operations, exact decimals above f64 precision,
transaction-current lock rejection, authority failure, retained handles and
uncertain/malformed results without partial copy-out or resend. Frontend and
native regressions preserve the previous in-memory and combined SQL profiles.
The native example lockfile is refreshed offline to include already-required
format-file dependencies; every registry version/checksum matches the existing
root/frontend locks. No new dependency or download.

Still **development**, not merely acceptance: connect this DCL-F binding to the
installed producer/configuration/entry/resource carrier for compiled cataloged
RPG programs; combine EXEC SQL and borrowed record operations in the same RPG
body; supply SETLL positioning indicators, partial keys, nullable indicators and
other supported database types. This unit rejects EXEC SQL inside its body;
caller SQL outside that body remains on the same Session. No claim of full RPG.

Still **not executed**: actual PF/LF persistence, engine transactions/locks,
installed JobSession/Worker/CALL, interactive terminal or human wait, Db2/SDK,
ISO/full/ARM64/musl/XML. F09/history/journal/recovery and its five excluded files
are untouched. No sockets, services, host permissions or credentials changed.
SLS/TIMI remain excluded; TN5250 and Code for IBM i remain future features.

Qualification receipts are local in
`evidence/d07ex-rpg-persistent-records-20261026/qualification.json`.

**Qualification:**311 distinct tests PASS (17 new), zero ignored in the selected suites; strict Clippy for core/tests, frontend/native all-targets; targeted Rust format and static TUI compilation PASS. Global format and installed tests are not qualified. Initial compile/fixture/lockfile/test-assertion failures were corrected and affected checks rerun; receipts preserve those failures.
