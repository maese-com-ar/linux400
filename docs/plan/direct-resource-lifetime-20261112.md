# Direct RunningJob/Active original lifetime — 2026-11-12

## Concrete gap and original plan

The [active linked-Rust finish](active-rust-resource-finish-20261112.md) qualified
ordinary teardown, but its entry used the service wrapper's ambient lifetime.
Direct RunningJob/Active consumers still accepted new work after the original
Service closed, could replace a foreign ambient original, and could release the
root lock while an actual Resource context remained. Eleven real red cases
failed on c9ce57b, demonstrating these gaps rather than merely asserting RetainOnly.
This increment closes that bounded D05/F05/R05 consumer-lifetime gap. G00 gains
executed evidence. **G05/A05, full Session/global closure and release acceptance
remain open.** No new evaluator, ledger, wire entry, ending state or retirement API.

## Production integration

JobContext retains the original Service-issued Lease as its last field, after
host/residences/codes. Retained destroys an optional runtime before its context,
so the last original lease outlives that runtime field as well. The latter native
runtime ordering is statically reviewed; only noSQL linked Rust retention is executed.
No original is minted from paths, metadata, IDs, counter values or durable receipts.

Constructors and normal entry compare the captured original Arc with the actual
Session Lease, check current root/lock identity and liveness, and reject foreign
ambient lifetime/context before installing an authentic scope. An absent ambient
scope is allowed only by installing that actual Session's Lease/ExecutionContext.
Scope guards restore the caller on success, error and ordinary unwind.

Active.start covers resolve/provisioning as well as RunningJob construction.
A review found that registration builders originally ran before the new scope;
four actual-builder tests reproduced the gap. The final path checks the Lease
before and after every builder, composes existing epoch guards, and stores owned
registration/stage before the postcheck so rejection retains local error cleanup.
It never starts the next builder after observed cancellation/revocation.

Normal JobView operations check original association/liveness; Graph's composed
admission guard also checks before callbacks and copyout. enter rechecks its body
result and marks its job terminal on unwind or failed postcheck. A caught borrowed
view rejection cannot turn that enclosing body into accepted success. Local
teardown of exactly owned states remains possible after owner closure; finish and
finish_pending do not require an open invocation permit or replay failed callbacks.

The internal no_sql_close_owner helper adds same-original association, but does
not turn normal invocation cancellation checks into a prerequisite for already
owned cleanup. Controlled cleanup deliberately has distinct opportunity/claim
checks; it is neither executed nor accredited by this increment. Its helper alone
is not a live global-authority or Ended capability.

JobView.change_context keeps its ambient scope synchronized after a successful
library transition, rejecting root/identity/QTEMP replacement; with_sql adds a
postcheck after its loan returns. Pure scope-helper tests cover restoration and
origin rejection, **not an actual SQL library/transaction transition**. A late
failure can follow effects and does not imply rollback, compensation or atomic IO.

## Executed real-consumer tests

Eighteen new tests use fresh Service/Session roots, authentic original leases,
actual reviewed Rust Candidates/builders, Active/RunningJob, root/import residences,
real entry/destructors and real OS root-lock contention. They cover:

- Constructors after owner close, entry after close, and exact local teardown.
- Empty TLS installed/restored; foreign original/context rejected without adoption.
- Same structural metadata with a different original Lease rejected.
- Revocation during a borrowed view; unchanged output and rejected enclosing result.
- Cancellation inside an admission guard before job creation.
- Ordinary body unwind with restored scopes and no later re-entry.
- Root lock held after Session/Service/cache destruction until RunningJob or an
  actual failed-disposal Retained context is destroyed.
- Lock-file substitution remains revoked after restoring the old pathname.
- Authentic registration-builder scope, no next builder after cancellation,
  builder error without state construction, and foreign TLS rejected before builders.

Counters witness the actual generic resource body/destructor; they do not stand
in for a Job, owner, runtime, backend or whole-system inventory. No external DB,
controlled ENDJOB, native worker or retained real root is involved.

## Exact source and qualification

Final Rust d1de41be853e0696ae55131166a6e5a9834d2993, base
30b2480060c79918ea43575afe883f046619aa89: **413 distinct tests PASS**,18 new/395
regressions.49 final commands returned0, including real offline/locked default-
feature l400 --lib tests/check/strict Clippy and touched-source rustfmt/diff check.
No old PASS is transferred to this source. Scoped independent static LGTM on this
SHA has no P1/P2 pending; the reviewer executed no tests.

Preserved earlier evidence: eleven original red failures; fourteen intermediate
PASS before review found the provisioning P2; provisioning red1 PASS/3 FAIL;
then an E0425 missing real Parked type qualification caused compile failure with
no tests executed on e6a3054. The qualified source fixes that type path. An unrelated
preflight cwd mistake stopped before Cargo and is recorded separately, not PASS.

Final runner154.765985173s; all five measured attempts463.545796668s accumulated,
not a continuous window and not reused historical counters. Rust1.99.1, jobs1,
debug0, incremental0, sled. Cargo.lock unchanged:
58754eff6d001604eead3a65e17b2039e84a713f22d65811f48629dfd6134275.
Minimum observed free31,046,594,560B; peak cgroup memory2,855,260,160B; target
peak622,362,624B. Soft monitoring uses8GiB disk reserve,14GiB memory stop and
own-process-group watchdog/closure; no strict quota is asserted. All recorded
processes were waited and their known groups checked absent before cleanup.

## Boundaries and next gate

Panic tests qualify ordinary test-harness unwind only. dev/release remain
panic=abort; profiles were not changed and no crash/abort recovery is claimed.
Checks are cooperative observations, not atomic exclusion of owner closure and
arbitrary in-flight code/IO. Prior effects remain possible; there is no rollback,
continuous-integrity guarantee, durable authenticated issuance or delivery proof.

RetainOnly remains; delivery NotRecorded and effects NotAttested. Ended,
destructive retirement, normal wire, effective disposition, repair and replay
remain closed. SQL/native BDB, whole Session, raw Db/Tree/global owners, full
workers/compilers, workspace release/staticlib/daemon/remote CI remain unqualified.
The uncertain historical4bb1f7e execution and its materials are untouched.

The next substantive work is inventory/testing of remaining global owners and
direct administrative consumers (Provisioner/ReviewedEmbedding), distinguishing
configuration from live original authority. This gate does not certify them merely
because Active.start is guarded. Controlled cleanup stays a separate, unstarted
acceptance gate with real attempt/claim/grace/resource-close/child/session evidence.

Source/configuration and all failed/final logs are locally bundle-recoverable
before cleaning only own regenerable inactive outputs. Same-filesystem recovery
is not an external backup; the existing external LF backup remains unchanged.
All post-LF commits remain local; no publication or other external mutation.
