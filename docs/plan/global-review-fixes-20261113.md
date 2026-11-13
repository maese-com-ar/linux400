# Global review corrections — 2026-11-13

Published base: `23a4b3d1532f3537db352bf169257e350097e339`.
Frozen lot47: `a1233b79bbbb1ed4ef6a0f682e4def9751c1e91f`, preserved in its
original clean checkout with original inventory/receipts. Its global review failed
with one P2 and two P3; it receives no retrospective LGTM. This separate local
worktree adds red reproduction `279a8b687c26f55c0f79a78a71341fa75f070b14`,
qualified Rust `077db2167247911229984c080c0b8a58f5ff0a4b`, and this documentation.
The resulting candidate is lot50 after published base, distinct from the older
42-commit lot already published through23a4b3d. No publication is authorized here.
Final global review of the complete candidate including this documentation is
recorded separately in the final review receipt; scoped review is not global approval.

## P2: immediate administrative BEGIN health fence

Both `Borrow::transaction` and `Builder::start` now use the existing `Permit::finish`
on the actual PostgreSQL BEGIN result. This preserves native error/fatal classification
and checks authority after success. It does not reconnect, replay, revoke the whole
Original, or turn existing transaction Drop rollback behavior into a rollback receipt.

Four real PostgreSQL18.6 fixture cases exercised both constructors with actual
administrative transport cuts or termination of the exact owned backend. Red tests
failed the immediate-health assertion in all four: health usable=true. The later
public INSERT already failed through the Admin state check and marker remained0;
red does NOT demonstrate successful reuse. Green observes usable=false immediately,
native PostgreSQL error retained, public reuse rejected and marker0. FATAL server
ErrorResponse57P01 is independently observed by the relay; the synchronous caller
can see native closed-connection error without SQLSTATE. Neither observation is
substituted for the other. The real administrative23505 control still passes without
poisoning the live Job; no blanket fence for recoverable SQL errors was introduced.

## P3: preserve request and close native causes

The actual serve_connection merge now returns public `RequestCloseFailure` when both
request and SQL close fail. `request_error()` and `close_error()` retain both original
io::Errors and native sources; Error::source selects close as primary. Single-error
branches preserve their existing native types/kinds. Three unit tests cover actual
serde_json/PostgreSQL-config errors, all outcome combinations and sentinel redaction.
Wrapper Display/Debug omit cause messages. Explicitly formatting sources/accessors
can expose native content: this is not a universal secret-redaction layer. Tests use
no real credentials. These unit tests do not claim another real transport scenario
or aggregation of later interactive-log failures.

## P3: distinguish marker evidence

The threaded ACK-cut case checks final marker1, without sampling initial0. Only the
separate earlier wire case explicitly samples0→1. The original batch document now
states this distinction; neither test borrows the other's evidence.

## Exact qualification and scope

120 distinct PASS on077db216:4 new actual-PG BEGIN cases +16 wire regressions +28
other actual-PG cases +72 noSQL/abstract cases. The latter includes3 new error-chain
tests and69 regressions. Seven new tests plus113 regressions; repetitions/red failures
are not added. Two existing SQL deadline cases remain labeled controlled scheduling
injection on PostgreSQL, not pure transport reproduction. Pure-transport causes for
cancel-send timeout/second collection timeout remain unobserved. Retained native
error/client uncertainty does not prove transaction outcome, delivery or exactly-once.

Real Cargo default-feature l400/sled, locked dependencies, Rust1.99.1, jobs1,
dev/test debug0 and incremental disabled. Test panic=unwind does not establish
production panic=abort containment. Lib check, strict lib+tests Clippy and affected
format pass. No daemon/native-BDB/remote-CI/global acceptance claim.
Final successful runner phases total245.26s; including red build/reproduction357.55s
accumulated commands, not a continuous window or reopening of an old account.
Soft observed-resource monitor uses8GiB disk reserve and14GiB memory stop on16GiB;
it is not a hard quota. Per-command and SQL timeouts bound own fixtures and wait/reap.
Exact times/resources/commands/binary hashes are in qualification-summary and receipts.

Fixture official image: `docker.io/library/postgres@sha256:e3d24f6906d0760bf4da0dae872415391ededefad23fd471c47dc53b0ddf3c42`.
Network-none, no published ports, no privilege/host data mounts; synthetic roles and
credentials live only in private tmpfs. No password/config/server-log export.
Cleanup receipt separately records owned DB/role/backend counts and removal. Source,
configuration, compact evidence and original red failures have verified same-Cloud
bundle/fresh-bare readback. Same filesystem is NOT an external backup; existing LF
external package remains unchanged. Own inactive target/raw outputs may be removed
only after readback. No previous helper or uncertain historical resource is adopted.

## Remaining gates

RetainOnly remains a phase restriction; pre-existing explicit destructive commands
are not globally removed. Ended, retirement, wire normal, replay/repair and global
cleanup remain closed. Full Session/worker/native/SQL-wide atomicity acceptance is
not inferred. Delivery NotRecorded; external effects NotAttested. Typed durable
result for jobs without Child is deferred until this global review closes.
Protections remain unknown because previously denied queries are not retried;
remote CI has not run for this local SHA and is not approved. No push/Space/PR change,
merge/tag/release/deploy. Historical4bb1f7e/34867 remains uncertain and untouched.
