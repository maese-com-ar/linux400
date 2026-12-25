# Live WRKJOB lifecycle evidence, 2026-11-12

## Why this increment belongs to the master plan

The master plan D05 requires orderly job termination/recovery; R05/F05 includes
job diagnostics, and G00 requires real evidence or explicit absence. A05/G05
still require the complete stop/restart/no-duplicate-effect scenarios. Another
catalog declaration would not close those gaps. This increment instead connects
two existing real producers to the existing WRKJOB JOB(number) consumer.

Before this change, Process::poll/Drop actually waited an owned child and
Control::exited kept outcome/groups, but ChildReaped evidence existed only in
cfg(test). Job::finish_with_report already produced ResourceCleanup, stored in
Processes._resource_cleanup, without an operator-facing scoped projection.
WRKJOB showed durable status/result and process samples, not those observations.

Now WRKJOB JOB(number) keeps its original first table and text and adds a bounded
FACT/OBSERVATION table plus text. It distinguishes an actual owned primary wait,
the last resource finish boundary, service work at sample, and missing evidence.
No new command, ledger, scheduler version/state or disposition is introduced.

## Actual sources and association

A private, non-serializable ReapedChild is emitted next to successful owned
Child::wait, using ProcessIdentity captured before releasing the PID. It retains
the original runtime lease. Control accepts the observation only on its existing
matching primary-exit path. Inspection requires the same original runtime and
selected process identity. Outcome, empty groups, missing PID or durable ending
stage cannot manufacture this receipt. It reports leader wait only, not complete
process-group/tree death or a natural/controlled-termination success claim.

ResourceCleanup still comes from actual Job::finish_with_report. Its private
scope now records original lease, Session and UID. Active linked-Rust/no-SQL
association is checked with the existing actual owner/mark verifier before
finish; SQL, embedding or unverified owners do not get a positive projection.
The empty-job observation says NO_ACTIVE_RESOURCE_OBSERVED, never ClosedNoSql.
The label is LAST_RESOURCE_FINISH_BOUNDARY, not a present/full-Session closure
claim; a later RPC/unwind can exist. SERVICE_WORK is only the existing activity
sample, not proof that every reference has closed.

The new getter never invokes finish, waits a child, signals, joins, claims work,
repairs, replays, samples /proc or mutates scheduler state. WRKJOB's pre-existing
process sampling is unchanged. Scope/identity/authority checks occur before and
after the live sample. The scheduler lock is released before Control.state;
that lock is released before scheduler revalidation, preserving state→store
ordering. The test synchronizes at this real boundary and verifies store can
be acquired while the query waits for Control.state.

## Deliberate live-only limit

Manager removes Control after settlement. Later history queries say UNAVAILABLE,
even if status/result/stage looks successful; no receipt is reconstructed.
In-flight queries observe a live object at sample time and revalidate association;
this is not an atomic snapshot through peer delivery. There is no new retention
cache or durable evidence ledger. Retirement of live bookkeeping is not namespace
retirement. Tables always preserve RetainOnly, caller delivery NotRecorded,
external effects NotAttested and Session/QTEMP/group closure NOT_CERTIFIED.

A related actual ownership bug was corrected at the same child boundary:
uncontrolled poll previously used try_wait (releasing PID), while Drop could
signal its old group afterward. Both poll paths now use WNOWAIT before group
cleanup and owned wait, then release signal ownership. Drop and a later poll do
not re-signal a released PID. The regression uses an actual own /bin/true child;
it does not force dangerous PID reuse or claim escaped-descendant/cgroup closure.

## Qualification and corrected failures

Exact Rust2730c08ae7d806fb9ee2e128b0fbac7c6dddfd72:367 distinct tests PASS,
11 new and356 affected regressions. Ten new live-diagnostic cases cover actual
owned wait in WRKJOB, metadata that cannot mint it, actual empty Resource finish,
foreign Session/root association, unavailable after Control retirement,
cancellation/catalog revocation/substitution, lock ordering and original Owner
loss. One new CALL case covers signal ownership after uncontrolled reap.
Regressions include CALL, existing job lists/legacy behavior, cleanup/cancellation
wrappers and the previous343 library tests. The same real Service.batch owner
is used; tests do not replace production types or forge receipt constructors.

All29 final commands returned0 including production lib check, strict Clippy
-D warnings, changed-source format and diff check. Independent exact-source
static scoped LGTM, no P1/P2 remaining; reviewer ran no tests. Rust1.99.1,
real locked/offline default-feature Cargo, jobs1/debug0/incremental0, Sled/new
own one-UID fixtures.267 cached archives match Cargo.lock checksums. No pins,
locks, permissions, credentials or security configuration changed.

Failures remain preserved: a missing test clock qualification was caught
statically before compilation. The first two attempts failed fixture construction
because Service already owned the scheduler; inheriting TLS scope did not permit
a second owner and was not a remedy for that exclusive lock. The fixture now
uses the exact existing service.batch, without removing or weakening locks.
The third run passed tests/check but strict Clippy requested collapsing an if;
fixed without suppression, then the entire final-source selection reran.

Final qualification126.69s; four attempts452.18s accumulated runner time, not a
continuous wall-clock window. All recorded children waited and groups absent.
Observed final-run peak memory2,808,426,496B, target610,574,336B including transient
linking, minimum free31,063,248,896B. Resources16GiB/4CPU, jobs1,8GiB disk reserve/
14GiB memory stop, soft monitoring only; no strict quota or old budget reused.

## Acceptance boundaries and next step

This is core WRKJOB text/structured-query qualification plus the actual owned
child wait path and an actual empty resource finish. It is not full runtime
batch execution, active Resource callback closure, TUI/FFI rendering, real ENDJOB/
HLDJOB, controlled ClosedNoSql, multiUID, SQL/nativeBDB, atomic IO/global recovery,
whole Session/raw Db/Tree closure, remote CI or complete preliminary acceptance.
The existing ignored native controlled-cleanup fixture remains unexecuted;
its successful no-SQL Resource close requires its own measured, reviewed scope.
G05/A05 and the preliminary version remain open. No historical record is promoted.

Next useful work is qualification of original association and finish observations
with a genuinely active linked-Rust/no-SQL Resource, including failed/retained/
unwound close. The full controlled-ENDJOB fixture is separate from that ordinary
boundary and this diagnostic. Do not add more declaration-only layers or infer
Ended from any of these facts. Ended, destructive retirement, normal wire,
effective disposition, repair and replay remain closed in this phase.

Source/configuration, commands, failed/final logs and review are retained in a
new locally recoverable packet, verified in an independent Git object database
before removing own inactive regenerable outputs. Local is not external backup.
Original checkouts, SDK, prior unique evidence, last external LF backup and
historical uncertain4bb1f7e remain untouched. No push, PR/metadata, Space, Notion,
merge, tag, release or deploy. Publication remains unauthorized for post-LF work.
