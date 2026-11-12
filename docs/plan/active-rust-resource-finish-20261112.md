# Active linked-Rust/noSQL finish — local qualification, 2026-11-12

## Contribution to the original plan

This closes the missing active-Resource slice identified by
[live lifecycle diagnosis](lifecycle-live-diagnostic-20261112.md). D05/F05/R05 now
have an executed producer-to-consumer case: an authenticated, administratively
admitted linked Rust provider constructs and invokes two actual residences; the
real Resource Job finishes them and WRKJOB reads its original-scoped report.
This is an extension of the existing Resource lifetime, not another evaluator,
ledger, command, admission rule or scheduler transition. G00 receives executed
evidence and explicit omissions. **G05, A05 and the preliminary release remain open.**

## Actual resource and observed criterion

The new fixture uses a fresh Service root and original Session leases, exact
Candidate::rust artifact/OBJID registration, actual ReviewedServices admission,
Job::invoke, root→LEAF import invocation, RunningJob/JobContext, mixed Rust State
and its real Rust destructor. No stand-in for these types is used. SQL is absent;
requirements declare CL-only but these eight new cases execute linked Rust bodies,
not an external compiler, DB, installed worker or normal wire.

The normal case observes two constructed/invoked states still alive before finish,
then exactly two real destructor returns and Teardown.states_attempted=2,
images_attempted=0, no retained work. finish_with_report is consumed by the existing
Control→WRKJOB path as TEARDOWN_RETURNED_SUCCESS / NO_SQL_AT_FINISH_BOUNDARY.
The worker namespace remains. Re-entry fails and a second finish invokes no destructor.
A successful teardown boundary does not certify invocation, delivery, Session/QTEMP,
a process group, continuous authority or external effects.

## Defect reproduced and correction

Before correction, dropping one actual Rust state panicked out of finish and
failed the red test. An outer catch around finish would be insufficient: unwinding
the Vec<State> iterator may drop another state and its panic could abort the process.
The minimal product change contains each linked Rust source disposal separately in
mixed::rust_registry. Its Error flows through the existing real Teardown/Retained
and is visible as TEARDOWN_FAILURE_OBSERVED. There is no fallback success, replay or
new receipt. Failed finished contexts reject finish_pending rather than repeat disposal.

The eight new cases cover:

- Two successful actual states, no implicit recreation or namespace deletion.
- One destructor panic and two destructor panics, each attempted exactly once;
  the other state is still disposed and real errors/retained state are returned.
- An actual leaf constructor failure: no leaf instance/entry exists; closing the
  already-constructed root cannot turn failed invocation into success or delivery.
- A finish supplied with another Session cannot attach its report to this job.
- A cancelled observer and cancellation triggered during a real destructor withhold
  query acceptance; local teardown does not repeat and a later sample is only a past boundary.
- Loss of the original Service owner prevents new scoped entry and diagnostic use;
  exact already-owned local states can still be drained, without effects authority.

## Panic and lifecycle limits

The tests use the normal Cargo test **panic=unwind** harness. Cargo.toml dev/release
still specify **panic=abort**; those profiles cannot turn a panic into a returned
report. The fix does not contain a double panic inside one destructor, hostile
panic payload destruction, explicit abort, process crash or blocking destructor.
The own finite panic! fixtures qualify ordinary unwinding only. No profile was
changed to make a product acceptance claim. Abort/crash recovery requires its own
process-level fail-closed evidence; catch_unwind is not preemption or a deadline.

This does not qualify controlled ClosedNoSql, ENDJOB/HLDJOB, workers, full Session,
raw Db/Tree/global reference closure, SQL/native BDB, IO atomicity or remote CI.
RetainOnly remains the only decision. Delivery is NotRecorded and effects are
NotAttested. Ended, destructive retirement, normal wire, repair, effective disposition,
replay and historical promotion remain closed.

## Exact source, review and execution

Qualified Rust: 18806c5f74fa6f05faf09370b3d8c4251f7c564c, based on
1209cebde8b15b045631eb453f8cc0a0445a3f5d. Independent static scoped LGTM on that
exact source has no P1/P2 pending; the reviewer ran no tests and granted no publication.

395 distinct tests PASS: 8 new and 387 affected regressions. The latter include
20 exact existing in-process CL-only Resource tests, the previous live observations,
process ownership, admission, lifetime/storage/catalog and cleanup regressions.
No repeats or helper output are added as distinct tests. The two existing native
metadata regressions compile their tiny own C utility with installed cc; this is
not C400/native Resource cleanup or an active worker acceptance.

Cargo test/check/clippy used real locked/offline default-feature l400 --lib,
Rust1.99.1, sled, jobs=1, debug=0, incremental=0. Production lib check, strict lib
Clippy, touched-source rustfmt and git diff --check all returned0. This is not a
workspace/all-targets, staticlib, release, daemon or remote-CI PASS.

49 final commands returned0 in172.509822257 seconds. Earlier preserved attempts:
34221b9 failed compilation on a private Registry import (no test executed);
3089841 reproduced the actual single-disposal panic (1 failed test). Total measured
runner time is321.136183941 seconds accumulated across separate attempts, not a
continuous historical window or reused account. All recorded children were waited
and their own groups were checked absent. The uncertain historical4bb1f7e execution
was untouched and is not assigned a result by this work.

Minimum observed free space31,132,917,760B; peak cgroup memory2,811,019,264B;
peak observed target521,461,760B. Monitoring is soft, with8GiB disk reserve,
14GiB memory stop and own-group watchdog/closure; no strict quota is claimed.
Cargo.lock hash remains58754eff6d001604eead3a65e17b2039e84a713f22d65811f48629dfd6134275.
Commands, source, selected names, receipts, failures and logs are retained in the
local recovery package; raw logs and target may be removed only after proven recovery.
The package is local to this filesystem, not an external backup. LF's external
backup remains unchanged. Nothing after LF is published under this instruction.

## Next substantive gate

Controlled cleanup and termination still require a real accepted controlled attempt,
proven original active owner, cancellation/claim/grace checks, real resource close,
Session/reference retention and owned child reaping in the same attempt. A successful
ordinary finish is not that receipt. Before that larger gate, inspect direct
RunningJob/Active entry and retained lifetime: the scoped service entry checked here
must not be extrapolated to every direct embedding caller. Any missing original
lease checks need their own real-consumer tests. No further diagnostic-only layer
is needed to repeat RetainOnly.
